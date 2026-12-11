//! What changes a resting city wakes it, in time for the same tick (`CONTEXT.md`: Waking). That
//! each order kind wakes what it changes is tried in `random_orders/waking_tests.rs`.

use std::sync::OnceLock;

use csp_shared::world::{
    Building, BuildingKind, ContractSide, Good, MercenaryContract, Pair, WorldState,
};
use serde_json::json;

use super::*;
use crate::game_test_world::{player, run_script, Game};
use crate::order_meta::ORDER_METAS;
use crate::resting::days::rest_of;
use crate::resting::{Wakes, DAY};

/// Player 1's starting city, at rest.
fn resting_city() -> (Game, String) {
    static WORLD: OnceLock<WorldState> = OnceLock::new();
    let (world, terrain) = crate::test_support::world_with_city();
    let city = world.cities[0].id.clone();
    let rested = WORLD.get_or_init(|| {
        let mut game = Game::new(world, terrain.clone()).checking(&["city-rests-sound"]);
        game.fed = false;
        while rest_of(&game.world, &city).is_none() {
            game.tick();
            assert!(game.world.tick < 10 * DAY, "the city never rests");
        }
        game.world
    });
    let mut game = Game::new(rested.clone(), terrain).checking(&["city-rests-sound"]);
    game.fed = false;
    (game, city)
}

fn of_kind(w: &WorldState, kind: BuildingKind) -> &csp_shared::world::Building {
    w.buildings.iter().find(|b| b.kind == kind).expect("one of that kind")
}

#[test]
fn every_order_kind_says_what_it_changes() {
    let silent: Vec<&str> =
        ORDER_METAS.iter().map(|m| m.kind).filter(|k| changes_of(k).is_none()).collect();
    assert!(
        silent.is_empty(),
        "{silent:?} do not say which cities they wake: name them in `changes_of`, \
         crates/csp-sim/src/resting/changes.rs"
    );
    assert_eq!(changes_of("constructor"), None);
}

/// An order to a resting city is carried out in the tick it would be in one awake: after that
/// tick the two worlds are the same.
#[test]
fn an_order_takes_effect_in_the_same_tick_as_in_a_city_awake() {
    let (game, _) = resting_city();
    let w = &game.world;
    let idle = |r: &&csp_shared::world::Resident| {
        r.script.as_ref().is_none_or(|s| s.task != Some(csp_shared::world::Task::Work))
    };
    let who = w.residents.iter().skip(1).find(idle).expect("one who does not work");
    let (farm, storage) = (of_kind(w, BuildingKind::Farm), of_kind(w, BuildingKind::Storage));
    let walk = json!({ "kind": "walkTo", "x": storage.x, "y": storage.y });
    let to = |mut order: serde_json::Value| {
        order["residentId"] = json!(who.id);
        order
    };
    let orders = [
        to(walk.clone()),
        to(json!({ "kind": "stop" })),
        to(json!({ "kind": "queue", "loop": false, "steps": [{ "order": walk }] })),
        to(json!({ "kind": "task", "task": "work", "workplaceId": farm.id })),
        to(json!({ "kind": "task", "task": "gather", "good": "wood" })),
        json!({ "kind": "formArmy", "name": "Guard", "residentIds": [who.id] }),
        json!({ "kind": "postOffer", "storageId": storage.id, "gives": "food", "givesUnits": 1,
            "wants": "wood", "wantsUnits": 1, "times": 1 }),
    ];
    for order in orders {
        let (mut rested, city) = resting_city();
        let (mut awake, _) = resting_city();
        wake(&mut awake.world, &mut awake.scratch, &city, Why::Changed);
        for game in [&mut rested, &mut awake] {
            assert_eq!(game.receive(1, order.clone()), "ack", "{order}");
            game.tick();
            assert!(rest_of(&game.world, &city).is_none(), "{order}");
        }
        assert_eq!(rested.scratch.rest.wakes.changed, 1, "{order}");
        rested.world.rest_changes = awake.world.rest_changes;
        assert!(rested.world == awake.world, "{order} is later in a resting city");
    }
}

/// A changed routine is measured again before the city rests.
#[test]
fn a_changed_city_is_measured_again() {
    let (mut game, city) = resting_city();
    let id = game.world.residents[2].id.clone();
    let stop = json!({ "kind": "stop", "residentId": id });
    assert_eq!(game.receive(1, stop), "ack");
    let measured_from = rest_of(&game.world, &city).unwrap().day.from;
    let changed_at = game.world.tick;
    game.tick();
    assert!(!game.world.city_rests.contains_key(&city), "no day of it counts");
    while rest_of(&game.world, &city).is_none() {
        game.tick();
        assert!(game.world.tick < changed_at + 10 * DAY, "it never rests again");
    }
    let from = rest_of(&game.world, &city).unwrap().day.from;
    assert!(from > measured_from && from >= changed_at, "{from}");
}

/// An order changes the day being measured too: the next would not go the same way.
#[test]
fn an_order_ends_the_day_being_measured() {
    let (mut game, city) = resting_city();
    wake(&mut game.world, &mut game.scratch, &city, Why::Changed);
    while !game.world.city_rests.contains_key(&city) {
        game.tick();
    }
    game.tick();
    let id = game.world.residents[2].id.clone();
    assert_eq!(game.receive(1, json!({ "kind": "stop", "residentId": id })), "ack");
    game.tick();
    assert!(!game.world.city_rests.contains_key(&city));
}

#[test]
fn a_new_version_of_a_script_wakes_the_cities_it_runs_in() {
    let (game, city) = resting_city();
    let runs = |w: &WorldState| w.residents.iter().find_map(|r| Some(r.script.as_ref()?.script_id));
    let id = runs(&game.world).expect("a script runs");
    let farm = of_kind(&game.world, BuildingKind::Farm).id.clone();
    let realm = game.world.realms[0].id.clone();
    for (edited, wakes) in [(id, true), (987, true), (988, false)] {
        let (mut game, _) = resting_city();
        let settings = game.world.workplace_settings.entry(realm.clone()).or_default();
        let picked = csp_shared::world::WorkplaceSettings { script_id: Some(987), params: None };
        settings.insert(farm.clone(), picked);
        let edited = Edited { script_id: edited, default_of: None };
        script_edited(&mut game.world, &mut game.scratch, edited);
        assert_eq!(rest_of(&game.world, &city).is_none(), wakes, "{edited:?}");
    }
}

/// A queue comes to its later steps by itself, however deep in its blocks they lie, and starts a
/// Task default by the task's name.
#[test]
fn a_new_version_of_a_script_a_queue_comes_to_wakes_the_city() {
    let step = |id: u32, order: serde_json::Value| json!({ "id": id, "order": order });
    let wait = step(1, json!({ "kind": "stop" }));
    let runs = step(3, json!({ "kind": "runScript", "scriptId": 987 }));
    let block = json!({ "id": 2, "repeat": "forever", "items": [runs.clone()] });
    let task = step(2, json!({ "kind": "task", "task": "gather", "good": "wood" }));
    for (later, script_id, default_of, wakes) in [
        (runs.clone(), 987, None, true),
        (block, 987, None, true),
        (runs, 988, None, false),
        (task.clone(), 988, Some((1, Task::Gather)), true),
        (task.clone(), 988, Some((1, Task::Explore)), false),
        (task.clone(), 988, Some((2, Task::Gather)), false),
        (task, 988, None, false),
    ] {
        let (mut game, city) = resting_city();
        game.world.residents[2].queue = serde_json::from_value(json!({
            "realmId": game.world.realms[0].id, "items": [wait, later], "current": 1,
            "startedAt": null, "loop": true, "nextStepId": 4
        }))
        .expect("a queue");
        let edited = Edited { script_id, default_of };
        script_edited(&mut game.world, &mut game.scratch, edited);
        assert_eq!(rest_of(&game.world, &city).is_none(), wakes, "{edited:?}: {later}");
    }
}

#[test]
fn a_directive_wakes_the_cities_of_its_target() {
    let (mut game, city) = resting_city();
    let input = json!({ "target": game.world.realms[0].id, "withAlliance": false, "reason": "War",
        "goals": [{ "kind": "soldiers", "count": 1 }] });
    let d = crate::directives::give_directive(&mut game.world, &input, "Daniel").expect("given");
    directive(&mut game.world, &mut game.scratch, "no such directive");
    assert!(rest_of(&game.world, &city).is_some());
    directive(&mut game.world, &mut game.scratch, &d.id);
    assert!(rest_of(&game.world, &city).is_none());
}

/// Someone of the city picked to go away, by a hirer or the Trade Organization, wakes it.
#[test]
fn one_hired_out_wakes_the_city() {
    let (mut game, city) = resting_city();
    let w = &mut game.world;
    let mut hirer = w.realms[0].clone();
    (hirer.id, hirer.user_id) = ("r2".into(), 2);
    w.realms.push(hirer);
    let contract = MercenaryContract {
        id: "c1".into(),
        lender_id: w.realms[0].id.clone(),
        hirer_id: "r2".into(),
        offered_by: ContractSide::Lender,
        resident_ids: vec![w.residents[2].id.clone()],
        days: 10.0,
        price_per_week: 1.0,
        storage_id: of_kind(w, BuildingKind::Storage).id.clone(),
        started_at: None,
        paid_weeks: 10.0,
    };
    w.contracts.push(contract);
    game.tick();
    assert!(rest_of(&game.world, &city).is_some(), "only offered");
    game.world.contracts[0].started_at = Some(game.world.tick as f64);
    game.tick();
    assert!(rest_of(&game.world, &city).is_none());
}

/// The Trade Organization picks the crews of its caravans and its army from all its people, those
/// at rest too.
#[test]
fn one_sent_out_with_a_caravan_wakes_the_city() {
    let (mut game, city) = resting_city();
    let w = &mut game.world;
    let crew = [w.residents[2].id.clone(), w.residents[3].id.clone()];
    let caravan = json!({ "id": "cv1", "postId": "p1", "carriageId": "k1", "driverId": crew[0],
        "escortIds": [crew[1]], "heading": "post", "stop": "storage", "toLoad": null,
        "holding": null, "job": null, "transfer": null });
    w.caravans.push(serde_json::from_value(caravan).expect("a caravan"));
    crate::resting::step_resting(&mut game.world, &game.terrain, &mut game.scratch);
    // Their city's day goes on without them, once they have left it.
    assert_eq!(game.scratch.rest.wakes, Wakes { traveller: 1, ..Wakes::default() });
    let Some(CityRest::Measured(day)) = game.world.city_rests.get(&city) else { panic!("no day") };
    assert!(crew.iter().all(|id| !day.stood.contains_key(id)), "{:?}", day.stood);
}

/// What someone does by their own script is their day; what it changes of another city is not that
/// city's.
#[test]
fn a_script_wakes_only_what_it_changes_of_others() {
    let order_of = |kind: &str, fields: serde_json::Value| OrderRequest {
        kind: kind.into(),
        fields: fields.as_object().expect("fields").clone(),
    };
    let (game, city) = resting_city();
    let me = game.world.residents[2].id.clone();
    let farm = of_kind(&game.world, BuildingKind::Farm).id.clone();
    let walk = order_of("walkTo", json!({ "residentId": me, "x": 1, "y": 1 }));
    let set = order_of("setWorkSettings", json!({ "buildingId": farm, "scriptId": null }));
    for (asked, by, wakes) in [(&walk, me.as_str(), false), (&set, "a stranger", true)] {
        let (mut game, _) = resting_city();
        order(&mut game.world, &mut game.scratch, &player(1), asked, By::Own(by));
        assert_eq!(rest_of(&game.world, &city).is_none(), wakes, "{asked:?}");
    }
    // In its own city awake it is part of the day being measured.
    let (mut game, _) = resting_city();
    wake(&mut game.world, &mut game.scratch, &city, Why::Changed);
    while !game.world.city_rests.contains_key(&city) {
        game.tick();
    }
    order(&mut game.world, &mut game.scratch, &player(1), &set, By::Own(&me));
    assert!(game.world.city_rests.contains_key(&city));
}

/// Reading wakes nobody: a script elsewhere finds the residents where they stood as the city went
/// to rest, and its stocks as they are by now.
#[test]
fn a_script_reads_a_resting_city_without_waking_it() {
    let (mut game, city) = resting_city();
    let storage = of_kind(&game.world, BuildingKind::Storage).id.clone();
    if let Some(csp_shared::world::CityRest::Resting(r)) = game.world.city_rests.get_mut(&city) {
        r.day.adds.buildings.entry(storage.clone()).or_default().stock.insert(Good::Stone, 7.0);
    }
    let held = |w: &WorldState| {
        let b = building_by_id(w, &storage).unwrap();
        b.stock.as_ref().and_then(|s| s.get(&Good::Stone)).copied().unwrap_or(0.0)
    };
    let (before, stood) = (held(&game.world), game.world.residents[2].clone());
    // A day goes by for the city alone: in a whole world a drifter comes to it with the day.
    game.world.tick += DAY;
    crate::resting::step_resting(&mut game.world, &game.terrain, &mut game.scratch);
    assert!(rest_of(&game.world, &city).is_some());
    let source = format!(
        "let s = building(\"{storage}\")\nfor (r of residents()) {{\nif (r.id == \"{}\") {{ memory.answer = [s.stock.stone, r.x, r.y] }}\n}}",
        stood.id
    );
    let me = game.world.residents[0].id.clone();
    let (answer, _) = run_script(&game.world, &game.terrain, &player(1), &me, &source);
    let expected = json!([(before + 7.0) as i64, stood.x as i64, stood.y as i64]);
    assert_eq!(answer, Some(expected));
    crate::resting::step_resting(&mut game.world, &game.terrain, &mut game.scratch);
    assert!(rest_of(&game.world, &city).is_some());
}

/// Where two cities' areas overlap, a neighbour may stand in one and walk off while it rests: it
/// rests on, and lists them no more. Found by the random orders on a world at rest.
#[test]
fn a_resting_city_lists_no_outsider_who_has_gone() {
    let (mut game, city) = resting_city();
    let hall = of_kind(&game.world, BuildingKind::TownHall).clone();
    let w = &mut game.world;
    let mut neighbour = w.residents[2].clone();
    (neighbour.id, neighbour.owner) = ("n1".into(), None);
    neighbour.city_id = Some("the next city".into());
    (neighbour.x, neighbour.y) = (hall.x, hall.y);
    w.residents.push(neighbour);
    w.cities[0].outsiders = Some(vec!["n1".into()]);
    let size = game.terrain.size;
    crate::outsiders::step_outsiders(w, size);
    assert_eq!(w.cities[0].outsiders, Some(vec!["n1".into()]));
    w.residents.last_mut().expect("the neighbour").x += 60.0;
    crate::outsiders::step_outsiders(w, size);
    assert_eq!(w.cities[0].outsiders, None);
    assert!(rest_of(w, &city).is_some());
}

/// Found by the game year: an NPC city paid for its mercenaries into the storage of a trading post
/// that rested on.
#[test]
fn a_week_paid_from_afar_wakes_the_city_it_is_paid_into() {
    let (mut game, city) = resting_city();
    let storage_id = of_kind(&game.world, BuildingKind::Storage).id.clone();
    let tick = game.world.tick as f64;
    game.world.contracts.push(MercenaryContract {
        id: "c1".into(),
        lender_id: "1".into(),
        hirer_id: "an NPC city".into(),
        offered_by: ContractSide::Hirer,
        resident_ids: vec![],
        days: 14.0,
        price_per_week: 8.0,
        storage_id,
        started_at: Some(tick),
        paid_weeks: 1.0,
    });
    weeks_paid(&mut game.world, &mut game.scratch);
    assert!(rest_of(&game.world, &city).is_some(), "the first week is paid");
    game.world.contracts[0].started_at = Some(tick - crate::queries::contract::TICKS_PER_GAME_WEEK);
    weeks_paid(&mut game.world, &mut game.scratch);
    assert!(rest_of(&game.world, &city).is_none(), "the second is paid now");
}

/// Found by the game year: a pair of which one was out in the land had a child on the way, carried
/// by the one at rest.
#[test]
fn a_child_on_the_way_wakes_the_city_of_the_pair() {
    let (mut game, city) = resting_city();
    let w = &mut game.world;
    let ids = [w.residents[1].id.clone(), w.residents[2].id.clone()];
    for (i, partner) in [(1, 1), (2, 0)] {
        w.residents[i].pair = Some(Pair { partner_id: ids[partner].clone(), since: 0.0 });
    }
    let births = [BirthAction::Carry { parent_ids: ids }];
    let food = |w: &mut WorldState, n: f64| {
        let of = w.buildings.iter_mut().filter(|b| b.kind == BuildingKind::Storage);
        for stock in of.filter_map(|b| b.stock.as_mut()) {
            stock.insert(Good::Food, n);
        }
    };
    let house = of_kind(w, BuildingKind::House).clone();
    w.buildings.extend((0..4).map(|n| Building { id: format!("house{n}"), ..house.clone() }));
    food(w, 0.0);
    child_on_the_way(&mut game.world, &mut game.scratch, &births);
    assert!(rest_of(&game.world, &city).is_some(), "there is no Food for a child");
    food(&mut game.world, 10_000.0);
    child_on_the_way(&mut game.world, &mut game.scratch, &births);
    assert!(rest_of(&game.world, &city).is_none());
}
