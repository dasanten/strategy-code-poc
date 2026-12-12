//! The Food an NPC city's workers and builders take for a far workplace or site (`CONTEXT.md`:
//! Crew food; #1379, #1892).

use csp_shared::balance::{set_out_food, WALK_TICKS_PER_TILE};
use csp_shared::footprint::is_at;
use csp_shared::terrain::{wrap_distance, TerrainMap};
use csp_shared::world::{
    Building, Good, GoodsSpot, PickUpOrder, ResidentOrder, Stock, Task, WorldState,
};
use serde_json::Value;

use super::run::tile;
use super::walk_to;
use crate::queries::goods::units_that_fit;
use crate::queries::names::{held, held_in, placed};
use crate::walk_time::walk_time;

/// A worker sent to a workplace further from the storage than `NPC_NODE_REACH` goes home for Food
/// while they still have what the walk home eats (`CONTEXT.md`: Crew food; Daniel, #1379): their Work
/// default's `foodAt` and `foodTake` are a far builder's (`far_site_food`). With the default `foodAt`
/// of a unit, Larkspur's quarry workers 270 tiles out set out home with none and went Down on the way.
pub(super) fn far_work_food(
    world: &mut WorldState,
    i: usize,
    place: &Building,
    storage: Option<usize>,
    terrain: Option<&TerrainMap>,
) {
    let Some(s) = storage else { return };
    let far = crate::npc_growth::far_site_food(
        world,
        i,
        &world.buildings[s],
        (place.x, place.y),
        terrain,
    );
    let (Some((at, take)), Some(script)) = (far, world.residents[i].script.as_mut()) else {
        return;
    };
    // Numbers as a script keeps them: a whole one reads back as one (`running-scripts-sound`).
    let num = csp_lang::plain::number_json;
    script.memory.insert("foodAt".into(), num(at));
    script.memory.insert("foodTake".into(), num(take));
}

/// A builder or worker walking out to a site or workplace within `NPC_NODE_REACH` of the storage
/// as the crow flies, whose found way there is longer than that, is far out all the same
/// (`CONTEXT.md`: Crew food; #1892: city2800's builders of a mine 158 tiles out walked 1,100
/// tiles round with 2 Food and went Down on the way). Their default's `foodAt` and `foodTake`
/// are set by the way's length as `far_site_food` sets them by the crow's, and while they carry
/// less than the walk there and back and their first days of work eat, they fetch it at the
/// storage first.
pub(super) fn far_by_the_way(world: &mut WorldState, i: usize, storage: Option<usize>) {
    use csp_shared::balance::{road_crew_food, NPC_NODE_REACH};
    use csp_shared::world::{FetchOrder, FetchPhase, GoodsPlace};
    let Some(s) = storage else { return };
    let r = &world.residents[i];
    let Some(script) = r.script.as_ref().filter(|s| s.script_id == 0) else { return };
    if !matches!(script.task, Some(Task::Build | Task::Work))
        || script.memory.get("foodAt").is_some()
    {
        return;
    }
    let Some(ResidentOrder::WalkTo(o)) = &r.order else { return };
    let Some(path) = &o.path else { return };
    let at = |k: &str| script.memory.get("at").and_then(|a| a.get(k)).and_then(Value::as_f64);
    if at("x") != Some(o.target.x) || at("y") != Some(o.target.y) {
        return;
    }
    let tiles = path.len() as f64;
    if tiles <= NPC_NODE_REACH {
        return;
    }
    let walk = tiles * WALK_TICKS_PER_TILE;
    let food_at = road_crew_food(walk);
    let want = set_out_food(walk) + food_at;
    let num = csp_lang::plain::number_json;
    let short = (want - held(&r.carried, Good::Food)).ceil();
    let in_store = held_in(world.buildings[s].stock.as_ref(), Good::Food).floor();
    let units = short.min(in_store).min(units_that_fit(r, Good::Food, world.tick as f64).floor());
    let storage_id = world.buildings[s].id.clone();
    let r = &mut world.residents[i];
    let memory = &mut r.script.as_mut().expect("its default").memory;
    memory.insert("foodAt".into(), num(food_at));
    memory.insert("foodTake".into(), num(want));
    if units >= 1.0 {
        r.order = Some(ResidentOrder::Fetch(FetchOrder {
            goods: [(Good::Food, Some(units))].into_iter().collect(),
            from: GoodsPlace::Storage { storage_id },
            phase: FetchPhase::Walking,
            path: None,
            progress: 0.0,
        }));
    }
}

/// Before a resident sets out for a workplace, they take the Food for the walk there and back and
/// their first days of work from the storage (`takeSetOutFood`). Whether they set out now.
pub(super) fn take_set_out_food(
    world: &mut WorldState,
    i: usize,
    place: usize,
    storage: usize,
    size: i32,
    terrain: Option<&TerrainMap>,
) -> bool {
    let food = held_in(world.buildings[storage].stock.as_ref(), Good::Food);
    if food <= 0.0 {
        return true;
    }
    let r = &world.residents[i];
    let pb = &world.buildings[place];
    let at = tile(world, i);
    let walk = match terrain {
        Some(t) => walk_time(world, t, &|_, _| true, r, at, (pb.x as i32, pb.y as i32)),
        None => wrap_distance(size, at, (pb.x as i32, pb.y as i32)) * WALK_TICKS_PER_TILE,
    };
    // Far out, what the walk home eats on top, as they go home for more before they lack it.
    let far = crate::npc_growth::far_site_food(
        world,
        i,
        &world.buildings[storage],
        (pb.x, pb.y),
        terrain,
    );
    let r = &world.residents[i];
    let short = set_out_food(walk) + far.map_or(0.0, |(at, _)| at) - held(&r.carried, Good::Food);
    if short <= 1e-9 {
        return true;
    }
    let sb = &world.buildings[storage];
    if !is_at(at, placed(sb), size) {
        let to = (sb.x, sb.y);
        walk_to(&mut world.residents[i], to);
        return false;
    }
    let units = food.min(short).min(units_that_fit(r, Good::Food, world.tick as f64));
    if units <= 0.0 {
        return true;
    }
    let from = GoodsSpot::Storage { storage_id: sb.id.clone() };
    world.residents[i].order = Some(ResidentOrder::PickUp(PickUpOrder {
        from,
        goods: Stock::from([(Good::Food, units)]),
    }));
    true
}
