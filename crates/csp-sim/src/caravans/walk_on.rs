//! A convoy's crew walks on (`CONTEXT.md`: Crew walks on; decided by Daniel 2026-12-12, #1896):
//! the crew of a caravan or wandering trader whose horse is Down with no Food on board walk to the
//! nearest city of the Trade Organization with Food, take as much as they can carry, walk back and
//! put all but their own food on board, so the horse eats and gets up. With no such place they can
//! walk to on what they carry and their hunger meter, they stay by the carriage. Each step is an
//! order a Player could give (walk, pick up, drop: ADR 0002).

use std::collections::HashSet;

use csp_shared::balance::{FOOD_PER_DAY, HUNGER_DAYS, MAX_HUNGER, OWN_FOOD, WALK_TICKS_PER_TILE};
use csp_shared::terrain::wrap_distance;
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{
    DropOrder, Good, GoodsSpot, PickUpOrder, Resident, ResidentOrder, Stock, WorldState,
};

use super::{convoys_of, walk_to, Convoy};
use crate::queries::goods::carried_food;
use crate::queries::names::held;
use crate::queries::residents::{can_work, is_down};
use crate::sight::InvariantViolation;
use crate::trade_org_punishment::{fetch_food, food_in, Own};
use crate::world_index::{building_by_id, horse_by_id, resident_index};

fn tile(r: &Resident) -> (i32, i32) {
    (r.x as i32, r.y as i32)
}

/// Whether the carriage's hitched horse lies Down (`horseLiesDown`).
pub fn horse_lies_down(world: &WorldState, ki: usize) -> bool {
    let k = &world.carriages[ki];
    k.horse_id.as_deref().and_then(|h| horse_by_id(world, h)).is_some_and(|h| is_down(h.down_until))
}

/// Whether carriage `ki` is stranded: its hitched horse Down with no Food on board, so it gets up
/// only once someone brings some.
pub fn stranded(world: &WorldState, ki: usize) -> bool {
    horse_lies_down(world, ki) && held(&world.carriages[ki].load, Good::Food) <= 0.0
}

/// How many tiles a resident walks on the Food they carry and what their hunger meter still holds,
/// at `FOOD_PER_DAY` and the plain walk, before their health starts to go.
pub fn walk_reach(r: &Resident) -> f64 {
    let days = carried_food(r) / FOOD_PER_DAY + (r.hunger / MAX_HUNGER) * HUNGER_DAYS;
    days * TICKS_PER_GAME_DAY / WALK_TICKS_PER_TILE
}

/// The Food a crew member wants on them to start back for the carriage at `k` from where they
/// stand: the plain walk there, and their own food on arrival.
fn food_to_get_back(size: i32, r: &Resident, k: (i32, i32)) -> f64 {
    let days = wrap_distance(size, tile(r), k) * WALK_TICKS_PER_TILE / TICKS_PER_GAME_DAY;
    days * FOOD_PER_DAY + OWN_FOOD
}

/// The Trade Organization's cities, by id.
fn trade_org_cities(world: &WorldState) -> HashSet<String> {
    // all: the Trade Organization's cities, whether resting or awake.
    world.cities.iter().filter(|c| c.trade_org.is_some()).map(|c| c.id.clone()).collect()
}

/// The buildings with Food of the Trade Organization's cities that resident `ri` can walk to
/// (`food_in`: their storages, or where none has Food, their warehouses), by index.
pub fn food_in_reach(world: &WorldState, ri: usize, size: i32) -> Vec<usize> {
    let r = &world.residents[ri];
    let reach = walk_reach(r);
    food_in(world, &trade_org_cities(world))
        .into_iter()
        .filter(|&b| {
            let b = &world.buildings[b];
            wrap_distance(size, tile(r), (b.x as i32, b.y as i32)) <= reach
        })
        .collect()
}

/// One tick of crew member `ri`, up and idle, of a convoy whose carriage `ki` is stranded: short of
/// the Food to get back to it, they fetch as much as they can carry from the nearest place in
/// reach; back beside it with Food, they put all but their own food on board. Whether they were
/// given an order; without one they stay with the carriage as before.
pub fn walk_on(world: &mut WorldState, ri: usize, ki: usize, size: i32) -> bool {
    let k = &world.carriages[ki];
    let (kxy, carriage_id) = ((k.x as i32, k.y as i32), k.id.clone());
    let r = &world.residents[ri];
    if carried_food(r) < food_to_get_back(size, r, kxy) {
        let places = |w: &WorldState| food_in_reach(w, ri, size);
        return fetch_food(world, &places, ri, Own::Nobody, f64::INFINITY, size);
    }
    let spare = (carried_food(r) - OWN_FOOD).floor();
    if spare < 1.0 {
        return false;
    }
    // Goods go on a carriage from its own tile.
    if tile(r) != kxy {
        walk_to(&mut world.residents[ri], (f64::from(kxy.0), f64::from(kxy.1)));
        return true;
    }
    world.residents[ri].order = Some(ResidentOrder::Drop(DropOrder {
        to: GoodsSpot::Carriage { carriage_id },
        goods: Stock::from([(Good::Food, spare)]),
    }));
    true
}

/// The crew of convoy `c` with carriage `ki` walk on while it is stranded (`walk_on`): each of
/// them up, grown and with nothing else to do.
pub fn crew_walks_on(world: &mut WorldState, c: Convoy, ki: usize, size: i32) {
    if !stranded(world, ki) {
        return;
    }
    let ids = c.driver_id(world).into_iter().chain(c.escort_ids(world));
    let crew: Vec<usize> = ids.filter_map(|id| resident_index(world, &id)).collect();
    let tick = world.tick as f64;
    for ri in crew {
        let r = &world.residents[ri];
        if r.order.is_some()
            || r.health <= 0.0
            || is_down(r.down_until)
            || !can_work(r.born_at, tick)
        {
            continue;
        }
        walk_on(world, ri, ki, size);
    }
}

/// The invariant `crews-walk-on-sound` (`CONTEXT.md`: Crew walks on; ADR 0004): while a convoy's
/// carriage is stranded, its crew take Food only from a building of the Trade Organization and put
/// Food down only on their own carriage. (Where they walk isn't checked: an escort may still be on
/// the way to where the carriage stood when its horse went Down.)
pub fn crews_walk_on_sound(world: &WorldState) -> Vec<InvariantViolation> {
    let org = trade_org_cities(world);
    let of_org = |id: &str| {
        building_by_id(world, id).and_then(|b| b.city_id.as_ref()).is_some_and(|c| org.contains(c))
    };
    let mut out = Vec::new();
    for c in convoys_of(world) {
        let carriage_id = c.carriage_id(world);
        let Some(ki) = world.carriages.iter().position(|k| k.id == carriage_id) else { continue };
        if !stranded(world, ki) {
            continue;
        }
        let k = &world.carriages[ki];
        let ids = c.driver_id(world).into_iter().chain(c.escort_ids(world));
        for r in ids.filter_map(|id| resident_index(world, &id).map(|i| &world.residents[i])) {
            let wrong = match &r.order {
                Some(ResidentOrder::PickUp(PickUpOrder {
                    from: GoodsSpot::Storage { storage_id },
                    goods,
                })) if held(goods, Good::Food) > 0.0 && !of_org(storage_id) => {
                    Some(format!("takes Food from {storage_id}"))
                }
                Some(ResidentOrder::Drop(DropOrder { to, goods }))
                    if held(goods, Good::Food) > 0.0
                        && *to != (GoodsSpot::Carriage { carriage_id: k.id.clone() }) =>
                {
                    Some("puts Food down elsewhere".to_string())
                }
                _ => None,
            };
            if let Some(what) = wrong {
                out.push(InvariantViolation {
                    invariant: "crews-walk-on-sound".into(),
                    message: format!(
                        "{} of the convoy with stranded carriage {} {what}",
                        r.id, k.id
                    ),
                    entity_ids: vec![r.id.clone(), k.id.clone()],
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
