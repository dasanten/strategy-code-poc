//! The game clock (`CONTEXT.md`: Game time, ADR 0049): the world runs `GAME_CLOCK_SPEED` times
//! faster and a game day of it comes to the same as at the clock's normal speed, while social and
//! political timers run out after the same real time.
//!
//! `game_clock.json` is the same small world played at the normal speed. To write it again, set
//! `GAME_CLOCK_SPEED` to 1 (`crates/csp-shared/src/balance/clock.rs`), run
//! `CSP_WRITE_CLOCK=1 cargo nextest run -p csp-sim game_clock`, and set it back.

mod build_common;

use std::sync::Arc;

use build_common::*;
use csp_shared::balance::*;
use csp_shared::terrain::{Terrain, TerrainMap};
use csp_shared::time::{TICKS_PER_GAME_DAY, TICKS_PER_GAME_HOUR};
use csp_shared::world::{
    BuildingKind, Crime, Good, Resident, ResourceKind, ResourceNode, Standing, Stock, WorldState,
};
use csp_sim::crimes::step_crimes;
use csp_sim::standing::step_standing;
use csp_sim::tick::Scratch;
use csp_sim::walking::Walking;
use csp_sim::world::step_world;
use serde_json::{json, Value};

const SIZE: i32 = 512;
/// Ticks of a game day at the clock's normal speed, one real second each.
const NORMAL_DAY: f64 = 1440.0;
const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/game_clock.json");

fn terrain() -> TerrainMap {
    let mut t = plains(SIZE);
    t.tiles[30 * SIZE as usize + 40] = Terrain::Hills as u8;
    t
}

/// Realm r1 with a town at work: a farmer at the farm, a digger at the quarry, a builder at a
/// house with all its materials on site, a storage of Food, and three on their way for most of a
/// game day: a walker, a rider and a driver. Nobody but the farmer has anything to eat.
fn town(terrain: &TerrainMap) -> WorldState {
    let mut world = empty_world(terrain);
    world.realms.push(realm("r1", 7, "farmer"));
    world.nodes.push(ResourceNode::new("n1", ResourceKind::Stone, 40.0, 30.0));
    world.buildings.push(building("farm", BuildingKind::Farm, 20.0, 20.0));
    world.buildings.push(building("quarry", BuildingKind::Quarry, 40.0, 30.0));
    let mut store = building("store", BuildingKind::Storage, 24.0, 30.0);
    store.realm_id = Some("r1".into());
    store.stock = Some([(Good::Food, 1000.0)].into_iter().collect());
    world.buildings.push(store);
    let mut house = site("house", BuildingKind::House, 30.0, 30.0);
    house.realm_id = Some("r1".into());
    house.site.as_mut().unwrap().delivered =
        csp_sim::queries::building::build_materials(BuildingKind::House);
    world.buildings.push(house);
    resident(&mut world, "farmer", 20.0, 20.0);
    resident(&mut world, "digger", 40.0, 30.0);
    resident(&mut world, "builder", 30.0, 30.0);
    for (id, y) in [("walker", 100.0), ("rider", 110.0), ("driver", 120.0)] {
        resident(&mut world, id, 10.0, y);
    }
    at(&mut world, "farmer").carried = [(Good::Food, 10.0)].into_iter().collect();
    for (id, y) in [("h1", 110.0), ("h2", 120.0)] {
        world.horses.push(
            serde_json::from_value(json!({
                "id": id, "realmId": "r1", "cityId": null, "x": 10, "y": y, "hunger": 100,
                "health": 100, "name": "Rowan", "bornAt": 0, "stats": AVERAGE_HORSE_STATS,
            }))
            .expect("a horse"),
        );
    }
    world.carriages.push(
        serde_json::from_value(json!({
            "id": "k1", "realmId": "r1", "cityId": null, "x": 10, "y": 120, "horseId": "h2",
            "load": {},
        }))
        .expect("a carriage"),
    );
    at(&mut world, "rider").riding = Some("h1".into());
    let orders = [
        (
            "farmer",
            json!({ "kind": "workAt", "buildingId": "farm", "at": { "x": 20, "y": 20 }, "progress": 0 }),
        ),
        (
            "digger",
            json!({ "kind": "workAt", "buildingId": "quarry", "at": { "x": 40, "y": 30 }, "progress": 0 }),
        ),
        (
            "builder",
            json!({ "kind": "build", "building": "house", "at": { "x": 30, "y": 30 }, "siteId": "house" }),
        ),
        ("walker", json!({ "kind": "walkTo", "target": { "x": 180, "y": 100 }, "progress": 0 })),
        ("rider", json!({ "kind": "walkTo", "target": { "x": 250, "y": 110 }, "progress": 0 })),
        (
            "driver",
            json!({ "kind": "drive", "carriageId": "k1", "target": { "x": 250, "y": 120 }, "progress": 0 }),
        ),
    ];
    for (id, order) in orders {
        at(&mut world, id).order = Some(serde_json::from_value(order).expect("an order"));
    }
    world
}

fn held(stock: Option<&Stock>, good: Good) -> f64 {
    stock.and_then(|s| s.get(&good)).copied().unwrap_or(0.0)
}

/// What a game hour came to, in game terms, by name.
fn outcome(world: &WorldState) -> Value {
    let r = |id: &str| -> &Resident { world.residents.iter().find(|r| r.id == id).unwrap() };
    let piled = |good| world.piles.iter().map(|p| held(Some(&p.goods), good)).sum::<f64>();
    // What is made but not a whole unit yet counts too.
    let progress = |id: &str| match &r(id).order {
        Some(csp_shared::world::ResidentOrder::WorkAt(o)) => o.progress,
        _ => 0.0,
    };
    let house = world.buildings.iter().find(|b| b.id == "house").unwrap();
    let store = world.buildings.iter().find(|b| b.id == "store").unwrap();
    json!({
        "stock": {
            "food": piled(Good::Food) + progress("farmer"),
            "stone": piled(Good::Stone) + progress("digger"),
            "stored": held(store.stock.as_ref(), Good::Food),
        },
        // Work on the house in game days of one resident; finished, all of it.
        "work": house.site.as_ref().map_or(BUILD_WORK.get("house").unwrap(), |s| s.work)
            / TICKS_PER_GAME_DAY,
        "hunger": world.residents.iter().map(|r| r.hunger).collect::<Vec<_>>(),
        "health": world.residents.iter().map(|r| r.health).collect::<Vec<_>>(),
        "horses": world.horses.iter().map(|h| h.hunger).collect::<Vec<_>>(),
        "skill": r("farmer").skills.values().sum::<f64>(),
        "x": (["walker", "rider", "driver"].map(|id| r(id).x)),
    })
}

/// The town's outcome after each game hour of two game days.
fn played() -> Vec<Value> {
    let terrain = terrain();
    let mut world = town(&terrain);
    let mut walking = Walking::without_budget(Arc::new(terrain.clone()));
    let mut scratch = Scratch::default();
    (0..48)
        .map(|_| {
            for _ in 0..TICKS_PER_GAME_HOUR as usize {
                step_world(&mut world, &terrain, &mut scratch, Some(&mut walking), None);
            }
            assert_sound(&world, &terrain);
            outcome(&world)
        })
        .collect()
}

/// Asserts every number of `got` within `by` of the one of `want`, at `what`.
fn close(want: &Value, got: &Value, by: f64, what: &str) {
    match (want, got) {
        (Value::Object(w), Value::Object(_)) => {
            w.iter().for_each(|(k, w)| close(w, &got[k], by, &format!("{what}.{k}")))
        }
        (Value::Array(w), Value::Array(g)) => {
            assert_eq!(w.len(), g.len(), "{what}");
            w.iter()
                .zip(g)
                .enumerate()
                .for_each(|(i, (w, g))| close(w, g, by, &format!("{what}[{i}]")))
        }
        _ => {
            let (w, g) = (want.as_f64().unwrap(), got.as_f64().unwrap());
            assert!((w - g).abs() <= by, "{what}: {g}, at the normal speed {w}");
        }
    }
}

#[test]
fn a_game_day_comes_to_the_same_as_at_the_clocks_normal_speed() {
    let got = played();
    if std::env::var("CSP_WRITE_CLOCK").is_ok() {
        assert_eq!(GAME_CLOCK_SPEED, 1.0, "write it at the clock's normal speed");
        std::fs::write(FILE, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
        return;
    }
    let want: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(FILE).expect("the record")).unwrap();
    assert_eq!(want.len(), got.len());
    for (hour, (want, got)) in want.iter().zip(&got).enumerate() {
        let at = format!("game hour {}", hour + 1);
        // A stock to the unit, the rest to a tick of it, somebody on their way to a step.
        for (what, by) in [
            ("stock", 1.0),
            ("work", 0.01),
            ("hunger", 0.5),
            ("health", 0.5),
            ("horses", 0.5),
            ("skill", 0.02),
            ("x", 4.0),
        ] {
            close(&want[what], &got[what], by, &format!("{at}: {what}"));
        }
    }
}

#[test]
fn a_game_day_is_six_real_minutes_and_a_plains_tile_about_two_seconds() {
    // A tick is one real second.
    assert_eq!(TICKS_PER_GAME_DAY, 6.0 * 60.0);
    assert!((WALK_TICKS_PER_TILE - 2.0).abs() < 0.2);
}

/// Every timer that keeps its real length, with the ticks it took at the normal speed.
#[test]
fn social_and_political_timers_keep_their_real_length() {
    for (what, days, normal_days) in [
        ("the memory of a crime", CRIME_MEMORY_DAYS, 18.0),
        ("a persuaded city asks again", PERSUADE_ASK_AGAIN_DAYS, 18.0),
        ("a punishment gives up", TRADE_ORG_PUNISH.give_up_days, 12.0),
        ("the longest demand", DEMAND_MAX_DAYS, 60.0),
        ("a demand's default", DEMAND_DEFAULT_DAYS, 7.0),
        ("a Trade Org debt's demand", TRADE_ORG_DEBT_DEMAND_DAYS, 60.0),
        ("a city wavers", OUTWEIGH_HOLD_DAYS, 1.0),
        ("a direct offer", DIRECT_OFFER_DAYS, 60.0),
        ("an NPC city's demand", NPC_DEMAND_DAYS, 60.0),
        ("an NPC city demands again", NPC_DEMAND_AGAIN_DAYS, 120.0),
        ("a new realm's shelter", NEW_REALM_SHELTER_DAYS, 14.0),
        ("the longest contract", CONTRACT_MAX_DAYS, 120.0),
        ("someone Down", DOWN_DAYS, 60.0),
        ("a ruin collapses", RUIN_COLLAPSE_DAYS, 1800.0),
    ] {
        assert_eq!(days * TICKS_PER_GAME_DAY, normal_days * NORMAL_DAY, "{what}");
    }
    assert_eq!((ALLIANCE_LEAVE_DELAY, ALLIANCE_RECALL_DELAY), (3600.0, 3600.0));
}

#[test]
fn a_crime_is_forgotten_after_the_same_real_time() {
    let mut world = town(&terrain());
    let crime: Crime = serde_json::from_value(json!({
        "id": "crime1", "kind": "theft", "tick": 0, "x": 1, "y": 1,
        "culprit": { "residentId": "walker", "name": "Ann", "org": "r1", "orgName": "One" }, "victimOrg": "r2",
        "knownBy": ["r2"], "witnesses": [],
    }))
    .expect("a crime");
    world.crimes.push(crime);
    while !world.crimes.is_empty() {
        world.tick += 1;
        step_crimes(&mut world, SIZE);
        assert!(world.tick < 100_000);
    }
    assert_eq!(world.tick as f64, 18.0 * NORMAL_DAY);
}

#[test]
fn standing_fades_over_the_same_real_time() {
    let mut world = town(&terrain());
    world.realms.push(realm("r2", 8, "nobody"));
    world.standings.push(Standing { of: "r2".into(), toward: "r1".into(), value: -30.0 });
    let mut ticks = 0.0;
    while !world.standings.is_empty() {
        step_standing(&mut world);
        ticks += 1.0;
    }
    // A killing is forgotten in 75 game days of the normal speed, a little over a real day.
    assert!((ticks - 75.0 * NORMAL_DAY).abs() <= 1.0, "{ticks}");
}
