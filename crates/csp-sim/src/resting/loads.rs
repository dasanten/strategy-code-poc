//! The loads the crews of a resting city gather on the piles at their workplaces (`CONTEXT.md`:
//! Carrying the output). A measured day counts what they made as if it had come home
//! (`measure::adds`). Played in full it lies on the pile until there is a full load of it, for days
//! at a camp with few hands, and the city's plan goes by its storage. So as the days go by, what would
//! still lie there does ([`gather`], #1837).

use csp_shared::balance::{MAP_SIZE, WALK_TICKS_PER_TILE, WORK_FOOD_KEPT};
use csp_shared::footprint::covers;
use csp_shared::terrain::wrap_distance;
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{
    Building, CityCount, GatheredLoad, Good, Resident, ResidentOrder, Stock, WorldState,
};

use super::days::whole;
use crate::queries::building::workplace_good;
use crate::queries::goods::units_that_fit;
use crate::queries::names::{held, placed};
use crate::wear::settle_holder;
use crate::world_index::{building_by_id, building_index, pile_by_id, pile_mut, resident_by_id};

/// Who of the city works where the pile `id` lies, and their workplace.
fn crew<'w>(world: &'w WorldState, now: &CityCount, id: &str) -> Vec<(&'w Resident, &'w Building)> {
    // all: one pile, looked up as a day ends.
    let Some(pile) = pile_by_id(world, id) else { return Vec::new() };
    let works = |r: &'w Resident| {
        let Some(ResidentOrder::WorkAt(o)) = &r.order else { return None };
        let b = building_by_id(world, &o.building_id)?;
        covers(placed(b), pile.x as i32, pile.y as i32, MAP_SIZE).then_some((r, b))
    };
    now.residents.keys().filter_map(|r| resident_by_id(world, r)).filter_map(works).collect()
}

/// Whether the crew of a workplace carries the pile `id`, which grew by `goods`, off once it holds
/// a full load (the Work default): someone works there, and it is not one yet. It may take longer
/// than a day.
pub fn gathers_a_load(world: &WorldState, now: &CityCount, id: &str, goods: &Stock) -> bool {
    let tick = world.tick as f64;
    crew(world, now, id).into_iter().any(|(r, _)| {
        goods.iter().all(|(g, _)| held(&now.piles[id], *g) < units_that_fit(r, *g, tick))
    })
}

/// What a pile keeps of a good when a load is taken off it.
fn keeps(good: Good) -> f64 {
    if good == Good::Food {
        WORK_FOOD_KEPT
    } else {
        0.0
    }
}

/// The loads the crews gather, from what the day changed on each of `piles` that does not just grow.
/// `home` says where the day counts a good that came home.
pub fn loads_of(
    world: &WorldState,
    (start, now): (&CityCount, &CityCount),
    home: impl Fn(Good) -> Option<String>,
) -> Vec<GatheredLoad> {
    let tick = world.tick as f64;
    // A pile carried off whole is a new one with the next unit. Where one went and one came, they are the
    // same; of several nobody knows which.
    let only = |of: &CityCount, not: &CityCount, good: Good| {
        let mut new = of
            .piles
            .iter()
            .filter(|(id, goods)| !not.piles.contains_key(*id) && held(goods, good) > 0.0);
        new.next().filter(|_| new.next().is_none()).map(|(_, goods)| held(goods, good))
    };
    let gone =
        |good: Good| only(now, start, good).and_then(|_| only(start, now, good)).unwrap_or(0.0);
    let load = |(id, goods): (&String, &Stock)| {
        let crew = crew(world, now, id);
        let (first, place) = crew.first()?;
        let makes = match &first.order {
            Some(ResidentOrder::WorkAt(o)) => o.makes,
            _ => None,
        };
        let good = workplace_good(world, place, makes)?;
        // Whoever can carry least has a full load first.
        let full = crew.iter().map(|(r, _)| units_that_fit(r, good, tick));
        let full = full.fold(f64::INFINITY, f64::min);
        let lies = held(goods, good);
        if full < 1.0 || lies >= full + keeps(good) {
            return None;
        }
        let a_day = lies - start.piles.get(id).map_or_else(|| gone(good), |was| held(was, good));
        let a_day = if a_day < 0.0 { a_day + full } else { a_day };
        (a_day > 0.0).then_some(())?;
        Some(GatheredLoad { pile: id.clone(), good, a_day, full, storage: home(good)? })
    };
    now.piles.iter().filter_map(load).collect()
}

/// What the days from `from` to `to` counted as come home lies on the piles of the crews instead, for
/// as long as it is no full load. A full one is home once somebody had the time to walk there with it.
pub fn gather(world: &mut WorldState, loads: &[GatheredLoad], (from, to): (f64, f64)) {
    for l in loads {
        // all: one pile, looked up as a day is added.
        let Some(pile) = pile_by_id(world, &l.pile) else { continue };
        let Some(b) = building_index(world, &l.storage) else { continue };
        let lies = held(&pile.goods, l.good);
        let home = (world.buildings[b].x as i32, world.buildings[b].y as i32);
        let tiles = wrap_distance(MAP_SIZE, (pile.x as i32, pile.y as i32), home);
        // In days, as the crow flies.
        let walk = tiles * WALK_TICKS_PER_TILE / TICKS_PER_GAME_DAY;
        let Some(stock) = &mut world.buildings[b].stock else { continue };
        // Never more than there is: the city used the rest.
        let gathers = whole(l.a_day, from, to).min(held(stock, l.good).floor());
        // The loads that were full a walk ago, of which the last unit stays, as the pile does.
        let was = lies + l.a_day * (to - from - walk);
        let loads = ((was - keeps(l.good)) / l.full + 1e-9).floor().max(0.0);
        let goes = (loads * l.full).min(lies + gathers - 1.0).max(0.0);
        add(stock, l.good, goes - gathers);
        add(&mut pile_mut(world, &l.pile).expect("the pile").goods, l.good, gathers - goes);
        settle_holder(world, &l.pile);
        settle_holder(world, &l.storage);
    }
}

fn add(stock: &mut Stock, good: Good, n: f64) {
    let left = held(stock, good) + n;
    if left > 0.0 {
        stock.insert(good, left);
    } else {
        stock.shift_remove(&good);
    }
}
