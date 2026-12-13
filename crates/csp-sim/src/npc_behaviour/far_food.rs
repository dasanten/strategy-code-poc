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

/// The far Food of `adults` of a city by the ways they walk: each one's way out (`far_by_the_way`),
/// and a daughter's people's to their mother's storage until theirs stands (`mothers_far_food`).
pub(super) fn far_food_by_the_way(
    world: &mut WorldState,
    city_id: &str,
    adults: &[usize],
    storage: Option<usize>,
    terrain: Option<&TerrainMap>,
) {
    for &i in adults {
        far_by_the_way(world, city_id, i, storage, terrain);
    }
    mothers_far_food(world, city_id, storage, adults, terrain);
}

/// Until a daughter's storage stands its builders and workers go to their mother's storage
/// `mothers` for Food (`CONTEXT.md`: Founding, "with Food for the way"; Daniel, 2026-11-19, #1379).
/// One whose site or workplace lies further from it than `NPC_NODE_REACH` gets the far Food a site
/// that far out from the storage gets (`far_site_food`), so they go while they still have what the
/// walk eats (#1933: Larkspur IV's builders, 850 tiles from their mother's storage, went on their
/// last unit and four of them went Down on the way).
fn mothers_far_food(
    world: &mut WorldState,
    city_id: &str,
    storage: Option<usize>,
    adults: &[usize],
    terrain: Option<&TerrainMap>,
) {
    if storage.is_some() {
        return;
    }
    let Some(mother) = crate::npc_founding::supplying_mother(world, city_id) else { return };
    let mother = mother.id.clone();
    let mothers = crate::world_index::building_of_city(world, &mother, |b| {
        b.kind == csp_shared::world::BuildingKind::Storage && b.site.is_none()
    });
    let Some(mothers) = mothers else { return };
    for &i in adults {
        mother_far_food(world, i, mothers, terrain);
    }
}

fn mother_far_food(world: &mut WorldState, i: usize, mothers: usize, terrain: Option<&TerrainMap>) {
    let r = &world.residents[i];
    let Some(script) = r.script.as_ref().filter(|s| s.script_id == 0) else { return };
    if !matches!(script.task, Some(Task::Build | Task::Work))
        || script.memory.get("foodAt").is_some()
    {
        return;
    }
    let at = |k: &str| script.memory.get("at").and_then(|a| a.get(k)).and_then(Value::as_f64);
    let (Some(x), Some(y)) = (at("x"), at("y")) else { return };
    let far =
        crate::npc_growth::far_site_food(world, i, &world.buildings[mothers], (x, y), terrain);
    let Some((food_at, take)) = far else { return };
    // Numbers as a script keeps them: a whole one reads back as one (`running-scripts-sound`).
    let num = csp_lang::plain::number_json;
    let memory = &mut world.residents[i].script.as_mut().expect("its default").memory;
    memory.insert("foodAt".into(), num(food_at));
    memory.insert("foodTake".into(), num(take));
}

/// A builder or worker walking out to a site or workplace within `NPC_NODE_REACH` of the storage
/// as the crow flies, whose found way there takes longer than that much plains, is far out all
/// the same (`CONTEXT.md`: Crew food; #1892: city2800's builders of a mine 158 tiles out walked
/// 1,100 tiles round with 2 Food and went Down on the way; city9380's builder of a mine 105 tiles
/// out went for Food on a unit, as near, and went Down on the way). Their default's `foodAt` and
/// `foodTake` are set by the way's walk as `far_site_food` sets them by the crow's, and while they carry
/// less than the walk there and back and their first days of work eat, they fetch it at the
/// storage first. A trader of the city goes as `trader_by_the_way` says.
fn far_by_the_way(
    world: &mut WorldState,
    city_id: &str,
    i: usize,
    storage: Option<usize>,
    terrain: Option<&TerrainMap>,
) {
    use csp_shared::balance::{road_crew_food, NPC_NODE_REACH};
    use csp_shared::world::{FetchOrder, FetchPhase, GoodsPlace};
    let Some(s) = storage else { return };
    if let Some(t) = terrain {
        trader_by_the_way(world, city_id, i, s, t);
    }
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
    // The walk as their pace on the way's ground makes it: one over mountains is far sooner than
    // one on plains (#1892: city9380's builder of a mine 105 tiles out).
    let walk = match terrain {
        Some(t) => crate::walk_time::path_ticks(t, r, path, world.tick as f64),
        None => path.len() as f64 * WALK_TICKS_PER_TILE,
    };
    if walk <= NPC_NODE_REACH * WALK_TICKS_PER_TILE {
        return;
    }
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

/// A trader of the city setting out with their load for the warehouse, still in the city's area,
/// whose found way there eats more than they carry for it there and back, with the days
/// `set_out_food` gives on top, fetches the rest at the storage first (`CONTEXT.md`: NPC trader;
/// #1892: city3002's trader took the Food for 462 tiles at plains pace, crossed mountains at less
/// than half that and went Down coming home).
fn trader_by_the_way(world: &mut WorldState, city_id: &str, i: usize, s: usize, t: &TerrainMap) {
    use crate::queries::residents::good_weight;
    use csp_shared::balance::{FOOD_PER_DAY, OWN_FOOD, SET_OUT_WORK_DAYS};
    use csp_shared::world::{FetchOrder, FetchPhase, GoodsPlace, StoreOrder, StorePhase};
    let r = &world.residents[i];
    let Some(ResidentOrder::WalkTo(o)) = &r.order else { return };
    let Some(path) = &o.path else { return };
    let runs = world.city_plans.get(city_id).and_then(|p| p.traders.as_ref());
    let Some(run) = runs.and_then(|runs| runs.iter().find(|run| run.resident_id == r.id)) else {
        return;
    };
    if run.loaded != Some(true) || run.sells.is_empty() || run.visiting_id.is_some() {
        return;
    }
    let to =
        run.warehouse_id.as_deref().and_then(|id| crate::world_index::building_by_id(world, id));
    if to.is_none_or(|w| (w.x, w.y) != (o.target.x, o.target.y)) {
        return;
    }
    let (x, y) = tile(world, i);
    if !crate::queries::city::in_city_area(world, city_id, x, y, t.size) {
        return;
    }
    let eats = crate::walk_time::path_food(world, t, r, path);
    let want = (2.0 * eats + SET_OUT_WORK_DAYS * FOOD_PER_DAY).ceil().max(OWN_FOOD);
    let has = held(&r.carried, Good::Food);
    let in_store = held_in(world.buildings[s].stock.as_ref(), Good::Food).floor();
    let units = (want - has).ceil().min(in_store);
    if units < 1.0 {
        return;
    }
    let storage_id = world.buildings[s].id.clone();
    let fits = units_that_fit(r, Good::Food, world.tick as f64).floor();
    let load = run.sells.keys().next().copied();
    // With no room for it, they put back first what is not for the run, as another job's goods
    // (#1936: city5426's trader kept 21 Wood and set out with 3 Food), then enough of their load:
    // never Food, which makes no room for Food.
    let not_for_run = |g: &Good| ![Good::Food, Good::Coins].contains(g) && Some(*g) != load;
    let other: Vec<Good> =
        r.carried.iter().filter(|(g, n)| not_for_run(g) && **n > 0.0).map(|(g, _)| *g).collect();
    let sells = load.filter(|g| *g != Good::Food && held(&r.carried, *g) >= 1.0);
    let back = match sells {
        _ if fits >= units => None,
        _ if !other.is_empty() => Some(other.into_iter().map(|g| (g, None)).collect()),
        Some(good) => {
            let weight = (units - fits) * good_weight(Good::Food);
            let back = (weight / good_weight(good)).ceil().min(held(&r.carried, good));
            Some([(good, Some(back))].into_iter().collect())
        }
        None => None,
    };
    if let Some(goods) = back {
        world.residents[i].order = Some(ResidentOrder::Store(StoreOrder {
            goods,
            to: GoodsPlace::Storage { storage_id },
            phase: StorePhase::Walking,
            own_food: Some(has + units),
            path: None,
            progress: 0.0,
        }));
        return;
    }
    if fits < 1.0 {
        return;
    }
    let units = units.min(fits);
    world.residents[i].order = Some(ResidentOrder::Fetch(FetchOrder {
        goods: [(Good::Food, Some(units))].into_iter().collect(),
        from: GoodsPlace::Storage { storage_id },
        phase: FetchPhase::Walking,
        path: None,
        progress: 0.0,
    }));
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
