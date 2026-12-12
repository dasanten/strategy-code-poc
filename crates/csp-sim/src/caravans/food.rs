//! The Food a caravan or trader takes on board at the ends of its way (`CONTEXT.md`: Caravan,
//! Waiting for Food; #1892).

use csp_shared::balance::{FOOD_PER_DAY, HQ_PEOPLE_FOOD_DAYS, MAP_SIZE, WAITING_HORSE_FOOD};
use csp_shared::footprint::middle_of;
use csp_shared::terrain::wrap_distance;
use csp_shared::world::{Good, GoodsSpot, Heading, Stock, WorldState};

use super::{caravan_crew, food_for_way, hq_end, hq_middle, take, Convoy, Onto, RouteEnd};
use crate::queries::carriages::{caravan_food_for, caravan_way_food_for};
use crate::queries::city::town_hall_of;
use crate::queries::goods::{units_that_fit, units_that_fit_carriage};
use crate::queries::names::{held, held_in, placed};
use crate::queries::trade_org::trade_org_hq;
use crate::queries::warehouse_trade::owed_by;
use crate::world_index::city_by_id;

/// The Food of storage `stop` a carriage holding `on_board` may take (`foodToSpare`).
pub(super) fn food_to_spare(world: &WorldState, stop: usize, on_board: f64) -> f64 {
    let b = &world.buildings[stop];
    let food = held_in(b.stock.as_ref(), Good::Food);
    if b.city_id.as_deref() != trade_org_hq(world).map(|c| c.id.as_str()) {
        return food;
    }
    let crew = caravan_crew(world);
    let people =
        world.residents.iter().filter(|r| r.city_id == b.city_id && !crew.contains(&r.id)).count()
            as f64;
    let left = people * FOOD_PER_DAY * HQ_PEOPLE_FOOD_DAYS;
    (food - left).floor().max(food.min(WAITING_HORSE_FOOD - on_board))
}

/// The driver takes the Food the crew keep on board from storage `stop` (`topUpFood`), up to
/// `want` on board, by default what the crew keep. Whether there was any to take.
pub fn top_up_food(
    world: &mut WorldState,
    c: Convoy,
    ri: usize,
    stop: usize,
    ki: usize,
    want: Option<f64>,
) -> bool {
    let want = want.unwrap_or_else(|| caravan_food_for(c.escort_ids(world).len() as f64));
    let on_board = held(&world.carriages[ki].load, Good::Food);
    let food = (want - on_board)
        .min(food_to_spare(world, stop, on_board))
        .min(units_that_fit(&world.residents[ri], Good::Food, world.tick as f64))
        .min(units_that_fit_carriage(world, &world.carriages[ki], Good::Food));
    if food <= 0.0 {
        return false;
    }
    let from = GoodsSpot::Storage { storage_id: world.buildings[stop].id.clone() };
    take(world, c, ri, from, Stock::from([(Good::Food, food)]), Onto::Carriage);
    true
}

/// The Food a caravan wants on board to leave the HQ for its post (`caravanWayFood`).
pub(super) fn caravan_way_food(world: &WorldState, ci: usize, ki: usize, size: i32) -> f64 {
    let c = &world.caravans[ci];
    let post = city_by_id(world, &c.post_id[..]);
    let hall = post.and_then(|p| town_hall_of(world, p));
    let k = &world.carriages[ki];
    let tiles = hall.map_or(0.0, |h| {
        let (mx, my) = middle_of(placed(h), MAP_SIZE);
        wrap_distance(size, (k.x as i32, k.y as i32), (mx, my))
    });
    food_for_way(c.escort_ids.len() as f64, tiles, 0.0, caravan_way_food_for)
}

/// The Food a caravan wants on board to leave its post for the HQ (#1892).
fn caravan_back_food(world: &WorldState, ci: usize, ki: usize, size: i32) -> f64 {
    let k = &world.carriages[ki];
    let tiles =
        hq_middle(world).map_or(0.0, |hq| wrap_distance(size, (k.x as i32, k.y as i32), hq));
    food_for_way(world.caravans[ci].escort_ids.len() as f64, tiles, 0.0, caravan_way_food_for)
}

/// The Food a caravan wants on board at the storage or warehouse of its route's end: what it keeps
/// or, more, what its way to the other end wants (#1892).
pub(super) fn caravan_food_wanted(world: &WorldState, ci: usize, ki: usize, size: i32) -> f64 {
    let keeps = caravan_food_for(world.caravans[ci].escort_ids.len() as f64);
    let way = if world.caravans[ci].heading == Heading::Hq {
        caravan_way_food(world, ci, ki, size)
    } else {
        caravan_back_food(world, ci, ki, size)
    };
    keeps.max(way)
}

/// Whether a caravan at the HQ holds too little Food to leave (`shortOfFood`).
pub(super) fn short_of_food(world: &WorldState, ci: usize, ki: usize, size: i32) -> bool {
    let RouteEnd { storage, warehouse } = hq_end(world);
    let c = &world.caravans[ci];
    if c.heading != Heading::Hq || storage.is_none() {
        return false;
    }
    let wid = warehouse.map(|w| world.buildings[w].id.as_str());
    let job = world
        .deliveries
        .iter()
        .any(|d| d.caravan_id.is_none() && Some(d.warehouse_id.as_str()) == wid)
        || world
            .transfers
            .iter()
            .any(|t| t.caravan_id.is_none() && Some(t.warehouse_id.as_str()) == wid);
    let want = if job {
        caravan_food_for(c.escort_ids.len() as f64)
    } else {
        caravan_way_food(world, ci, ki, size)
    };
    held(&world.carriages[ki].load, Good::Food) < want
}

/// The whole units of Food a warehouse holds beyond what it keeps for deliveries
/// (`warehouseFood`).
pub(super) fn warehouse_food(world: &WorldState, w: Option<usize>) -> f64 {
    let Some(w) = w else { return 0.0 };
    let b = &world.buildings[w];
    (held_in(b.stock.as_ref(), Good::Food) - owed_by(world, &b.id, Good::Food)).floor()
}
