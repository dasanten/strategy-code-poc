//! A house a Player orders from the realm bar's Build, built by one armed builder from the
//! who-list (#1893): an unarmed outsider coming into the city's area while they build it raises
//! the Alarm, and the Alarm default only notes them (`CONTEXT.md`: Outsider) and lets the builder
//! go back to the house, so it is built in about the time it takes without them.

mod build_common;
mod scripts_common;

use build_common::{add_city, building, new_resident, plains, player, realm};
use csp_shared::balance::OWN_FOOD;
use csp_shared::world::{BuildingKind, Good, Stock, WorldState};
use csp_sim::world::create_world;
use scripts_common::Game;
use serde_json::json;

const AT: (f64, f64) = (10.0, 10.0);
/// The tick the outsider comes in at: the builder is at work on the house by then.
const COMES_IN: u64 = 60;

/// Mara's realm r1 (Player 7) with city c1 and its storage of Wood and Food by the house's tile;
/// w1 of c1, armed with a Spear, a few tiles off. x1 of realm r2, unarmed, far off.
fn game() -> Game {
    let terrain = plains(64);
    let mut world = create_world(&terrain, 1);
    world.realms.push(realm("r1", 7, "w1"));
    world.realms.push(realm("r2", 8, "x1"));
    add_city(&mut world, "c1", Some("r1"), 14.0, 14.0);
    let mut s1 = building("s1", BuildingKind::Storage, 13.0, 10.0);
    s1.city_id = Some("c1".into());
    s1.stock = Some(Stock::from([(Good::Wood, 100.0), (Good::Food, 50.0)]));
    world.buildings.push(s1);
    let mut w1 = new_resident("w1", Some("r1"), 16.0, 12.0);
    w1.city_id = Some("c1".into());
    w1.carried = Stock::from([(Good::Food, OWN_FOOD), (Good::Spear, 1.0)]);
    world.residents.push(w1);
    world.residents.push(new_resident("x1", Some("r2"), 60.0, 60.0));
    let mut g = Game::new(world, terrain, player(7));
    let order = json!({
        "kind": "task", "task": "build", "building": "house", "at": { "x": AT.0, "y": AT.1 }
    });
    g.give_to("w1", order);
    g
}

fn built(world: &WorldState) -> bool {
    world.buildings.iter().any(|b| b.kind == BuildingKind::House && b.site.is_none())
}

/// The tick the house is built at, x1 coming in next to the builder at `COMES_IN` if `outsider`.
fn built_at(outsider: bool) -> (u64, Game) {
    let mut g = game();
    for _ in 0..2000 {
        if built(&g.world) {
            break;
        }
        if outsider && g.world.tick == COMES_IN {
            let x1 = g.world.residents.iter_mut().find(|r| r.id == "x1").unwrap();
            (x1.x, x1.y, x1.order) = (AT.0 + 2.0, AT.1, None);
        }
        g.tick();
    }
    assert!(built(&g.world), "the house is not built by tick {}", g.world.tick);
    (g.world.tick, g)
}

#[test]
fn an_unarmed_outsider_coming_by_costs_the_builder_only_a_look() {
    let (alone, _) = built_at(false);
    let (with, g) = built_at(true);
    // The Alarm reached them, and the Alarm default noted the outsider and ended.
    let log = serde_json::to_string(&g.r("w1").script_log).unwrap();
    assert!(log.contains("came into the area, unarmed"), "{log}");
    assert!(g.r("w1").script.as_ref().and_then(|s| s.last_error.as_ref()).is_none());
    assert!(with <= alone + 3, "built at tick {with}, {alone} without the outsider");
    // Within the two game days the realm bar's Build flow waits for it.
    assert!(alone < 2 * csp_shared::time::TICKS_PER_GAME_DAY as u64, "built at tick {alone}");
}
