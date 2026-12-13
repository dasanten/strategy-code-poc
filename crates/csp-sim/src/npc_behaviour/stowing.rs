//! What a free resident of an NPC city puts away, and where (`CONTEXT.md`: NPC city).

use csp_shared::footprint::is_at;
use csp_shared::goods::{PROTECTION, WEAPONS};
use csp_shared::world::{
    City, CityJobKind, DropOrder, Good, GoodsSpot, ResidentOrder, Stock, WorldState,
};

use super::{haul, walk_to};
use crate::npc_chain::{short_goods, warehouse_for};
use crate::queries::names::{good_name, held, placed};
use crate::queries::residents::is_armed;
use crate::queries::warehouse::warehouse_keeps;
use crate::world_index::building_index;

/// Takes a load to a storage or warehouse (`putAway`): at it, the drop; away from it, the walk
/// there first.
pub(super) fn put_away(world: &mut WorldState, i: usize, to: usize, load: Stock, size: i32) {
    let b = &world.buildings[to];
    let r = &world.residents[i];
    if is_at((r.x as i32, r.y as i32), placed(b), size) {
        let to = GoodsSpot::Storage { storage_id: b.id.clone() };
        world.residents[i].order = Some(ResidentOrder::Drop(DropOrder { to, goods: load }));
    } else {
        let at = (b.x, b.y);
        walk_to(&mut world.residents[i], at);
    }
}

/// Whether a Trade Org city's warehouse takes a good back from an idle resident
/// (`backToWarehouse`): all but Food and the weapons, armour and Tools that stay on them. Put
/// back, a worker would fetch their Tools again at once and never work.
pub(super) fn back_to_warehouse(good: Good) -> bool {
    good != Good::Food
        && good != Good::Tools
        && !WEAPONS.contains(&good_name(good))
        && !PROTECTION.contains(&good_name(good))
}

/// What an idle resident has to put away and where it goes, if anything (`stowing`): where in
/// `world.buildings` it goes, and the load.
pub(super) fn stowing(
    world: &WorldState,
    city: &City,
    i: usize,
    storage: Option<usize>,
    input: Option<&Stock>,
    size: i32,
) -> Option<(usize, Stock)> {
    let r = &world.residents[i];
    if city.trade_org.is_some() {
        let goods: Vec<Good> = r
            .carried
            .iter()
            .filter(|(g, n)| {
                **n > 0.0 && back_to_warehouse(**g) && input.is_none_or(|i| !i.contains_key(*g))
            })
            .map(|(g, _)| *g)
            .collect();
        if let Some(to) = warehouse_for(world, city, &goods) {
            let keeps = warehouse_keeps(world, to);
            let load: Stock = goods
                .iter()
                .filter(|g| keeps.contains(g))
                .map(|g| (*g, held(&r.carried, *g)))
                .collect();
            let to = building_index(world, &to.id).expect("a warehouse");
            return Some((to, load));
        }
    }
    let s = storage?;
    let mut load = haul(r, input).unwrap_or_default();
    // What the city is short of comes in too, such as Iron fetched from a pile (bug #1814): from
    // one who is no soldier, all but their Food and Tools.
    let job = world.city_plans.get(&city.id).and_then(|p| p.jobs.get(&r.id));
    let soldier = is_armed(r) || job.is_some_and(|j| j.kind == CityJobKind::Soldier);
    let more: Stock = r
        .carried
        .iter()
        .filter(|(good, n)| {
            !soldier
                && **n >= 1.0
                && !matches!(good, Good::Food | Good::Tools)
                && !load.contains_key(*good)
                && input.is_none_or(|i| !i.contains_key(*good))
        })
        .map(|(good, n)| (*good, *n))
        .collect();
    if !more.is_empty() {
        let project = world.city_plans.get(&city.id).and_then(|p| p.project.as_ref());
        let short = short_goods(world, city, size, project);
        load.extend(more.into_iter().filter(|(good, _)| short.contains(good)));
    }
    (!load.is_empty()).then_some((s, load))
}
