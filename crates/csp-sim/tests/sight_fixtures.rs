//! Each side sees the same entities in Rust as in TypeScript (ADR 0030, `CONTEXT.md`: Sight):
//! `entitiesInSight` of every realm and city of the fixture worlds, compared as parsed JSON.

mod common;

use common::{assert_same_json, load_world, read_json};
use csp_sim::queries::warehouse::in_hqs_inner_ring;
use csp_sim::sight::{entities_in_sight, places_in_sight, SightCache};
use csp_sim::world_index::WorldIndex;
use serde_json::Value;

/// The stepped worlds with their sight, and the worlds of `sight.test.ts` with theirs.
const FIXTURES: [(&str, Option<&str>); 8] = [
    ("worlds/village-60.json", Some("worlds/village-60.sight.json")),
    ("worlds/village-1440.json", Some("worlds/village-1440.sight.json")),
    ("worlds/hq-60.json", Some("worlds/hq-60.sight.json")),
    ("worlds/hq-1440.json", Some("worlds/hq-1440.sight.json")),
    ("sight/city.json", None),
    ("sight/two-realms.json", None),
    ("sight/three-realms.json", None),
    ("sight/visitors.json", None),
];

#[test]
fn every_side_sees_what_it_sees_in_typescript() {
    let mut compared = 0;
    let mut inner_ring = 0;
    let mut kinds = std::collections::BTreeSet::new();
    for (world_file, sight_file) in FIXTURES {
        let (world, size, mut rest) = load_world(world_file);
        let sight = match sight_file {
            Some(f) => read_json(f),
            None => rest["sight"].take(),
        };
        let sides = sight.as_object().expect("sight by side");
        assert!(!sides.is_empty(), "{world_file}: no sides");
        let index = WorldIndex::new(&world, size);
        let mut cache = SightCache::open(size);
        for (side, want) in sides {
            let what = format!("{world_file} as seen by {side}");
            let seen = entities_in_sight(&world, &index, Some(side), None);
            for e in serde_json::to_value(&*seen).unwrap().as_array().unwrap() {
                if e.get("innerRing").is_some() {
                    let b = world.buildings.iter().find(|b| e["id"] == b.id.as_str()).unwrap();
                    assert!(in_hqs_inner_ring(&world, b, size), "{what}: {}", b.id);
                    inner_ring += 1;
                }
            }
            let as_now = |v: Value| without_wall_stone(&world, without_hire_spare(v));
            let mut want = as_now(want.clone());
            let seen_json = as_now(serde_json::to_value(&*seen).unwrap());
            // The residents it shows are as old by today's clock (Epics 113 and 132).
            csp_sim::fixture_ages::json_aged_as_today(&mut want, world.tick as f64);
            csp_sim::fixture_ages::json_same_born_at(&mut want, &seen_json);
            let want = &want;
            let (want_now, seen_now) = as_equipment_shows(want, &seen_json);
            assert_same_json(&what, &want_now, &common::without_coal(&seen_now));
            compared += seen.len();
            kinds.extend(seen.iter().map(|e| e.is()));
            // Through a cache, and the buildings looked up by square, the same.
            let cached = entities_in_sight(&world, &index, Some(side), Some(&mut cache));
            assert_eq!(cached, seen, "{what}, cached");
            let places = places_in_sight(&world, &index, side, None);
            let want_places: Vec<Value> = want
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| e["is"] == "building" || e["is"] == "city")
                .cloned()
                .collect();
            assert_same_json(
                &format!("{what}, places"),
                &Value::Array(want_places),
                &common::without_coal(&as_now(serde_json::to_value(&*places.seen).unwrap())),
            );
        }
    }
    // Enough of each kind of thing to mean something.
    assert!(compared > 3000, "only {compared} entities compared");
    assert!(inner_ring > 0, "no warehouse seen inside the HQ's inner ring");
    for kind in ["resident", "building", "city", "horse", "carriage", "pile"] {
        assert!(kinds.contains(kind), "no {kind} in any fixture");
    }
}

/// Leaves out how many residents an NPC city would lend (`hire.spare`): since T96.3 (ADR 0033) an
/// NPC city lends only its plan's spare hands and nobody while it feels threatened, which the
/// TypeScript fixtures predate. `queries::npc_trade` and `npc_hire` test it in Rust.
/// Since T107.3 (`CONTEXT.md`: Equipment, Seeing it) another realm's resident shows what they have
/// equipped and not their pack, unless one of the side's residents stands on their tile; the
/// TypeScript fixtures predate both. Leaves out `equipped` and, for each resident whose pack is no
/// longer sent, the fixture's `carried`, so every pack still sent is compared. `tests/equipment.rs`
/// (`seen`) tests the new rule.
fn as_equipment_shows(want: &Value, seen: &Value) -> (Value, Value) {
    let hidden: std::collections::HashSet<&str> = seen
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["is"] == "resident" && e["carried"].as_object().is_some_and(|c| c.is_empty()))
        .filter_map(|e| e["id"].as_str())
        .collect();
    let strip = |v: &Value, blank: bool| {
        let mut v = v.clone();
        for e in v.as_array_mut().into_iter().flatten() {
            if e["is"] != "resident" {
                continue;
            }
            let id = e["id"].as_str().unwrap_or_default().to_string();
            let o = e.as_object_mut().expect("an entity");
            o.remove("equipped");
            o.remove("condition");
            if blank && hidden.contains(id.as_str()) {
                o.insert("carried".into(), Value::Object(Default::default()));
            }
        }
        v
    };
    (strip(want, true), strip(seen, false))
}

/// Also without a city's temperament (T98.1) and stance (T98.4), and a warehouse's `innerRing`
/// (#1871), which the frozen TypeScript knew nothing of; Rust tests check them instead (the HQ's
/// warehouses are checked above).
fn without_hire_spare(mut v: Value) -> Value {
    for e in v.as_array_mut().into_iter().flatten() {
        e.as_object_mut().map(|o| o.remove("innerRing"));
        if let Some(o) = e.as_object_mut().filter(|o| o.get("is").is_some_and(|i| i == "city")) {
            o.remove("temperament");
            o.remove("stance");
        }
        if let Some(hire) = e.get_mut("hire").and_then(Value::as_object_mut) {
            hire.remove("spare");
        }
    }
    v
}

/// Leaves out the Stone a town's trade card shows (what it wants, its prices) while it sets Stone
/// aside for its wall (`CONTEXT.md`: NPC reserve; Daniel, 2026-11-19, Epic 113): the set-aside is
/// part of its reserve, which the frozen TypeScript knew nothing of. `npc_stone_walls` and
/// `needs_grow_tests` test it in Rust.
fn without_wall_stone(world: &csp_shared::world::WorldState, mut v: Value) -> Value {
    use csp_sim::npc_stone_walls::wall_stone_set_aside;
    let aside = |id: &str| {
        world
            .cities
            .iter()
            .find(|c| c.id == id)
            .is_some_and(|c| wall_stone_set_aside(world, c) > 0.0)
    };
    for e in v.as_array_mut().into_iter().flatten() {
        if e["is"] != "city" || !e["id"].as_str().is_some_and(aside) {
            continue;
        }
        if let Some(trade) = e.get_mut("trade").and_then(Value::as_array_mut) {
            trade.retain(|t| t["good"] != "stone");
        }
    }
    v
}
