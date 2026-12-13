//! A builder of an NPC city whose site lies within its node reach, and whose found way there is
//! no longer than that, but slow, over mountains, takes the far Food all the same (`CONTEXT.md`:
//! Crew food; #1892: city9380's r9503, a builder of a mine about 105 tiles out, went for Food only
//! once out of it, on the Build default's `foodAt` of 1, and went Down on the way).

use csp_shared::balance::{
    road_crew_food, set_out_food, MAX_HUNGER, NPC_NODE_REACH, NPC_VILLAGE, WALK_TICKS_PER_TILE,
};
use csp_shared::terrain::{Terrain, TerrainMap};
use csp_shared::world::{BuildingKind, CityProject, Good, Resident, Stat, Stock, WorldState};

use crate::invariants::check_all;
use crate::npc_cities::found_npc_city;
use crate::npc_test_world::{plains, Runner};
use crate::queries::names::held;
use crate::random::Mulberry32;
use crate::residents::{new_resident, NewResident};
use crate::world::create_world;

/// Tiles east from the village's storage to the mine site: within its node reach.
const OUT: i32 = 120;
/// Where the mountains start, east of the storage beyond the wall, and how far they reach north
/// and south: the whole map, so the way crosses them.
const FOOT: i32 = 30;
const SPAN: i32 = 400;

/// A village with plenty of Food, an ore node `OUT` tiles east across mountains, and one adult of
/// it at the storage with 1 Food, sent to build a mine on the node.
fn mountain_mine() -> (WorldState, TerrainMap, (f64, f64)) {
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
    for y in sy as i32 - SPAN..sy as i32 + SPAN {
        for x in sx as i32 + FOOT..=sx as i32 + OUT + 5 {
            terrain.tiles[(y.rem_euclid(size) * size + x) as usize] = Terrain::Mountain as u8;
        }
    }
    let at = (sx + f64::from(OUT), sy);
    world.nodes.push(
        serde_json::from_value(
            serde_json::json!({ "id": "ore", "kind": "ironOre", "x": at.0, "y": at.1 }),
        )
        .unwrap(),
    );
    let mut m = Mulberry32::new(11.0);
    let fields =
        NewResident { id: "b1", owner: None, city_id: Some(&city), x: sx, y: sy, tick: 0.0 };
    let mut r = new_resident(&mut || m.next(), &fields, None);
    r.stats.strength = Stat { base: 10.0, trained: 0.0 };
    r.stats.agility = Stat { base: 10.0, trained: 0.0 };
    r.carried = Stock::from([(Good::Food, 1.0)]);
    r.hunger = MAX_HUNGER;
    world.residents.push(r);
    let i = world.residents.len() - 1;
    let project =
        CityProject::Build { building: BuildingKind::Mine, x: at.0, y: at.1, material: None };
    assert!(crate::npc_growth::take_part(&mut world, i, &project, Some(si), false, Some(&terrain)));
    (world, terrain, (sx, sy))
}

fn builder(world: &WorldState) -> &Resident {
    world.residents.iter().find(|r| r.id == "b1").expect("the builder")
}

#[test]
fn a_builder_whose_way_crosses_mountains_takes_the_far_food() {
    let (mut world, terrain, storage) = mountain_mine();
    // As the crow flies, and step for step, the site is near: the city sets no far Food.
    assert!(f64::from(OUT) < NPC_NODE_REACH);
    let memory =
        |w: &WorldState| builder(w).script.as_ref().expect("the Build default").memory.clone();
    assert!(memory(&world).get("foodAt").is_none(), "{:?}", memory(&world));
    let mut runner = Runner::new(&terrain);
    // Once their way over the mountains is found, it is slow: far, so they set the far Food by it.
    let mut set = None;
    for _ in 0..200 {
        runner.step(&mut world, &terrain);
        if let Some(at) = memory(&world).get("foodAt").and_then(|v| v.as_f64()) {
            set = Some(at);
            break;
        }
    }
    let food_at = set.unwrap_or_else(|| panic!("no far Food set: {:?}", builder(&world).order));
    // Over mountains at a little over a third of the plains pace.
    let way = f64::from(OUT - FOOT) * WALK_TICKS_PER_TILE / 0.4;
    assert!(food_at >= road_crew_food(way), "foodAt {food_at}");
    assert!(food_at > 1.0, "foodAt {food_at}");
    // And they take it at the storage before they cross.
    let want = set_out_food(way);
    let mut fed = false;
    for _ in 0..300 {
        runner.step(&mut world, &terrain);
        let r = builder(&world);
        let near = (r.x - storage.0).abs() < f64::from(FOOT);
        assert!(near || held(&r.carried, Good::Food) >= want, "off with {:?}", r.carried);
        if held(&r.carried, Good::Food) >= want {
            fed = true;
            break;
        }
    }
    assert!(
        fed,
        "never took the far Food: {:?} {:?}",
        builder(&world).order,
        builder(&world).carried
    );
    assert_eq!(check_all(&world, &terrain), []);
}
