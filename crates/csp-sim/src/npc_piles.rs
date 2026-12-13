//! An NPC city has goods lying on the ground brought in (`CONTEXT.md`: Goods on a pile; bug
//! #1814): short of a good with none of it in its stores, it sends somebody for what lies on a
//! pile in its reach. At a planning pass one of its residents gets the walk there; on the pile
//! they pick up what they can carry of it, and put it away as any load (`stowing`). Nothing is
//! kept of it: who walks to such a pile, or home with such goods, is on the way.

use csp_shared::balance::{
    FOOD_PER_DAY, HOME_FOOD_LOW, NPC_NODE_REACH, OWN_FOOD, WALK_TICKS_PER_TILE, WORK_FOOD_KEPT,
};
use csp_shared::footprint::covers;
use csp_shared::terrain::wrap_distance;
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{
    Building, BuildingKind, City, CityJobKind, FetchOrder, FetchPhase, Good, GoodsPlace, GoodsSpot,
    PickUpOrder, Pile, Resident, ResidentOrder, Stock, Task, WorldState,
};

use crate::npc_behaviour::{haul, npc_home, stop_work, walk_to};
use crate::npc_chain::{chain_good, own_workplace_indices, short_goods};
use crate::npc_roads::WayFinder;
use crate::pathfinding::PathResult;
use crate::queries::building::{
    building_index_at, max_workers, pile_tile, recipe_for, recipe_input, workers_of,
};
use crate::queries::city_area::city_ids_at;
use crate::queries::goods::{carried_food, pile_index_at};
use crate::queries::names::{good_name, held, held_in, placed};
use crate::queries::residents::{carry_capacity, good_weight, is_armed, stock_weight};
use crate::world_index::city_buildings;

/// The goods the city is short of and has none of in its stores, the shortest first.
fn wanted(world: &WorldState, city: &City, size: i32) -> Vec<Good> {
    let project = world.city_plans.get(&city.id).and_then(|p| p.project.as_ref());
    let stores: Vec<&Building> = city_buildings(world, &city.id)
        .filter(|b| matches!(b.kind, BuildingKind::Storage | BuildingKind::Warehouse))
        .filter(|b| b.site.is_none())
        .collect();
    let stored = |good| stores.iter().map(|b| held_in(b.stock.as_ref(), good)).sum::<f64>();
    let mut short = short_goods(world, city, size, project);
    short.retain(|&good| stored(good) < 1.0);
    short
}

/// A pile the city can have fetched, and the building it lies on.
#[derive(Clone, Copy)]
struct Reached<'w> {
    pile: &'w Pile,
    on: Option<&'w Building>,
    /// Tiles from the city's home.
    far: f64,
    /// The way found to it from the city's home, in tiles of plains; `None` while none is found.
    way: Option<f64>,
}

/// The pile, if it is in the city's reach: within its set reach of its `home` or at one of its
/// workplaces (`own`), and on no other's ground or building.
fn reached<'w>(
    world: &'w WorldState,
    city: &City,
    home: (i32, i32),
    own: &[usize],
    pile: &'w Pile,
    size: i32,
) -> Option<Reached<'w>> {
    let at = (pile.x as i32, pile.y as i32);
    let far = wrap_distance(size, home, at);
    let at_its_own = || own.iter().any(|&b| covers(placed(&world.buildings[b]), at.0, at.1, size));
    // First, as nearly every pile of a large world lies far off: what stands on one takes longer.
    if far > NPC_NODE_REACH && !at_its_own() {
        return None;
    }
    let on = building_index_at(world, at.0, at.1, size);
    if !on.is_some_and(|b| own.contains(&b)) {
        if far > NPC_NODE_REACH {
            return None;
        }
        let others =
            |b: &Building| b.kind != BuildingKind::Road && b.city_id.as_ref() != Some(&city.id);
        let cities = city_ids_at(world, pile.x, pile.y, size);
        if on.is_some_and(|b| others(&world.buildings[b]))
            || (!cities.is_empty() && !cities.contains(&city.id))
        {
            return None;
        }
    }
    Some(Reached { pile, on: on.map(|b| &world.buildings[b]), far, way: None })
}

/// Whole units of `good` to fetch from the pile. At a workplace not what its workers use there:
/// its input, its crew's Food (`CONTEXT.md`: Crew food), and the Food a farm keeps for refills.
/// Its horses' fodder it may take: a city out of Food eats it (Daniel, 2026-12-11).
fn to_fetch(world: &WorldState, p: Reached, good: Good) -> f64 {
    let place = p.on.filter(|b| max_workers(b.kind).is_some());
    let mut keeps = 0.0;
    if let Some(b) = place {
        let makes = chain_good(world, b).map(good_name);
        let used = recipe_for(b.kind, makes)
            .is_some_and(|r| recipe_input(r).iter().any(|(g, _)| *g == good));
        if used || (good == Good::Food && b.kind != BuildingKind::Farm) {
            return 0.0;
        }
        if good == Good::Food {
            keeps = WORK_FOOD_KEPT;
        }
    }
    (held(&p.pile.goods, good) - keeps).floor().max(0.0)
}

/// What `r` picks up of the pile: of each of `wanted` what is to be fetched and fits.
fn load_of(world: &WorldState, r: &Resident, p: Reached, wanted: &[Good]) -> Stock {
    let mut room = carry_capacity(r, world.tick as f64) - stock_weight(&r.carried);
    let mut load = Stock::new();
    for &good in wanted {
        let fits = (room / good_weight(good) + 1e-9).floor();
        let n = to_fetch(world, p, good).min(fits);
        if n >= 1.0 {
            load.insert(good, n);
            room -= n * good_weight(good);
        }
    }
    load
}

/// One of the city's free residents on a pile with goods it has fetched picks them up. Whether
/// they do.
pub fn pick_up_wanted(world: &mut WorldState, city: &City, i: usize, size: i32) -> bool {
    let r = &world.residents[i];
    if is_armed(r) {
        return false;
    }
    let Some(pile) = pile_index_at(world, r.x as i32, r.y as i32, size) else { return false };
    let Some(home) = npc_home(world, &city.id) else { return false };
    let own = own_workplace_indices(world, city);
    let home = (home.x as i32, home.y as i32);
    let Some(p) = reached(world, city, home, &own, &world.piles[pile], size) else { return false };
    let load = load_of(world, r, p, &wanted(world, city, size));
    if load.is_empty() {
        return false;
    }
    world.residents[i].order =
        Some(ResidentOrder::PickUp(PickUpOrder { from: GoodsSpot::Ground, goods: load }));
    true
}

/// Whether `r` is on the way to one of `piles`, or home with goods the city wants.
fn on_the_way(
    world: &WorldState,
    r: &Resident,
    piles: &[Reached],
    wanted: &[Good],
    size: i32,
) -> bool {
    let brings = || wanted.iter().any(|g| held(&r.carried, *g) >= 1.0);
    if is_armed(r) {
        return false;
    }
    match &r.order {
        Some(ResidentOrder::Store(_)) => brings(),
        _ if r.script.is_some() => false,
        Some(ResidentOrder::WalkTo(o)) => {
            let to = pile_tile(world, o.target.x as i32, o.target.y as i32, size);
            brings() || piles.iter().any(|p| (p.pile.x as i32, p.pile.y as i32) == to)
        }
        Some(ResidentOrder::PickUp(o)) => matches!(o.from, GoodsSpot::Ground),
        Some(ResidentOrder::Drop(_)) => brings(),
        // The Food to set out with.
        Some(ResidentOrder::Fetch(_)) => true,
        _ => false,
    }
}

/// Whom the city would rather send: one with nothing to do, then one at a workplace, then a
/// farmer. None for who does anything else, and, while a pile's own workers are at it and will
/// carry it home (`worked`), for anyone at work.
fn rank(world: &WorldState, city: &City, r: &Resident, worked: bool) -> Option<u8> {
    if is_armed(r) || r.carrying.is_some() || r.aboard.is_some() || r.riding.is_some() {
        return None;
    }
    let plan = world.city_plans.get(&city.id)?;
    let of = |ids: Option<bool>| ids.unwrap_or(false);
    if of(plan.scouts.as_ref().map(|s| s.contains_key(&r.id)))
        || of(plan.traders.as_ref().map(|t| t.iter().any(|t| t.resident_id == r.id)))
    {
        return None;
    }
    let at_work = match plan.jobs.get(&r.id).map(|j| j.kind) {
        None | Some(CityJobKind::Idle | CityJobKind::Build) => None,
        Some(CityJobKind::Work) => Some(1),
        Some(CityJobKind::Farm) => Some(2),
        _ => return None,
    };
    match (&r.order, &r.script) {
        (None, None) => Some(0),
        (Some(ResidentOrder::WalkTo(_)), None) if haul(r, None).is_none() => Some(0),
        (Some(ResidentOrder::WorkAt(o)), Some(s))
            if s.task == Some(Task::Work) && !o.mends && !worked =>
        {
            // Not one fetching or carrying for the workplace.
            let busy = ["carry", "input", "food"]
                .iter()
                .any(|k| s.memory.get(*k).is_some_and(|v| !v.is_null()));
            at_work.filter(|_| !busy)
        }
        _ => None,
    }
}

/// Who of `adults` goes to the pile, and whether they lack the Food for the way: one who
/// has it first, then by `rank`, then the nearest. One who lacks it can go only where they find it,
/// in the storage (`in_store`) or on the pile itself. The way is the one found from the city's
/// home, `p.way` tiles of plains, round water and slow over mountains; with none found yet, the
/// crow's line (#1930: city4242's farmer, sent with the Food for 62 tiles to a pile 618 round water,
/// went Down on the way home).
fn whom(
    world: &WorldState,
    city: &City,
    adults: &[usize],
    p: Reached,
    wanted: &[Good],
    in_store: f64,
    size: i32,
) -> Option<(usize, bool)> {
    let at = (p.pile.x as i32, p.pile.y as i32);
    let worked = p.on.is_some_and(|b| !workers_of(world, b).is_empty());
    let feeds = wanted.contains(&Good::Food) && to_fetch(world, p, Good::Food) >= 1.0;
    adults
        .iter()
        .filter_map(|&i| {
            let r = &world.residents[i];
            let rank = rank(world, city, r, worked)?;
            if load_of(world, r, p, wanted).is_empty() {
                return None;
            }
            // There and back as the crow flies, with what the way round adds each way.
            let round = p.way.map_or(0.0, |w| (w - p.far).max(0.0));
            let tiles = wrap_distance(size, (r.x as i32, r.y as i32), at) + 2.0 * round;
            let days = (tiles + p.far) * WALK_TICKS_PER_TILE / TICKS_PER_GAME_DAY;
            let food = days * FOOD_PER_DAY + HOME_FOOD_LOW;
            let has = carried_food(r);
            let lacks = has < food;
            // Further than their own Food lasts, only one who has it on them.
            let finds = food <= OWN_FOOD && (has + in_store >= food || feeds);
            (!lacks || finds).then_some((lacks, rank, tiles, i))
        })
        .min_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)))
        .map(|(lacks, _, _, i)| (i, lacks))
}

/// At a planning pass, sends one of `adults` for goods on a pile that the city is short of and has
/// none of in its stores, the nearest to its home first; nobody while one is on the way. It passes
/// over a pile with no way to it from its home, which the way finder remembers until a road or wall
/// changes (`pathfinding::no_ways`). One with too little Food for the way takes it from the
/// `storage` first.
pub fn send_for_piles(
    world: &mut WorldState,
    city: &City,
    adults: &[usize],
    storage: Option<usize>,
    mut ways: Option<&mut dyn WayFinder>,
    size: i32,
) {
    let Some(home) = npc_home(world, &city.id).map(|h| (h.x as i32, h.y as i32)) else { return };
    let Some(storage) = storage else { return };
    let own = own_workplace_indices(world, city);
    // all: the piles of the world, once a pass.
    let mut piles: Vec<Reached> =
        world.piles.iter().filter_map(|p| reached(world, city, home, &own, p, size)).collect();
    if piles.is_empty() {
        return;
    }
    let wanted = wanted(world, city, size);
    piles.retain(|&p| wanted.iter().any(|&g| to_fetch(world, p, g) >= 1.0));
    if piles.is_empty()
        || adults.iter().any(|&i| on_the_way(world, &world.residents[i], &piles, &wanted, size))
    {
        return;
    }
    piles.sort_by(|a, b| a.far.total_cmp(&b.far));
    let store = &world.buildings[storage];
    let in_store = held_in(store.stock.as_ref(), Good::Food).floor();
    for p in piles {
        let at = (p.pile.x as i32, p.pile.y as i32);
        // Not one who found no way to it from where they stand.
        let no_way = |i: usize| ways.as_ref().is_some_and(|w| w.no_way(&world.residents[i], at));
        let can: Vec<usize> = adults.iter().copied().filter(|&i| !no_way(i)).collect();
        let mut one = whom(world, city, &can, p, &wanted, in_store, size);
        if one.is_none() {
            continue;
        }
        if let Some(ways) = &mut ways {
            let key = format!("pile:{}:{}", city.id, p.pile.id);
            match ways.way(&key, home, at, Some(&city.id), None) {
                // Settled by the next pass.
                PathResult::Searching => return,
                PathResult::Unreachable => continue,
                // Who goes, and with what Food, by the way they walk.
                PathResult::Found { cost, .. } => {
                    let p = Reached { way: Some(cost), ..p };
                    one = whom(world, city, &can, p, &wanted, in_store, size);
                }
            }
        }
        let Some((i, lacks)) = one else { continue };
        let to = (p.pile.x, p.pile.y);
        let from = GoodsPlace::Storage { storage_id: store.id.clone() };
        let r = &mut world.residents[i];
        let units = (OWN_FOOD - carried_food(r)).ceil().min(in_store);
        stop_work(r);
        if lacks && units >= 1.0 {
            r.order = Some(ResidentOrder::Fetch(FetchOrder {
                goods: [(Good::Food, Some(units))].into_iter().collect(),
                from,
                phase: FetchPhase::Walking,
                path: None,
                progress: 0.0,
            }));
        } else if pile_tile(world, world.residents[i].x as i32, world.residents[i].y as i32, size)
            != at
        {
            walk_to(&mut world.residents[i], to);
        }
        return;
    }
}

#[cfg(test)]
mod tests;
