//! Cities that rest (`CONTEXT.md`: Resting city, Waking, Back to rest): what wakes them in time,
//! what they cost and what they come back as.

use std::sync::OnceLock;

use csp_shared::balance::{ticks_for_age, ADULT_AGE, CARRYING_TICKS, REST_DAYS_MAX};
use csp_shared::world::{Carrying, Good, SkillName, StatRecord, Stock, VeinStock, WorldState};

use super::*;
use crate::awake::VISITED;
use crate::invariants::check_all;
use crate::npc_test_world::{village, Runner, Village};
use crate::queries::residents::{age_in_years, can_work};
use crate::world_index::building_by_id;

/// A generated NPC village at the turn of a day, just gone to rest.
fn resting_village() -> Village {
    static WORLD: OnceLock<WorldState> = OnceLock::new();
    let mut v = village(None);
    v.world = WORLD
        .get_or_init(|| {
            let mut v = village(None);
            let mut runner = Runner::new(&v.terrain);
            while days::rest_of(&v.world, &v.city).is_none() {
                runner.step(&mut v.world, &v.terrain);
                assert!(v.world.tick < 10 * DAY, "the village never rests");
            }
            v.world
        })
        .clone();
    v
}

fn rest_mut<'w>(v: &'w mut Village) -> &'w mut Resting {
    match v.world.city_rests.get_mut(&v.city) {
        Some(CityRest::Resting(r)) => r,
        other => panic!("the village does not rest: {other:?}"),
    }
}

/// Sends the resting village to rest anew on a day `change` made another, as its day would be.
fn on_a_day(v: &mut Village, change: impl FnOnce(&mut MeasuredDay)) -> bool {
    let city = v.city.clone();
    let mut day = rest_mut(v).day.clone();
    day.adds = CityCount::default();
    day.least.clear();
    change(&mut day);
    v.world.city_rests.clear();
    v.world.rest_changes += 1;
    let one = BTreeSet::from([city.clone()]);
    let reaches = Reaches::of(&v.world, v.terrain.size);
    let parts = measure::parts_of(&v.world, &reaches, &one).remove(&city).expect("its parts");
    rest(&mut v.world, &v.terrain, &city, day, parts)
}

/// Steps the village, its invariants checked, until it wakes; returns how many days it rested.
fn until_it_wakes(v: &mut Village, mut each: impl FnMut(&WorldState)) -> f64 {
    let mut runner = Runner::new(&v.terrain);
    let from = v.world.tick;
    while days::rest_of(&v.world, &v.city).is_some() {
        runner.step(&mut v.world, &v.terrain);
        each(&v.world);
        let broken = check_all(&v.world, &v.terrain);
        assert!(broken.iter().all(|b| b.invariant != "city-rests-sound"), "{broken:?}");
        assert!(v.world.tick < from + 12 * DAY, "the village never wakes");
    }
    (v.world.tick - from) as f64 / TICKS_PER_GAME_DAY
}

/// What the days of the village add to its storage.
fn adds(v: &Village, good: Good, n: f64) -> impl FnOnce(&mut MeasuredDay) {
    let id = v.world.buildings[v.storage()].id.clone();
    move |day| {
        day.adds.buildings.entry(id.clone()).or_default().stock.insert(good, n);
        if n < 0.0 {
            day.least.insert(id, Stock::from([(good, n)]));
        }
    }
}

#[test]
fn a_city_wakes_before_a_stock_runs_out() {
    let mut v = resting_village();
    let storage = v.storage();
    v.world.buildings[storage].stock.as_mut().unwrap().insert(Good::Stone, 10.0);
    let change = adds(&v, Good::Stone, -3.0);
    assert!(on_a_day(&mut v, change));
    let mut left = Vec::new();
    let storage_id = v.world.buildings[storage].id.clone();
    until_it_wakes(&mut v, |w| {
        let stock = building_by_id(w, &storage_id).unwrap().stock.as_ref().unwrap();
        left.push(stock.get(&Good::Stone).copied().unwrap_or(0.0));
    });
    // 10, 7, 4, 1: the fourth day has no three to take.
    assert!(left.iter().all(|n| *n >= 1.0), "{left:?}");
    assert!(left.contains(&4.0) || left.contains(&7.0), "{left:?}");
}

#[test]
fn a_stock_that_cannot_give_one_day_more_keeps_the_city_awake() {
    let mut v = resting_village();
    let storage = v.storage();
    v.world.buildings[storage].stock.as_mut().unwrap().insert(Good::Stone, 2.0);
    let change = adds(&v, Good::Stone, -3.0);
    let rests = on_a_day(&mut v, change);
    let until = days::rest_of(&v.world, &v.city).map(|r| r.until - r.since);
    assert!(!rests || until == Some(DAY), "{until:?}");
}

/// No storage is ever full in this game (`docs/context/economy.md`); what fills is what an NPC
/// city's spare hands work for, up to its cap.
#[test]
fn a_city_wakes_before_its_stores_are_full_of_a_good() {
    let mut v = resting_village();
    let change = adds(&v, Good::Wood, 8.0);
    assert!(on_a_day(&mut v, change));
    let city = v.city.clone();
    let full = |w: &WorldState, terrain: &TerrainMap| {
        let rest = days::rest_of(w, &city).expect("a rest").clone();
        asks::asks(w, terrain, &city, &rest)
    };
    let before = full(&v.world, &v.terrain);
    let rest = days::rest_of(&v.world, &v.city).unwrap().clone();
    let days = (rest.until - rest.since) / DAY;
    assert!(days < REST_DAYS_MAX as u64, "its Wood fills up: {days}");
    let terrain = v.terrain.clone();
    let mut seen = Vec::new();
    until_it_wakes(&mut v, |w| {
        if days::rest_of(w, &city).is_some() && w.tick.is_multiple_of(DAY) {
            seen.push(full(w, &terrain));
        }
    });
    assert!(seen.iter().all(|s| *s == before), "{before:?} {seen:?}");
}

#[test]
fn a_city_wakes_before_a_child_grows_up() {
    let mut v = resting_village();
    let grown = v.world.tick as f64 + 2.5 * TICKS_PER_GAME_DAY;
    v.world.residents[0].born_at = grown - ticks_for_age(ADULT_AGE);
    let id = v.world.residents[0].id.clone();
    assert!(on_a_day(&mut v, |_| ()));
    let rested = until_it_wakes(&mut v, |w| {
        let r = w.residents.iter().find(|r| r.id == id).unwrap();
        assert!(!can_work(r.born_at, w.tick as f64), "they grew up in their sleep");
    });
    assert!((1.0..2.5).contains(&rested), "{rested}");
}

#[test]
fn a_city_wakes_before_a_child_is_born_and_before_someone_dies_of_age() {
    let mut v = resting_village();
    let now = v.world.tick as f64;
    let since = now + 1.5 * TICKS_PER_GAME_DAY - CARRYING_TICKS;
    let father = v.world.residents[1].id.clone();
    v.world.residents[0].carrying = Some(Carrying {
        since,
        partner_id: father,
        partner_name: "Father".into(),
        partner_base: crate::residents::base_stats(&v.world.residents[1]),
    });
    let people = v.world.residents.len();
    assert!(on_a_day(&mut v, |_| ()));
    let rested = until_it_wakes(&mut v, |w| assert_eq!(w.residents.len(), people));
    assert!((1.0..1.5).contains(&rested), "{rested}");

    let mut v = resting_village();
    let r = &mut v.world.residents[0];
    r.lifespan = age_in_years(r.born_at, now + 1.5 * TICKS_PER_GAME_DAY);
    assert!(on_a_day(&mut v, |_| ()));
    let rested = until_it_wakes(&mut v, |w| assert_eq!(w.residents.len(), people));
    assert!((1.0..1.5).contains(&rested), "{rested}");
}

#[test]
fn a_city_wakes_before_a_building_falls_to_ruin_and_before_its_node_runs_dry() {
    let mut v = resting_village();
    let storage = v.storage();
    let lasts = crate::repair::decay_days(v.world.buildings[storage].kind).expect("it decays");
    v.world.buildings[storage].decay = Some(1.0 - 2.5 / lasts);
    if on_a_day(&mut v, |_| ()) {
        until_it_wakes(&mut v, |w| assert!(w.buildings[storage].ruined_at.is_none()));
    }

    let mut v = resting_village();
    v.world.nodes[0].stock = Some(VeinStock { first: 30.0, left: 30.0, made: 0.0 });
    let node = v.world.nodes[0].id.clone();
    assert!(on_a_day(&mut v, |day| {
        day.adds.nodes.insert(node, -8.0);
    }));
    let rested = until_it_wakes(&mut v, |w| {
        let stock = w.nodes[0].stock.as_ref().unwrap();
        assert!(stock.left > 0.0 && stock.left + stock.made == stock.first);
    });
    assert!((1.0..=3.0).contains(&rested), "{rested}");
}

#[test]
fn each_day_adds_the_measured_one_and_waking_the_part_of_a_day() {
    let mut v = resting_village();
    let who = v.world.residents[0].id.clone();
    let storage = v.storage();
    let wood = |v: &Village| v.world.buildings[storage].stock.as_ref().unwrap()[&Good::Wood];
    let skill = |v: &Village| v.world.residents[0].skills.get(&SkillName::Mining).copied();
    v.world.residents[0].skills.insert(SkillName::Mining, 1.0);
    let began = wood(&v);
    let change = adds(&v, Good::Wood, 2.4);
    let mut learns = rest_mut(&mut v).day.adds.residents.values().next().expect("one").clone();
    (learns.hunger, learns.health) = (0.0, 0.0);
    learns.carried.clear();
    learns.half_made.clear();
    learns.trained = StatRecord { strength: 0.0, endurance: 0.0, agility: 0.0, intellect: 0.0 };
    learns.skills = [(SkillName::Mining, 0.5)].into_iter().collect();
    assert!(on_a_day(&mut v, |day| {
        change(day);
        day.adds.residents.insert(who, learns);
    }));
    rest_mut(&mut v).until = u64::MAX;
    let stood: Vec<(f64, f64)> = v.world.residents.iter().map(|r| (r.x, r.y)).collect();
    let orders: Vec<_> = v.world.residents.iter().map(|r| r.order.clone()).collect();
    let mut runner = Runner::new(&v.terrain);
    for (day, whole) in [2.0, 5.0, 7.0].into_iter().enumerate() {
        for _ in 0..DAY {
            runner.step(&mut v.world, &v.terrain);
        }
        assert_eq!(wood(&v), began + whole, "whole units, none lost over the days");
        assert_eq!(skill(&v), Some(1.5 + 0.5 * day as f64));
    }
    for _ in 0..DAY / 2 {
        runner.step(&mut v.world, &v.terrain);
    }
    assert_eq!(wood(&v), began + 7.0);
    let city = v.city.clone();
    wake(&mut v.world, &mut runner.scratch, &city, Why::Changed);
    assert_eq!(wood(&v), began + 8.0, "2.4 a day for 3.5 days");
    assert!((skill(&v).unwrap() - 2.75).abs() < 1e-9);
    assert_eq!(runner.scratch.rest.wakes, Wakes { changed: 1, ..Wakes::default() });
    assert!(v.world.residents.iter().map(|r| (r.x, r.y)).eq(stood), "everyone where they stood");
    assert!(v.world.residents.iter().map(|r| r.order.clone()).eq(orders));
    assert_eq!(v.world.city_rests.get(&city), None, "it is measured again before it rests");
}

#[test]
fn a_world_of_resting_cities_does_no_work_per_resident_in_a_tick() {
    let mut v = resting_village();
    rest_mut(&mut v).until = u64::MAX;
    let mut runner = Runner::new(&v.terrain);
    runner.step(&mut v.world, &v.terrain);
    VISITED.set(0);
    for _ in 0..100 {
        runner.step(&mut v.world, &v.terrain);
    }
    assert_eq!(VISITED.get(), 0, "nothing awake to go through");
    // Awake, every tick goes through all of them many times over.
    let city = v.city.clone();
    wake(&mut v.world, &mut runner.scratch, &city, Why::Changed);
    runner.step(&mut v.world, &v.terrain);
    assert!(VISITED.get() > v.world.residents.len() as u64);
}

#[test]
fn a_watched_city_is_awake_and_rests_again_on_its_day_when_nobody_watches() {
    let mut v = resting_village();
    let city = v.city.clone();
    let day = rest_mut(&mut v).day.clone();
    let mut runner = Runner::new(&v.terrain);
    for _ in 0..30 {
        runner.step(&mut v.world, &v.terrain);
    }
    runner.scratch.watched = BTreeSet::from([city.clone()]);
    for _ in 0..20 {
        runner.step(&mut v.world, &v.terrain);
        assert_eq!(v.world.city_rests.get(&city), Some(&CityRest::Measured(day.clone())));
    }
    runner.scratch.watched.clear();
    runner.step(&mut v.world, &v.terrain);
    let rest = days::rest_of(&v.world, &city).expect("it rests again");
    assert_eq!((rest.since, &rest.day.adds), (v.world.tick, &day.adds));
    assert_eq!(runner.scratch.rest.wakes, Wakes { watched: 1, ..Wakes::default() });
}

/// What a rest can never be, each found by the invariant.
#[test]
fn the_invariants_find_a_rest_that_is_not_sound() {
    let found = |change: &dyn Fn(&mut Village)| {
        let mut v = resting_village();
        change(&mut v);
        let broken = check_all(&v.world, &v.terrain);
        broken.iter().filter(|b| b.invariant == "city-rests-sound").count()
    };
    assert_eq!(found(&|_| ()), 0);
    assert_eq!(found(&|v| v.world.residents[0].hunger = 0.0), 1, "starving in their sleep");
    assert_eq!(found(&|v| v.world.residents[0].x += 1.0), 1, "walking in their sleep");
    assert_eq!(found(&|v| v.world.residents[0].lifespan = 1.0), 1, "past their years");
    assert_eq!(found(&|v| rest_mut(v).until = 0), 1, "past the tick the day holds until");
    assert_eq!(found(&|v| rest_mut(v).days = 3), 1, "days added that never were");
    let below = |v: &mut Village| {
        let s = v.storage();
        v.world.buildings[s].stock.as_mut().unwrap().insert(Good::Stone, -1.0);
    };
    assert_eq!(found(&below), 1, "a stock below nothing");
    assert_eq!(found(&|v| rest_mut(v).buildings.push("gone".into())), 1);
}

#[test]
fn a_resting_city_is_saved_and_rests_on() {
    let mut v = resting_village();
    let mut runner = Runner::new(&v.terrain);
    for _ in 0..DAY / 3 {
        runner.step(&mut v.world, &v.terrain);
    }
    let text = serde_json::to_string(&v.world).expect("a save");
    let mut loaded: WorldState = serde_json::from_str(&text).expect("the save reads");
    assert_eq!(loaded, v.world);
    let mut again = Runner::new(&v.terrain);
    for _ in 0..4 * DAY {
        runner.step(&mut v.world, &v.terrain);
        again.step(&mut loaded, &v.terrain);
    }
    assert_eq!(loaded, v.world);
}

/// What the days add comes from somewhere and is in whole units, as everything in the world.
#[test]
fn every_invariant_holds_while_a_village_rests_and_wakes() {
    let mut v = resting_village();
    let mut runner = Runner::new(&v.terrain);
    for _ in 0..6 * DAY {
        runner.step(&mut v.world, &v.terrain);
        if v.world.tick.is_multiple_of(60) || v.world.tick % DAY < 2 {
            assert_eq!(check_all(&v.world, &v.terrain), []);
        }
    }
    assert!(runner.scratch.rest.wakes.day_over > 0);
}
