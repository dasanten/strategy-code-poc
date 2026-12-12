//! An explorer's Food (`CONTEXT.md`: Explore): what one sets out with, and the Food left over put
//! back at the first storage of their own they stand at, before they fetch for anything else.

use csp_shared::balance::{EXPLORE_FOOD_TAKE, EXPLORE_RIDER_FOOD_TAKE, OWN_FOOD};
use csp_shared::world::{BuildingKind, Good, RunningScript, Stock, WorldState};

use super::*;
use crate::test_world::{add_city, building, empty_world, realm, resident};

/// Realm r1 with city c1 (town hall at 20,20) and its storage s1 at (10, 10) holding 5 Wood; w1
/// back from exploring at (30, 30) with 12 Food. A storage s2 of nobody's city at (40, 40).
fn back_from_exploring() -> WorldState {
    let mut world = empty_world();
    realm(&mut world, "r1", 7, "w1");
    add_city(&mut world, "c1", Some("r1"), 20.0, 20.0, None);
    let s1 = building(&mut world, "s1", BuildingKind::Storage, Some("c1"), 10.0, 10.0);
    world.buildings[s1].stock = Some(Stock::from([(Good::Wood, 5.0)]));
    add_city(&mut world, "c2", None, 50.0, 50.0, None);
    building(&mut world, "s2", BuildingKind::Storage, Some("c2"), 40.0, 40.0);
    let w1 = resident(&mut world, "w1", Some("r1"), 30.0, 30.0);
    world.residents[w1].city_id = Some("c1".into());
    world.residents[w1].carried = Stock::from([(Good::Food, 12.0), (Good::Stone, 2.0)]);
    world.residents[w1].explore_food = Some(0);
    world
}

fn food_in(world: &WorldState, storage: &str) -> f64 {
    let b = world.buildings.iter().find(|b| b.id == storage).unwrap();
    b.stock.as_ref().and_then(|s| s.get(&Good::Food).copied()).unwrap_or(0.0)
}

fn carried(world: &WorldState, good: Good) -> f64 {
    world.residents[0].carried.get(&good).copied().unwrap_or(0.0)
}

fn explore_script() -> RunningScript {
    serde_json::from_value(serde_json::json!({
        "scriptId": 1, "task": "explore", "memory": {}
    }))
    .unwrap()
}

#[test]
fn an_explorer_takes_food_for_the_set_days_never_more_than_fits() {
    let mut world = back_from_exploring();
    let r = &mut world.residents[0];
    r.carried = Stock::new();
    assert_eq!(explore_food_take(r, 0.0), EXPLORE_FOOD_TAKE);
    // Beyond what they carry already.
    r.carried = Stock::from([(Good::Food, 3.0)]);
    assert_eq!(explore_food_take(r, 0.0), EXPLORE_FOOD_TAKE - 3.0);
    r.carried = Stock::from([(Good::Food, 40.0)]);
    assert_eq!(explore_food_take(r, 0.0), 0.0);
    // Riding, for the horse too.
    r.carried = Stock::new();
    r.riding = Some("h1".into());
    assert_eq!(explore_food_take(r, 0.0), EXPLORE_RIDER_FOOD_TAKE);
    // Never more than fits: 28 stone leaves room for 2 Food.
    r.carried = Stock::from([(Good::Stone, 28.0)]);
    assert_eq!(explore_food_take(r, 0.0), 2.0);
}

#[test]
fn the_food_left_over_goes_into_the_first_storage_of_their_own_they_stand_at() {
    let mut world = back_from_exploring();
    // Out in the wild, and at a storage of another city: they keep it.
    put_back_explore_food(&mut world);
    assert_eq!(carried(&world, Good::Food), 12.0);
    (world.residents[0].x, world.residents[0].y) = (40.0, 40.0);
    put_back_explore_food(&mut world);
    assert_eq!(carried(&world, Good::Food), 12.0);
    assert_eq!(food_in(&world, "s2"), 0.0);
    // At their own: all but their own food goes in, nothing else, and the mark goes.
    (world.residents[0].x, world.residents[0].y) = (11.0, 11.0);
    put_back_explore_food(&mut world);
    assert_eq!(carried(&world, Good::Food), OWN_FOOD);
    assert_eq!(carried(&world, Good::Stone), 2.0);
    assert_eq!(food_in(&world, "s1"), 12.0 - OWN_FOOD);
    assert_eq!(world.residents[0].explore_food, None);
    // Once only: Food they take later stays with them.
    world.residents[0].carried.insert(Good::Food, 9.0);
    put_back_explore_food(&mut world);
    assert_eq!(carried(&world, Good::Food), 9.0);
}

#[test]
fn an_explorer_is_marked_and_keeps_their_food_while_exploring() {
    let mut world = back_from_exploring();
    world.residents[0].explore_food = None;
    (world.residents[0].x, world.residents[0].y) = (10.0, 10.0);
    world.residents[0].script = Some(explore_script());
    put_back_explore_food(&mut world);
    assert_eq!(world.residents[0].explore_food, Some(0));
    assert_eq!(carried(&world, Good::Food), 12.0);
    // Struck, with the Explore script set aside: still exploring.
    let script = world.residents[0].script.take();
    world.residents[0].interrupted =
        Some(serde_json::from_value(serde_json::json!({ "order": null })).unwrap());
    world.residents[0].interrupted.as_mut().unwrap().script = script;
    put_back_explore_food(&mut world);
    assert_eq!(carried(&world, Good::Food), 12.0);
    // Stopped: it goes back.
    world.residents[0].interrupted = None;
    put_back_explore_food(&mut world);
    assert_eq!(carried(&world, Good::Food), OWN_FOOD);
}

#[test]
fn the_mark_goes_once_they_carry_no_more_than_their_own_food() {
    let mut world = back_from_exploring();
    world.residents[0].carried.insert(Good::Food, OWN_FOOD);
    put_back_explore_food(&mut world);
    assert_eq!(world.residents[0].explore_food, None);
    // A resident of no realm puts it back at their city's storage.
    let mut world = back_from_exploring();
    world.realms.clear();
    world.cities[0].realm_id = None;
    world.residents[0].owner = None;
    (world.residents[0].x, world.residents[0].y) = (10.0, 10.0);
    put_back_explore_food(&mut world);
    assert_eq!(food_in(&world, "s1"), 12.0 - OWN_FOOD);
}

#[test]
fn the_invariant_holds_after_the_rule_and_catches_food_left_over_at_a_storage() {
    let mut world = back_from_exploring();
    (world.residents[0].x, world.residents[0].y) = (10.0, 10.0);
    assert_eq!(explore_food_put_back(&world).len(), 1);
    put_back_explore_food(&mut world);
    assert_eq!(explore_food_put_back(&world), vec![]);
    // Exploring, or out of their storage, is no fault.
    let mut out = back_from_exploring();
    assert_eq!(explore_food_put_back(&out), vec![]);
    (out.residents[0].x, out.residents[0].y) = (10.0, 10.0);
    out.residents[0].script = Some(explore_script());
    assert_eq!(explore_food_put_back(&out), vec![]);
}
