//! A Player's builder whose Build ends outside their city's area walks home into it (`CONTEXT.md`:
//! Construction site; #1914, decided overnight 2026-12-13, Daniel to confirm): left standing at
//! a far finished workplace, they would starve with no refill there.

mod build_common;
mod scripts_common;

use std::sync::Arc;

use build_common::*;
use csp_shared::balance::MAX_HUNGER;
use csp_shared::terrain::{Terrain, TerrainMap};
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{BuildingKind, ConstructionSite, Good, Stock, Task, WorldState};
use csp_sim::default_scripts::default_script;
use csp_sim::order_sender::OrderSender;
use csp_sim::orders::order_kinds;
use csp_sim::queries::city_area::in_city_area;
use csp_sim::script_runner::{ScriptHost, ScriptRunner};
use csp_sim::scripts::RunnableScript;
use csp_sim::tick::Scratch;
use csp_sim::walking::Walking;
use csp_sim::world::step_world;
use scripts_common::from;
use serde_json::json;

const SIZE: i32 = 48;
const BUILD: u64 = 1;
/// The lumber camp site, far outside the city's area around its town hall at (8, 8).
const CAMP: (i32, i32) = (30, 30);

/// Mara's realm r1 with city c1 at (8, 8), and w1 of c1 building a lumber camp site at `CAMP`,
/// nearly done, under the Build default, with Food on them; the city is `realm`'s.
fn far_site_world(realm: Option<&str>) -> (WorldState, TerrainMap) {
    let mut terrain = plains(SIZE);
    let mut world = empty_world(&terrain);
    world.realms.push(build_common::realm("r1", 1, "w1"));
    add_city(&mut world, "c1", realm, 8.0, 8.0);
    terrain.tiles[(CAMP.1 * SIZE + CAMP.0) as usize] = Terrain::Forest as u8;
    world.nodes.push(
        serde_json::from_value(json!({ "id": "n", "kind": "forest", "x": CAMP.0, "y": CAMP.1 }))
            .unwrap(),
    );
    let mut site = building("site", BuildingKind::LumberCamp, CAMP.0 as f64, CAMP.1 as f64);
    site.site =
        Some(ConstructionSite { delivered: Stock::new(), work: 2.0 * TICKS_PER_GAME_DAY - 5.0 });
    world.buildings.push(site);
    let mut r = new_resident("w1", Some("r1"), CAMP.0 as f64, CAMP.1 as f64);
    r.city_id = Some("c1".into());
    r.carried = Stock::from([(Good::Food, 5.0)]);
    let at = json!({ "x": CAMP.0, "y": CAMP.1 });
    r.order = Some(from(
        json!({ "kind": "build", "building": "lumberCamp", "at": at, "siteId": "site" }),
    ));
    r.script = Some(from(json!({
        "scriptId": BUILD, "memory": { "building": "lumberCamp", "at": at, "siteId": "site" }
    })));
    world.residents.push(r);
    (world, terrain)
}

/// A Player's library holding their Build default, as the server's does: a script of the task.
struct BuildHost;

impl ScriptHost for BuildHost {
    fn script(&self, _: u64) -> Option<RunnableScript> {
        let (name, source) = default_script(Task::Build);
        Some(RunnableScript {
            user_id: 1,
            name: name.into(),
            version: 1,
            source: source.into(),
            follows_default: true,
            task: Some(Task::Build),
        })
    }
    fn sender(&self, user_id: u64) -> Option<OrderSender> {
        Some(OrderSender::player(user_id, "Mara"))
    }
    fn explored(&self, _: u64, _: i32, _: i32) -> bool {
        true
    }
}

/// Runs the world with w1 running the Build default for `ticks`.
fn run(world: &mut WorldState, terrain: &TerrainMap, ticks: usize) {
    let mut runner =
        ScriptRunner::new(Arc::new(terrain.clone()), Arc::new(BuildHost), order_kinds());
    let mut walking = Walking::without_budget(Arc::new(terrain.clone()));
    let mut scratch = Scratch::default();
    for _ in 0..ticks {
        world.residents[0].hunger = MAX_HUNGER;
        let broken = runner.run_all(world, &mut scratch, true);
        assert!(broken.is_empty(), "{broken:?}");
        step_world(world, terrain, &mut scratch, Some(&mut walking), None);
    }
}

#[test]
fn a_players_builder_walks_home_once_a_far_site_is_finished() {
    let (mut world, terrain) = far_site_world(Some("r1"));
    run(&mut world, &terrain, 120);
    let camp = world.buildings.iter().find(|b| b.id == "site").unwrap();
    assert!(camp.site.is_none(), "the camp is finished");
    let w = &world.residents[0];
    assert!(in_city_area(&world, "c1", w.x, w.y, SIZE), "at {}, {}", w.x, w.y);
    assert!(w.script.is_none() && w.order.is_none(), "{:?}", w.order);
    assert_sound(&world, &terrain);
}

#[test]
fn a_builder_whose_build_ends_in_the_city_area_stays_there() {
    let (mut world, terrain) = far_site_world(Some("r1"));
    // The town hall beside the camp puts the camp in the city's area.
    let hall = world.buildings.iter_mut().find(|b| b.id == "c1-hall").unwrap();
    (hall.x, hall.y) = (34.0, 30.0);
    run(&mut world, &terrain, 60);
    let w = &world.residents[0];
    assert_eq!((w.x, w.y), (CAMP.0 as f64, CAMP.1 as f64));
    assert!(w.order.is_none());
}
