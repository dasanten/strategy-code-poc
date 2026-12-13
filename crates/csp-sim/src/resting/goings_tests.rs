//! Daniel, 2026-12-10 (#1832): whoever is sent out is none of the home routine from that moment on.
//! Their setting out and coming home ends no measured day; what they take or bring does.

use csp_shared::balance::HUNGER_DAYS;
use csp_shared::world::{Good, ResidentOrder, Stock, Tile, WalkOrder};

use super::rest_tests::resting_village;
use super::*;
use crate::npc_test_world::{village, Village};
use crate::test_support::plains;

/// The village at the turn of a day on a wider map, its day just begun.
fn begun() -> (Village, Scratch) {
    let mut v = village(None);
    v.terrain = plains(600);
    v.world.tick = DAY;
    for r in &mut v.world.residents {
        r.hunger = 60.0;
    }
    let s = v.storage();
    v.world.buildings[s].stock = Some(Stock::from([(Good::Food, 200.0), (Good::Wood, 50.0)]));
    let mut scratch = Scratch::default();
    step_resting(&mut v.world, &v.terrain, &mut scratch);
    assert!(is(&v, "measuring"));
    (v, scratch)
}

fn is(v: &Village, what: &str) -> bool {
    what == match v.world.city_rests.get(&v.city) {
        None => "awake",
        Some(CityRest::Measuring(_)) => "measuring",
        Some(CityRest::Measured(_)) => "measured",
        Some(CityRest::Resting(_)) => "resting",
    }
}

/// Lets so many ticks pass in which everyone gets hungrier and does nothing else.
fn pass(v: &mut Village, scratch: &mut Scratch, ticks: u64) {
    v.world.tick += ticks;
    for r in &mut v.world.residents {
        r.hunger -= 100.0 / HUNGER_DAYS * ticks as f64 / DAY as f64;
    }
    step_resting(&mut v.world, &v.terrain, scratch);
}

/// Sends the first resident far off, or has them do nothing.
fn send(v: &mut Village, out: bool) {
    let target = Tile { x: 334.0, y: 334.0 };
    let walk = WalkOrder { target, path: None, progress: 0.0, army: None };
    v.world.residents[0].order = out.then_some(ResidentOrder::WalkTo(walk));
}

fn stand(v: &mut Village, far: bool) {
    let at = if far { 334.0 } else { v.home.x };
    (v.world.residents[0].x, v.world.residents[0].y) = (at, at);
}

fn store(v: &mut Village, good: Good, n: f64) {
    let s = v.storage();
    *v.world.buildings[s].stock.as_mut().unwrap().entry(good).or_default() += n;
}

/// The first resident eats a unit of the city's Food.
fn eat(v: &mut Village) {
    store(v, Good::Food, -1.0);
    v.world.residents[0].hunger += crate::survival::FILL_PER_FOOD;
}

/// The Food each day like the one the village rests on adds, and whether the first resident rests.
fn rests_on(v: &Village) -> (f64, bool) {
    let rest = days::rest_of(&v.world, &v.city).expect("a resting village");
    let s = &v.world.buildings[v.storage()].id;
    let food = rest.day.adds.buildings.get(s).map_or(0.0, |b| b.stock[&Good::Food]);
    (food, rest.day.stood.contains_key(&v.world.residents[0].id))
}

fn same(a: (f64, bool), b: (f64, bool)) {
    assert!((a.0 - b.0).abs() < 0.05 && a.1 == b.1, "{a:?}, not {b:?}");
}

/// What a village rests on whose first resident is away, or at home, all day.
fn all_day(away: bool) -> (f64, bool) {
    let (mut v, mut scratch) = begun();
    if away {
        v.world.city_rests.clear();
        stand(&mut v, true);
        v.world.tick += DAY;
        step_resting(&mut v.world, &v.terrain, &mut scratch);
    }
    pass(&mut v, &mut scratch, DAY);
    rests_on(&v)
}

#[test]
fn a_day_somebody_sets_out_in_goes_on_as_if_they_had_been_gone_all_day() {
    let (mut v, mut scratch) = begun();
    pass(&mut v, &mut scratch, DAY / 2);
    eat(&mut v);
    pass(&mut v, &mut scratch, 1);
    send(&mut v, true);
    pass(&mut v, &mut scratch, 1);
    assert!(is(&v, "measuring"));
    stand(&mut v, true);
    pass(&mut v, &mut scratch, DAY / 2 - 2);
    let without = all_day(true);
    assert!(!without.1 && all_day(false).1 && without.0 > all_day(false).0 + 0.3);
    same(rests_on(&v), without);
}

#[test]
fn a_day_somebody_comes_home_in_goes_on_as_if_they_had_been_there_all_day() {
    let (mut v, mut scratch) = begun();
    stand(&mut v, true);
    pass(&mut v, &mut scratch, DAY / 2);
    stand(&mut v, false);
    pass(&mut v, &mut scratch, DAY / 2);
    same(rests_on(&v), all_day(false));
}

#[test]
fn a_city_waits_with_going_to_rest_until_whoever_is_sent_out_has_left() {
    let (mut v, mut scratch) = begun();
    send(&mut v, true);
    pass(&mut v, &mut scratch, 1);
    pass(&mut v, &mut scratch, DAY - 1);
    assert!(is(&v, "measured"), "they are still in its reach");
    pass(&mut v, &mut scratch, 1);
    assert!(is(&v, "measured"));
    stand(&mut v, true);
    pass(&mut v, &mut scratch, 1);
    same(rests_on(&v), all_day(true));
}

#[test]
fn what_somebody_sent_out_takes_or_brings_ends_the_day() {
    // Taken from the storage at home, as a road's builder takes Stone, and carried out.
    let (mut v, mut scratch) = begun();
    v.world.residents[0].carried.insert(Good::Stone, 4.0);
    pass(&mut v, &mut scratch, 1);
    assert!(is(&v, "measuring"));
    send(&mut v, true);
    pass(&mut v, &mut scratch, 1);
    assert!(is(&v, "awake"));
    // Or once they were sent.
    let (mut v, mut scratch) = begun();
    send(&mut v, true);
    pass(&mut v, &mut scratch, 1);
    store(&mut v, Good::Wood, -5.0);
    v.world.residents[0].carried.insert(Good::Wood, 5.0);
    pass(&mut v, &mut scratch, 1);
    assert!(is(&v, "awake"));
    // Brought home; the Food for the way that is left is their own.
    for (good, n, ends) in
        [(Good::Wood, 5.0, true), (Good::Food, 2.0, false), (Good::Food, 9.0, false)]
    {
        let (mut v, mut scratch) = begun();
        stand(&mut v, true);
        pass(&mut v, &mut scratch, 1);
        v.world.residents[0].carried = Stock::from([(good, n)]);
        pass(&mut v, &mut scratch, 1);
        assert!(is(&v, "measuring"), "what they do out there is none of it");
        stand(&mut v, false);
        pass(&mut v, &mut scratch, 1);
        assert_eq!(is(&v, "awake"), ends, "{n} {good:?}");
    }
}

/// Daniel, 2026-12-11 (#1849): the Food for their way is their own, and the city's is put right for it.
#[test]
fn the_food_somebody_takes_along_for_their_way_is_none_of_the_day() {
    let takes = |v: &mut Village, n: f64| {
        store(v, Good::Food, -n);
        *v.world.residents[0].carried.entry(Good::Food).or_default() += n;
    };
    // Before they are sent, and once more while still in the reach.
    let (mut v, mut scratch) = begun();
    pass(&mut v, &mut scratch, 1);
    takes(&mut v, 7.0);
    pass(&mut v, &mut scratch, 1);
    send(&mut v, true);
    pass(&mut v, &mut scratch, 1);
    assert!(is(&v, "measuring"));
    takes(&mut v, 2.0);
    pass(&mut v, &mut scratch, 1);
    // A bite on the way is none of the city's.
    *v.world.residents[0].carried.get_mut(&Good::Food).unwrap() -= 1.0;
    v.world.residents[0].hunger += crate::survival::FILL_PER_FOOD;
    pass(&mut v, &mut scratch, 1);
    assert!(is(&v, "measuring"));
    stand(&mut v, true);
    pass(&mut v, &mut scratch, DAY - 5);
    same(rests_on(&v), all_day(true));
}

#[test]
fn the_food_somebody_still_has_when_they_come_home_is_none_of_the_day() {
    for puts in [0.0, 7.0] {
        let (mut v, mut scratch) = begun();
        stand(&mut v, true);
        pass(&mut v, &mut scratch, 1);
        *v.world.residents[0].carried.entry(Good::Food).or_default() += 9.0;
        pass(&mut v, &mut scratch, DAY / 2);
        stand(&mut v, false);
        pass(&mut v, &mut scratch, 1);
        assert!(is(&v, "measuring"));
        store(&mut v, Good::Food, puts);
        *v.world.residents[0].carried.get_mut(&Good::Food).unwrap() -= puts;
        pass(&mut v, &mut scratch, DAY / 2 - 2);
        same(rests_on(&v), all_day(false));
    }
}

/// Food they load on a carriage is cargo, as it was.
#[test]
fn food_put_on_a_carriage_by_one_sent_out_is_no_food_for_their_way() {
    for (from_storage, ends) in [(true, true), (false, false)] {
        let mut v = begun().0;
        let (city, x, y) = (v.city.clone(), v.home.x, v.home.y);
        let carriage = serde_json::json!({
            "id": "k", "realmId": null, "cityId": city, "x": x, "y": y, "load": {}
        });
        v.world.carriages.push(serde_json::from_value(carriage).expect("a carriage"));
        v.world.city_rests.clear();
        v.world.tick += DAY;
        v.world.residents[0].carried.insert(Good::Food, 2.0);
        let mut scratch = Scratch::default();
        step_resting(&mut v.world, &v.terrain, &mut scratch);
        v.world.residents[0].aboard = Some("k".into());
        send(&mut v, true);
        pass(&mut v, &mut scratch, 1);
        assert!(is(&v, "measuring"));
        if from_storage {
            store(&mut v, Good::Food, -2.0);
        } else {
            v.world.residents[0].carried.shift_remove(&Good::Food);
        }
        v.world.carriages[0].load.insert(Good::Food, 2.0);
        pass(&mut v, &mut scratch, 1);
        assert_eq!(is(&v, "awake"), ends, "from the storage: {from_storage}");
    }
}

#[test]
fn a_carriage_that_leaves_loaded_ends_the_day() {
    for (load, ends) in [(0.0, false), (9.0, true)] {
        let mut v = begun().0;
        let (city, x, y) = (v.city.clone(), v.home.x, v.home.y);
        let carriage = serde_json::json!({
            "id": "k", "realmId": null, "cityId": city, "x": x, "y": y, "load": {}
        });
        v.world.carriages.push(serde_json::from_value(carriage).expect("a carriage"));
        v.world.city_rests.clear();
        v.world.tick += DAY;
        let mut scratch = Scratch::default();
        step_resting(&mut v.world, &v.terrain, &mut scratch);
        v.world.carriages[0].load.insert(Good::Wood, load);
        pass(&mut v, &mut scratch, 1);
        assert!(is(&v, "measuring"), "loaded at home");
        v.world.residents[0].aboard = Some("k".into());
        send(&mut v, true);
        pass(&mut v, &mut scratch, 1);
        assert_eq!(is(&v, "awake"), ends);
    }
}

#[test]
fn a_resting_city_one_of_its_own_comes_home_to_with_empty_hands_rests_on_with_them() {
    let mut v = resting_village();
    let mut scratch = Scratch::default();
    let before = days::rest_of(&v.world, &v.city).unwrap().day.clone();
    let away = v.world.residents.iter().position(|r| !before.stood.contains_key(&r.id));
    assert_eq!(away, None, "everyone rests");
    // One of them is out and not of the routine.
    let who = v.world.residents[0].id.clone();
    let Some(CityRest::Resting(rest)) = v.world.city_rests.get_mut(&v.city) else { panic!() };
    rest.day.stood.shift_remove(&who);
    v.world.rest_changes += 1;
    v.world.residents[0].carried.clear();
    v.world.tick += 1;
    step_resting(&mut v.world, &v.terrain, &mut scratch);
    let rest = days::rest_of(&v.world, &v.city).expect("rests again at once");
    assert!(rest.day.stood.contains_key(&who));
    assert_eq!((rest.since, rest.day.from), (v.world.tick, before.from), "on the same day");
}

/// Bug #1842: a town rested on with the soldiers it kept for those who had died far out.
#[test]
fn a_resting_city_one_of_whose_people_is_lost_far_out_wakes() {
    for (dies, wakes) in [(true, true), (false, true), (false, false)] {
        let (mut v, mut scratch) = begun();
        stand(&mut v, true);
        pass(&mut v, &mut scratch, DAY);
        assert!(!rests_on(&v).1, "they are out in the land");
        pass(&mut v, &mut scratch, 1);
        assert!(is(&v, "resting"));
        let who = v.world.residents[0].id.clone();
        if dies {
            let size = v.terrain.size;
            let cause = csp_shared::world::DeathCause::OldAge;
            crate::survival::die_all(&mut v.world, &[who], cause, size, None);
        } else if wakes {
            v.world.residents[0].city_id = None;
        }
        pass(&mut v, &mut scratch, 1);
        assert_eq!(is(&v, "awake"), wakes, "dies: {dies}");
    }
}
