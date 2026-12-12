//! A worker or builder of an NPC city whose workplace or site lies within its node reach as the
//! crow flies, but whose way there is far longer, takes the far Food all the same (`CONTEXT.md`:
//! Crew food; #1892: city2800's builders of a mine 158 tiles out walked 1,100 tiles round with 2
//! Food and went Down on the way).

use csp_shared::balance::{
    road_crew_food, set_out_food, MAX_HUNGER, NPC_NODE_REACH, NPC_VILLAGE, WALK_TICKS_PER_TILE,
};
use csp_shared::terrain::{Terrain, TerrainMap};
use csp_shared::world::{Building, BuildingKind, Good, Resident, Stat, Stock, WorldState};
use serde_json::json;

use super::put_to_work;
use crate::invariants::check_all;
use crate::npc_cities::found_npc_city;
use crate::npc_test_world::{plains, Runner};
use crate::queries::names::held;
use crate::random::Mulberry32;
use crate::residents::{new_resident, NewResident};
use crate::world::create_world;

/// Tiles east from the village's storage to its lumber camp: within its node reach.
const OUT: i32 = 120;
/// Half the length of the lake between them, north and south of the storage.
const LAKE: i32 = 250;

/// A village with plenty of Food, a lumber camp of no city `OUT` tiles east that it works, a lake
/// in between that the way goes round, and one adult of it at the storage with 2 Food, sent to
/// work the camp.
fn walled_camp() -> (WorldState, TerrainMap, (f64, f64)) {
    let mut terrain = plains(800);
    let mut world = create_world(&terrain, 1);
    let mut m = Mulberry32::new(7.0);
    let city = found_npc_city(&mut world, &terrain, &NPC_VILLAGE, 40, 40, &mut || m.next(), None);
    let si = world
        .buildings
        .iter()
        .position(|b| {
            b.city_id.as_deref() == Some(city.as_str()) && b.kind == BuildingKind::Storage
        })
        .unwrap();
    world.buildings[si].stock = Some(Stock::from([(Good::Food, 2000.0)]));
    let (sx, sy) = (world.buildings[si].x, world.buildings[si].y);
    let size = terrain.size;
    let at = (sx as i32 + OUT, sy as i32);
    let lake_x = sx as i32 + OUT / 2;
    for dy in -LAKE..=LAKE {
        let y = (sy as i32 + dy).rem_euclid(size);
        for x in lake_x..lake_x + 3 {
            terrain.tiles[(y * size + x) as usize] = Terrain::Lake as u8;
        }
    }
    terrain.tiles[(at.1 * size + at.0) as usize] = Terrain::Forest as u8;
    world.nodes.push(
        serde_json::from_value(json!({ "id": "n-camp", "kind": "forest", "x": at.0, "y": at.1 }))
            .unwrap(),
    );
    let camp: Building = serde_json::from_value(
        json!({ "id": "camp", "kind": "lumberCamp", "cityId": null, "x": at.0, "y": at.1 }),
    )
    .unwrap();
    world.buildings.push(camp.clone());
    let ci = world.cities.iter().position(|c| c.id == city).unwrap();
    world.cities[ci].workplace_ids.get_or_insert_with(Vec::new).push("camp".into());
    let mut m = Mulberry32::new(11.0);
    let fields =
        NewResident { id: "w1", owner: None, city_id: Some(&city), x: sx, y: sy, tick: 0.0 };
    let mut r = new_resident(&mut || m.next(), &fields, None);
    r.stats.strength = Stat { base: 10.0, trained: 0.0 };
    r.stats.agility = Stat { base: 10.0, trained: 0.0 };
    r.carried = Stock::from([(Good::Food, 2.0)]);
    r.hunger = MAX_HUNGER;
    put_to_work(&mut r, &camp);
    world.residents.push(r);
    (world, terrain, (sx, sy))
}

fn worker(world: &WorldState) -> &Resident {
    world.residents.iter().find(|r| r.id == "w1").expect("the worker")
}

#[test]
fn a_worker_whose_way_goes_far_round_takes_the_far_food() {
    let (mut world, terrain, storage) = walled_camp();
    let mut runner = Runner::new(&terrain);
    // As the crow flies the camp is near: the city sets no far Food when it sends them.
    runner.step(&mut world, &terrain);
    assert!(f64::from(OUT) < NPC_NODE_REACH);
    let memory =
        |w: &WorldState| worker(w).script.as_ref().expect("the Work default").memory.clone();
    assert!(memory(&world).get("foodAt").is_none(), "{:?}", memory(&world));
    // Once their way round the lake is found, it is far: they set the far Food by it.
    let mut set = None;
    for _ in 0..200 {
        runner.step(&mut world, &terrain);
        if let Some(at) = memory(&world).get("foodAt").and_then(|v| v.as_f64()) {
            set = Some(at);
            break;
        }
    }
    let food_at = set.unwrap_or_else(|| panic!("no far Food set: {:?}", worker(&world).order));
    let way = f64::from(2 * LAKE) * WALK_TICKS_PER_TILE;
    assert!(food_at >= road_crew_food(way), "foodAt {food_at}");
    // And they take it at the storage before they go round.
    let want = set_out_food(way);
    let mut fed = false;
    for _ in 0..300 {
        runner.step(&mut world, &terrain);
        let r = worker(&world);
        let near = (r.x - storage.0).abs() < f64::from(OUT / 2);
        assert!(near || held(&r.carried, Good::Food) >= want, "off with {:?}", r.carried);
        if held(&r.carried, Good::Food) >= want {
            fed = true;
            break;
        }
    }
    assert!(
        fed,
        "never took the far Food: {:?} {:?}",
        worker(&world).order,
        worker(&world).carried
    );
    assert_eq!(check_all(&world, &terrain), []);
}
