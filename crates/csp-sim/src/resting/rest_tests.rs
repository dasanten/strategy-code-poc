//! Cities that rest (`CONTEXT.md`: Resting city, Waking, Back to rest): what wakes them in time,
//! what they cost and what they come back as.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use csp_shared::balance::{
    ticks_for_age, ADULT_AGE, CARRYING_TICKS, REST_DAYS_MAX, WALK_TICKS_PER_TILE,
};
use csp_shared::world::{
    BuildingKind, Carrying, ConstructionSite, GatheredLoad, Good, KeptBreeding, Pile, ResourceKind,
    SkillName, StatRecord, Stock, Tile, VeinStock, WallMaterial, WorldState,
};
use serde_json::Value as Json;

use indexmap::IndexMap;

use super::*;
use crate::awake::VISITED;
use crate::breeding::STABLE_BREED_TICKS;
use crate::invariants::check_all;
use crate::npc_chain::Shortage;
use crate::npc_plan::next_for;
use crate::npc_test_world::{village_that_rests, Runner, Village};
use crate::queries::names::held;
use crate::queries::reach::Reaches;
use crate::queries::residents::{age_in_years, can_work};
use crate::test_support::building;
use crate::world_index::building_by_id;

/// A generated NPC village at the turn of a day, just gone to rest.
pub(super) fn resting_village() -> Village {
    static WORLD: OnceLock<WorldState> = OnceLock::new();
    let mut v = village_that_rests();
    v.world = WORLD
        .get_or_init(|| {
            let mut v = village_that_rests();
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

fn rest_mut(v: &mut Village) -> &mut Resting {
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
    day.loads.clear();
    change(&mut day);
    v.world.city_rests.clear();
    v.world.rest_changes += 1;
    let one = BTreeSet::from([city.clone()]);
    let reaches = Reaches::of(&v.world, v.terrain.size);
    let parts = measure::parts_of(&v.world, &reaches, &one).remove(&city).expect("its parts");
    rest(&mut v.world, &v.terrain, &city, day, parts, (DAY, &mut RestScratch::default()))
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

/// Found by the game year (#1884): a village rested with a horse of it Down past the tick the
/// horse was due to die at, and it lay on.
#[test]
fn a_city_wakes_before_a_horse_of_it_down_dies() {
    let mut v = resting_village();
    let now = v.world.tick as f64;
    let home = &v.world.buildings[v.storage()];
    let mut h = crate::movement_test_world::horse("down", None, home.x, home.y);
    h.city_id = Some(v.city.clone());
    (h.hunger, h.health, h.down_until) = (0.0, 0.0, Some(now + 1.5 * TICKS_PER_GAME_DAY));
    v.world.horses.push(h);
    assert!(on_a_day(&mut v, |_| ()));
    assert!(days::rest_of(&v.world, &v.city).unwrap().horses.iter().any(|id| id == "down"));
    let terrain = v.terrain.clone();
    let rested = until_it_wakes(&mut v, |w| {
        let broken = check_all(w, &terrain);
        assert!(broken.iter().all(|b| b.invariant != "horses-down-lie-still"), "{broken:?}");
    });
    assert!((1.0..1.5).contains(&rested), "{rested}");
}

/// Found by the game year: a pair bred at a resting city's stable came no further, and its foal as
/// many days late as the city rested.
#[test]
fn a_pair_of_horses_goes_on_breeding_and_the_city_wakes_before_the_foal() {
    let mut v = resting_village();
    let stable = v.storage();
    let progress = STABLE_BREED_TICKS - 450.0;
    let pair = KeptBreeding { horse_ids: ["h1".into(), "h2".into()], progress };
    let bred = IndexMap::from([(measure::pair_of(&pair), 300.0)]);
    v.world.buildings[stable].breedings = Some(vec![pair]);
    let id = v.world.buildings[stable].id.clone();
    assert!(on_a_day(&mut v, |day| day.adds.buildings.entry(id).or_default().bred = bred));
    let rest = days::rest_of(&v.world, &v.city).unwrap();
    assert_eq!(rest.until - rest.since, DAY + DAY / 2 - 2, "450 ticks at 300 a day");
    v.world.tick += DAY / 2;
    wake(&mut v.world, &mut Scratch::default(), &v.city, Why::Changed);
    let kept = v.world.buildings[stable].breedings.as_ref().unwrap()[0].progress;
    assert_eq!(kept, progress + 150.0);
}

/// Found by the game year: woken within a day, a city had a pair bred part of a tick further.
#[test]
fn a_pair_of_horses_breeds_in_whole_ticks_whenever_the_city_wakes() {
    let mut v = resting_village();
    let stable = v.storage();
    let pair = KeptBreeding { horse_ids: ["h1".into(), "h2".into()], progress: 255.0 };
    let bred = IndexMap::from([(measure::pair_of(&pair), 301.0)]);
    v.world.buildings[stable].breedings = Some(vec![pair]);
    let id = v.world.buildings[stable].id.clone();
    assert!(on_a_day(&mut v, |day| day.adds.buildings.entry(id).or_default().bred = bred));
    v.world.tick += 101;
    wake(&mut v.world, &mut Scratch::default(), &v.city, Why::Changed);
    let kept = v.world.buildings[stable].breedings.as_ref().unwrap()[0].progress;
    assert_eq!(kept.fract(), 0.0, "{kept}");
    assert!((255.0 + 84.0..=255.0 + 85.0).contains(&kept), "{kept}");
}

/// Found by the game year: a village's Food rose by a whole load the day after the one it was
/// measured on, its plan let a farmer go for it, and at rest nobody built.
#[test]
fn a_city_does_not_rest_when_the_next_load_of_food_changes_its_plan() {
    let mut v = resting_village();
    let storage = v.storage();
    let farm = v.world.buildings.iter().find(|b| b.kind == BuildingKind::Farm).expect("a farm");
    let mut pile = Pile { id: "load".into(), x: farm.x, y: farm.y, goods: Stock::new() };
    pile.goods.insert(Good::Food, 18.0);
    v.world.piles.push(pile);
    let city = v.world.cities.iter().find(|c| c.id == v.city).expect("the village").clone();
    let farmers_at = |v: &mut Village, food: f64| {
        let stock = v.world.buildings[storage].stock.as_mut().unwrap();
        stock.insert(Good::Food, food);
        crate::npc_plan::farmers_wanted(&v.world, &city)
    };
    // The most Food it wants one farmer more with.
    let most =
        (40..400).map(f64::from).find(|n| farmers_at(&mut v, *n) > farmers_at(&mut v, n + 1.0));
    let most = most.expect("its Food lacks");
    farmers_at(&mut v, most - 9.0);
    let measured_at =
        |peak: f64| move |day: &mut MeasuredDay| (day.until, day.food_peak) = (0, peak);
    assert!(on_a_day(&mut v, measured_at(18.0)), "a load came in on that day too");
    let resting = v.world.clone();
    assert!(!on_a_day(&mut v, measured_at(0.0)), "none did on that day");
    // Nor because it was to hold for longer before a visit.
    v.world = resting;
    let before = v.world.tick + 5 * DAY;
    let held = move |day: &mut MeasuredDay| (day.until, day.food_peak) = (before, 0.0);
    assert!(!on_a_day(&mut v, held), "it plans otherwise by now");
}

/// Found by comparing the villages of a game year: at rest one went on quarrying, played in full its
/// hands left to lay a road.
#[test]
fn a_city_wakes_once_it_has_stone_to_spare_for_a_road() {
    let mut v = resting_village();
    let storage = v.storage();
    let city = v.world.cities.iter().find(|c| c.id == v.city).expect("the village").clone();
    let stone = |w: &mut WorldState, n: f64| {
        w.buildings[storage].stock.as_mut().unwrap().insert(Good::Stone, n);
        crate::npc_roads::spares_for_a_road(w, &city, Some(storage))
    };
    let enough = (0..400).map(f64::from).find(|n| stone(&mut v.world, *n)).expect("enough");
    stone(&mut v.world, enough - 1.0);
    // Nobody is born, grows up or dies in the days ahead.
    for r in &mut v.world.residents {
        (r.pair, r.carrying) = (None, None);
        (r.born_at, r.lifespan) = (v.world.tick as f64 - ticks_for_age(30.0), 90.0);
    }
    let mut rests_for = |a_day: f64| {
        rest_mut(&mut v).day.until = 0;
        let change = adds(&v, Good::Stone, a_day);
        assert!(on_a_day(&mut v, change));
        let rest = days::rest_of(&v.world, &v.city).expect("at rest");
        (rest.until - rest.since) / DAY
    };
    let without = rests_for(0.0);
    assert!(rests_for(0.4) < without, "{without} days as it is");
}

/// Found by the game year: a town at rest went on digging coal, played in full one of its hands left
/// for the smelter as soon as there was enough for a batch of the Steel it lacked.
#[test]
fn a_city_wakes_once_it_can_process_what_it_lacks() {
    let mut v = resting_village();
    let storage = v.storage();
    let (x, y) = (v.home.x, v.home.y + 4.0);
    v.world.buildings.push(building("smithy", BuildingKind::Smithy, Some(&v.city), x, y));
    let iron = |v: &mut Village, n: f64| {
        let stock = v.world.buildings[storage].stock.as_mut().unwrap();
        stock.extend([(Good::Iron, n), (Good::Wood, 90.0)]);
        stock.shift_remove(&Good::Spear);
    };
    // Its soldiers have no spears, so it lacks several, and the Iron for them.
    for r in &mut v.world.residents {
        (r.equipped, r.carried) = Default::default();
        (r.pair, r.carrying) = (None, None);
        (r.born_at, r.lifespan) = (v.world.tick as f64 - ticks_for_age(30.0), 90.0);
    }
    let mut rests_with = |a_day: f64| {
        iron(&mut v, 0.0);
        rest_mut(&mut v).day.until = 0;
        let change = adds(&v, Good::Iron, a_day);
        on_a_day(&mut v, change)
    };
    // A spear takes one Iron, which the first day brings.
    assert!(rests_with(0.0) && !rests_with(0.7));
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
    // Whole units, none lost over the days: the part of one still to come is less than a whole.
    let has = |v: &Village, all: f64| {
        let n = wood(v) - began;
        assert!(n.fract() == 0.0 && (n - all).abs() < 1.0, "{n} of {all}");
    };
    for day in 0..3 {
        for _ in 0..DAY {
            runner.step(&mut v.world, &v.terrain);
        }
        has(&v, 2.4 * (day + 1) as f64);
        assert_eq!(skill(&v), Some(1.5 + 0.5 * day as f64));
    }
    for _ in 0..DAY / 2 {
        runner.step(&mut v.world, &v.terrain);
    }
    has(&v, 2.4 * 3.0);
    let city = v.city.clone();
    wake(&mut v.world, &mut runner.scratch, &city, Why::Changed);
    has(&v, 2.4 * 3.5);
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

/// Their scripts rest too: nobody's order, memory or place changes while the days are added.
#[test]
fn nobody_in_a_resting_players_city_runs_a_script_or_gets_an_order() {
    let (world, terrain) = crate::test_support::world_with_city();
    let mut game =
        crate::game_test_world::Game::new(world, terrain).checking(&["city-rests-sound"]);
    game.fed = false;
    let city = game.world.cities[0].id.clone();
    while days::rest_of(&game.world, &city).is_none() {
        game.tick();
        assert!(game.world.tick < 10 * DAY, "the city never rests");
    }
    let lives = |w: &WorldState| -> Vec<_> {
        let of = |r: &csp_shared::world::Resident| {
            (r.x, r.y, r.order.clone(), r.script.clone(), r.script_log.clone())
        };
        // A drifter may come by, of no city.
        w.residents.iter().filter(|r| r.city_id.as_ref() == Some(&city)).map(of).collect()
    };
    let before = lives(&game.world);
    assert!(before.iter().any(|r| r.3.is_some()), "they run scripts");
    let mut rested = 0;
    loop {
        game.tick();
        if days::rest_of(&game.world, &city).is_none() {
            break;
        }
        rested += 1;
        for (a, b) in lives(&game.world).iter().zip(&before) {
            assert_eq!(a, b, "at tick {}", game.world.tick);
        }
        assert_eq!(lives(&game.world).len(), before.len());
    }
    // A drifter comes by after a day or so, and wakes it.
    assert!(rested + 1 >= DAY, "only {rested} ticks");
    game.run(5);
    assert!(lives(&game.world) != before, "awake, they go on");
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

/// Puts the watched village back to rest `days` after its measured day ended; the days it rests then,
/// if it does.
fn back_after(days: u64, change: impl FnOnce(&mut Village)) -> Option<f64> {
    let mut v = resting_village();
    let city = v.city.clone();
    // It rests from the step its plan passed in, within an hour of the turn (#1899).
    let since = rest_mut(&mut v).day.to;
    let one = BTreeSet::from([city.clone()]);
    let mut day = rest_mut(&mut v).day.clone();
    v.world.city_rests.clear();
    v.world.rest_changes += 1;
    no_pairs(&mut v);
    change(&mut v);
    // Nothing of the day adds up to anything: only its age ends it.
    (day.adds, day.until) = (CityCount::default(), 0);
    day.least.clear();
    let ahead = days * DAY;
    v.world.tick = since + ahead;
    for r in &mut v.world.residents {
        r.born_at += ahead as f64;
    }
    let reaches = Reaches::of(&v.world, v.terrain.size);
    let parts = measure::parts_of(&v.world, &reaches, &one).remove(&city).expect("its parts");
    let mut scratch = RestScratch::default();
    let rests = rest(&mut v.world, &v.terrain, &city, day, parts, (1, &mut scratch));
    rests.then(|| (rest_mut(&mut v).until - v.world.tick) as f64 / DAY as f64)
}

/// The village's people part: a pair whose wait ends while it rests ends its rest the day before
/// (`asks`), which the tests of something else leave out.
fn no_pairs(v: &mut Village) {
    v.world.residents.iter_mut().for_each(|r| r.pair = None);
}

/// Found by review: a city on a trade road would have rested on the day it measured on its first.
#[test]
fn a_measured_day_is_over_once_it_is_as_old_as_a_city_rests_on_one() {
    let first = back_after(0, |_| ()).expect("just measured");
    assert!(first > 1.0, "{first}");
    let most = REST_DAYS_MAX as u64;
    assert_eq!(back_after(most - 1, |_| ()), Some(1.0));
    assert_eq!(back_after(most, |_| ()), None);
    assert_eq!(back_after(10 * most, |_| ()), None);
}

/// Found by the game year: back at rest they would never go Down, nor be fed.
#[test]
fn a_city_someone_starves_in_after_a_visit_is_measured_again() {
    let mut v = resting_village();
    let city = v.city.clone();
    let mut runner = Runner::new(&v.terrain);
    runner.scratch.watched = BTreeSet::from([city.clone()]);
    runner.step(&mut v.world, &v.terrain);
    assert!(matches!(v.world.city_rests.get(&city), Some(CityRest::Measured(_))));
    v.world.residents[0].hunger = 0.0;
    v.world.residents[0].carried.clear();
    runner.scratch.watched.clear();
    runner.step(&mut v.world, &v.terrain);
    assert!(v.world.city_rests.get(&city).is_none());
}

/// A Player who looks in again and again gets what the city would have made left alone: a good of
/// which a day brings little comes as often over many short rests as over one long one.
#[test]
fn many_visits_neither_lose_nor_make_goods() {
    let mut v = resting_village();
    let change = adds(&v, Good::Steel, 1.0);
    assert!(on_a_day(&mut v, change));
    let storage = v.storage();
    let steel = |v: &Village| {
        let stock = v.world.buildings[storage].stock.as_ref().unwrap();
        stock.get(&Good::Steel).copied().unwrap_or(0.0)
    };
    for part in [DAY / 10, DAY * 6 / 10] {
        let (before, began) = (steel(&v), v.world.tick);
        while v.world.tick < began + 6 * DAY {
            let mut rest = rest_mut(&mut v).clone();
            rest.since = v.world.tick;
            v.world.tick += part;
            let gone = part as f64 / TICKS_PER_GAME_DAY;
            days::add(&mut v.world, &rest, (0.0, gone), &mut Default::default());
        }
        let made = steel(&v) - before;
        assert!((made - 6.0).abs() <= 1.0, "{made} in rests of {part} ticks");
    }
}

/// #1837: what a day's average counted as come home was in the storage at once, so a town woke with
/// Wood that still lay at its camp, and planned by it.
#[test]
fn a_load_a_crew_still_gathers_lies_at_its_workplace_as_a_city_wakes() {
    let mut v = resting_village();
    let storage = v.storage();
    let id = v.world.buildings[storage].id.clone();
    let (x, y) = (v.home.x, v.home.y + 9.0);
    v.world.buildings.push(building("quarry", BuildingKind::Quarry, None, x, y));
    let goods = Stock::from([(Good::Stone, 19.0)]);
    v.world.piles.push(Pile { id: "camp".into(), x, y, goods });
    v.world.buildings[storage].stock.as_mut().unwrap().insert(Good::Stone, 33.0);
    let load = GatheredLoad {
        workplace: "quarry".into(),
        good: Good::Stone,
        a_day: 10.0,
        full: 27.0,
        storage: id,
    };
    let change = adds(&v, Good::Stone, 10.0);
    assert!(on_a_day(&mut v, |day| {
        change(day);
        day.loads = vec![load];
    }));
    let rest = rest_mut(&mut v).clone();
    let lies = |v: &Village| {
        let stock = v.world.buildings[storage].stock.as_ref().unwrap();
        let pile = v.world.piles.iter().find(|p| p.id == "camp").expect("the pile");
        (held(stock, Good::Stone), held(&pile.goods, Good::Stone))
    };
    let quarry = v.world.buildings.iter().position(|b| b.id == "quarry").expect("the quarry");
    // A full load is home once somebody walked there with it, from near the storage or from three
    // tenths of a day away.
    let far = 0.3 * TICKS_PER_GAME_DAY / WALK_TICKS_PER_TILE;
    let near = [(60.0, 2.0), (60.0, 12.0), (60.0, 22.0), (87.0, 5.0), (87.0, 15.0)];
    let from_afar = [(33.0, 29.0), (60.0, 12.0), (60.0, 22.0), (87.0, 5.0), (87.0, 15.0)];
    let begun = v.world.clone();
    for (tiles, course) in [(5.0, near), (far, from_afar)] {
        v.world = begun.clone();
        let x = v.world.buildings[storage].x + tiles.round();
        let y = v.world.buildings[storage].y;
        let pile = v.world.piles.iter_mut().find(|p| p.id == "camp").expect("the pile");
        (pile.x, pile.y) = (x, y);
        (v.world.buildings[quarry].x, v.world.buildings[quarry].y) = (x, y);
        for (day, is) in course.into_iter().enumerate() {
            let from = day as f64;
            days::add(&mut v.world, &rest, (from, from + 1.0), &mut Default::default());
            assert_eq!(lies(&v), is, "after {} days, {tiles} tiles away", day + 1);
        }
    }
    // With the storage drawn down by others, no more lies there than there is.
    v.world.buildings[storage].stock.as_mut().unwrap().insert(Good::Stone, 0.0);
    days::add(&mut v.world, &rest, (5.0, 5.5), &mut Default::default());
    assert_eq!(lies(&v), (0.0, 20.0));
    // Where the last load left nothing, the next begins a new pile.
    v.world.piles.retain(|p| p.id != "camp");
    v.world.buildings[storage].stock.as_mut().unwrap().insert(Good::Stone, 33.0);
    days::add(&mut v.world, &rest, (6.0, 7.0), &mut Default::default());
    let (x, y) = (v.world.buildings[quarry].x, v.world.buildings[quarry].y);
    let new = v.world.piles.iter().find(|p| (p.x, p.y) == (x, y)).expect("a new pile");
    assert_eq!(new.goods, Stock::from([(Good::Stone, 10.0)]));
}

/// #1837: a village's miners had just carried off all that lay at their mine as its day ended. What
/// they dug while it rested was in the storage, the mine empty, and they dug half as much again.
#[test]
fn a_measured_day_knows_a_load_that_was_just_carried_off() {
    let mut v = resting_village();
    let camp = rest_mut(&mut v).day.loads[1].clone();
    assert_eq!(camp.good, Good::Wood);
    let place = v.world.buildings.iter().position(|b| b.id == camp.workplace).expect("the camp");
    let (x, y) = (v.world.buildings[place].x, v.world.buildings[place].y);
    let reaches = Reaches::of(&v.world, v.terrain.size);
    let one = BTreeSet::from([v.city.clone()]);
    let start = measure::count_cities(&v.world, &reaches, &one).shift_remove(&v.city).unwrap();
    let pile = v.world.piles.iter().position(|p| (p.x, p.y) == (x, y)).expect("its pile");
    let lay = held(&v.world.piles.remove(pile).goods, Good::Wood);
    let a_day = |v: &Village, start: &CityCount| {
        let now = measure::count_cities(&v.world, &reaches, &one).shift_remove(&v.city).unwrap();
        let home = |_| Some(camp.storage.clone());
        let loads = loads::loads_of(&v.world, (start, &now), &IndexMap::new(), home);
        loads.into_iter().find(|l| l.workplace == camp.workplace).map(|l| l.a_day)
    };
    // The day put on it what was missing to a load.
    assert_eq!(a_day(&v, &start), Some(camp.full - lay));
    // Of a vein its stock says it, also where nothing lay at the mine as the day began.
    let covers = |n: &&mut csp_shared::world::ResourceNode| (n.x, n.y) == (x, y);
    let vein = v.world.nodes.iter_mut().find(covers).expect("what the camp stands on");
    vein.stock = Some(VeinStock { first: 90.0, left: 84.0, made: 6.0 });
    let mut began = start;
    began.piles.shift_remove(&pile_id(&began, lay));
    began.nodes.insert(vein.id.clone(), 90.0);
    // Within rounding: the day is summed from what lay where, in whatever order the village left it.
    assert!((a_day(&v, &began).expect("a day of the camp") - 6.0).abs() < 1e-9);
}

/// One who stood in the resting village and runs its Work default, of the crew of `workplace` by it.
fn of_crew(v: &mut Village, workplace: &str) -> String {
    let stood = rest_mut(v).day.stood.clone();
    let r = v.world.residents.iter_mut().filter(|r| stood.contains_key(&r.id));
    let mut r = r.filter(|r| r.script.is_some() && r.equipped.is_empty());
    let r = r.next().expect("one who works");
    let memory = &mut r.script.as_mut().expect("the Work default").memory;
    memory.insert("workplaceId".into(), Json::from(workplace));
    r.order = None;
    r.id.clone()
}

/// #1837: a village whose miners were on their way home with the Coal it lacked rested on without it,
/// and dug on for days after it woke.
#[test]
fn a_load_in_somebodys_hands_comes_home_while_the_city_rests() {
    let mut v = resting_village();
    let storage = v.storage();
    let id = v.world.buildings[storage].id.clone();
    let load = GatheredLoad {
        workplace: "quarry".into(),
        good: Good::Stone,
        a_day: 2.0,
        full: 27.0,
        storage: id.clone(),
    };
    assert!(on_a_day(&mut v, |day| day.loads = vec![load]));
    // One of the quarry's crew, half a day's walk from the storage.
    let who = of_crew(&mut v, "quarry");
    let (x, y) = (v.world.buildings[storage].x, v.world.buildings[storage].y);
    let far = (0.5 * TICKS_PER_GAME_DAY / WALK_TICKS_PER_TILE).round();
    rest_mut(&mut v).day.stood[&who] = Tile { x: x + far, y };
    let carried = |v: &mut Village, who: &str| {
        let r = v.world.residents.iter_mut().find(|r| r.id == who).expect("who carries it");
        let n = held(&r.carried, Good::Stone);
        r.carried.insert(Good::Stone, 8.0);
        n
    };
    carried(&mut v, &who);
    let rest = rest_mut(&mut v).clone();
    // The plan's look ahead counts it.
    let by =
        |v: &Village, days: f64| held(&loads::home_by(&v.world, &rest, &id, days), Good::Stone);
    assert_eq!((by(&v, 0.0), by(&v, 1.0)), (0.0, 8.0));
    let began = held(v.world.buildings[storage].stock.as_ref().unwrap(), Good::Stone);
    let lies = |v: &Village| held(v.world.buildings[storage].stock.as_ref().unwrap(), Good::Stone);
    loads::come_home(&mut v.world, &rest, (0.0, 0.4));
    assert_eq!(lies(&v), began, "still on their way");
    loads::come_home(&mut v.world, &rest, (0.4, 1.0));
    assert_eq!((lies(&v), carried(&mut v, &who)), (began + 8.0, 0.0));
}

/// #1837: short of nearly everything, it was short of the same goods with the load home, but its next
/// spare hand no longer went for that good.
#[test]
fn a_city_wakes_once_its_next_spare_hand_would_go_for_another_good() {
    let mut v = resting_village();
    let city = v.world.cities.iter().find(|c| c.id == v.city).expect("the village").clone();
    let short = |wood: f64, stone: f64| {
        [(Good::Wood, wood), (Good::Stone, stone)].map(|(good, share)| Shortage { good, share })
    };
    let (x, y) = (v.home.x, v.home.y + 9.0);
    let next = |v: &Village, short: &[Shortage]| next_for(&v.world, &city, short, v.terrain.size);
    assert_eq!(next(&v, &short(0.5, 1.0)), Some(Good::Wood), "it has no quarry");
    let quarry = building("quarry", BuildingKind::Quarry, Some(&v.city), x, y);
    let mut node = v.world.nodes[0].clone();
    (node.id, node.kind, node.x, node.y) = ("rock".into(), ResourceKind::Stone, x, y);
    v.world.nodes.push(node);
    v.world.buildings.push(quarry);
    assert_eq!(next(&v, &short(0.5, 1.0)), Some(Good::Stone));
    assert_eq!(next(&v, &short(1.0, 0.2)), Some(Good::Wood));
}

/// The pile with so much Wood on it.
fn pile_id(c: &CityCount, wood: f64) -> String {
    c.piles.iter().find(|(_, goods)| held(goods, Good::Wood) == wood).expect("a pile").0.clone()
}

/// The day says itself what its crews gather, and how fast.
#[test]
fn a_measured_day_knows_the_loads_its_crews_gather() {
    let mut v = resting_village();
    // Its farm's and its lumber camp's.
    let piles = |v: &Village| {
        [Good::Food, Good::Wood].map(|good| {
            let of = |p: &&Pile| held(&p.goods, good) > 0.0;
            held(&v.world.piles.iter().find(of).expect("a pile").goods, good)
        })
    };
    let began = piles(&v);
    let loads = rest_mut(&mut v).day.loads.clone();
    let [food, wood] = &loads[..] else { panic!("{loads:?}") };
    assert_eq!((food.good, wood.good), (Good::Food, Good::Wood));
    for (load, lies) in loads.iter().zip(began) {
        assert!(load.a_day > 0.0 && load.a_day < load.full && lies < load.full, "{load:?}");
    }
    let rest = rest_mut(&mut v).clone();
    let wood_in_all = |v: &Village| crate::goods_made::tally_goods(&v.world)[&Good::Wood];
    let (had, a_day) = (wood_in_all(&v), rest.day.adds.buildings[&wood.storage].stock[&Good::Wood]);
    days::add(&mut v.world, &rest, (0.0, 1.0), &mut Default::default());
    let [food_now, wood_now] = piles(&v);
    assert!(food_now > began[0] && wood_now > began[1], "{food_now} Food, {wood_now} Wood");
    // It only lies elsewhere.
    assert!((wood_in_all(&v) - had - a_day).abs() < 1.0, "{a_day} a day");
}

#[test]
fn a_city_building_at_a_site_wakes_before_it_has_more_than_it_needs() {
    // Of stone, less than the same wall of wood would take.
    let v = resting_village();
    let mut wall =
        crate::test_support::building("wall", BuildingKind::Wall, Some(&v.city), 0.0, 0.0);
    (wall.x, wall.y) = (v.home.x, v.home.y + 4.0);
    wall.material = Some(WallMaterial::Stone);
    let needs = crate::queries::building::materials_of(&wall)[&Good::Stone];
    let work = crate::queries::building::work_of(&wall);
    for (brought, worked, a_day) in [(needs, 0.0, needs), (0.0, work / 2.0, 0.0)] {
        let mut v = resting_village();
        let mut site = wall.clone();
        let delivered = Stock::from([(Good::Stone, brought)]);
        site.site = Some(ConstructionSite { delivered, work: worked });
        v.world.buildings.push(site);
        let rested = on_a_day(&mut v, |day| {
            let at = day.adds.buildings.entry("wall".into()).or_default();
            at.delivered = Stock::from([(Good::Stone, a_day)]);
            at.work = work / 8.0;
        });
        assert_eq!(rested, brought == 0.0, "with all of it brought the next day goes another way");
        if rested {
            let rested = until_it_wakes(&mut v, |w| {
                let site = building_by_id(w, "wall").unwrap().site.as_ref().expect("a site");
                assert!(site.work < work, "{} of {work}", site.work);
            });
            assert!(rested <= 3.0, "{rested}");
        }
    }
}

/// Worn pieces go with the units a day takes out of a storage.
#[test]
fn a_storage_keeps_no_more_worn_gear_than_it_holds() {
    let mut v = resting_village();
    let storage = v.storage();
    let id = v.world.buildings[storage].id.clone();
    v.world.buildings[storage].stock.as_mut().unwrap().insert(Good::Tools, 6.0);
    let worn = [(Good::Tools, vec![0.5; 6])].into_iter().collect();
    v.world.wear.insert(id.clone(), worn);
    let change = adds(&v, Good::Tools, -2.0);
    assert!(on_a_day(&mut v, change));
    let mut runner = Runner::new(&v.terrain);
    for _ in 0..DAY {
        runner.step(&mut v.world, &v.terrain);
    }
    assert_eq!(v.world.wear[&id][&Good::Tools].len(), 4);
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
    let gone_down = |v: &mut Village, ago: f64| {
        let who = rest_mut(v).day.stood.shift_remove_index(0).expect("one").0;
        let until = v.world.tick as f64 + crate::survival::DOWN_TICKS - ago;
        let r = v.world.residents.iter_mut().find(|r| r.id == who).expect("there");
        (r.health, r.down_until) = (0.0, Some(until));
    };
    assert_eq!(found(&|v| gone_down(v, -1.0)), 1, "Down out there since its day");
    assert_eq!(found(&|v| gone_down(v, 400.0)), 0, "Down out there before it");
    assert_eq!(found(&|v| rest_mut(v).until = 0), 1, "past the tick the day holds until");
    assert_eq!(found(&|v| rest_mut(v).days = 3), 1, "days added that never were");
    let below = |v: &mut Village| {
        let s = v.storage();
        v.world.buildings[s].stock.as_mut().unwrap().insert(Good::Stone, -1.0);
    };
    assert_eq!(found(&below), 1, "a stock below nothing");
    assert_eq!(found(&|v| rest_mut(v).buildings.push("gone".into())), 1);
}

/// The land is always real: the city's people out in it are steered while it rests, so one left
/// with nothing to do comes home, and wakes it: from then on its days go on with them.
#[test]
fn one_of_a_resting_citys_people_out_in_the_land_is_not_forgotten() {
    let out = |v: &mut Village| {
        // On a wider map, with land that is nobody's reach, and home while its day holds for one more.
        v.terrain = crate::test_support::plains(600);
        let city = v.city.clone();
        let who = rest_mut(v).day.stood.keys().next_back().expect("one").clone();
        let day = &mut rest_mut(v).day;
        day.stood.shift_remove(&who);
        // The next load of Food would change its plan by the time they are home.
        day.loads.clear();
        day.adds.residents.shift_remove(&who);
        day.adds.wear.shift_remove(&who);
        rest_mut(v).until = u64::MAX;
        v.world.rest_changes += 1;
        let i = v.world.residents.iter().position(|r| r.id == who).unwrap();
        let r = &mut v.world.residents[i];
        (r.x, r.y, r.hunger) = (180.0, 180.0, 90.0);
        (r.order, r.script) = (None, None);
        r.carried = Stock::from([(Good::Food, 3.0)]);
        assert!(days::rest_of(&v.world, &city).is_some());
        i
    };
    let mut v = resting_village();
    let i = out(&mut v);
    let mut runner = Runner::new(&v.terrain);
    let planned = v.world.city_plans[&v.city].planned_at;
    for _ in 0..DAY / 4 {
        runner.step(&mut v.world, &v.terrain);
    }
    assert!(v.world.residents[i].x < 180.0, "on the way home");
    assert!(days::rest_of(&v.world, &v.city).is_some(), "the city rests on");
    assert_eq!(v.world.city_plans[&v.city].planned_at, planned, "and plans nothing");
    let reaches = Reaches::of(&v.world, 600);
    let in_reach = |world: &WorldState| {
        let r = &world.residents[i];
        reaches.city_at(r.x as i32, r.y as i32).is_some()
    };
    while runner.scratch.rest.wakes == Wakes::default() {
        assert!(!in_reach(&v.world), "the land round it is not the city yet");
        runner.step(&mut v.world, &v.terrain);
        assert!(v.world.tick < 30 * DAY, "they never come home");
    }
    assert!(in_reach(&v.world));
    assert_eq!(runner.scratch.rest.wakes, Wakes { traveller: 1, ..Wakes::default() });
    let who = &v.world.residents[i].id;
    let rest = days::rest_of(&v.world, &v.city).expect("they brought nothing");
    assert!(rest.day.stood.contains_key(who));
    assert!(v.world.residents[i].down_until.is_none());

    // Gone Down out there, somebody may go for them: their city has a day for it.
    let mut v = resting_village();
    let i = out(&mut v);
    v.world.residents[i].health = 0.0;
    let since_long = v.world.tick as f64 + 100.0;
    v.world.residents[i].down_until = Some(since_long);
    let mut runner = Runner::new(&v.terrain);
    runner.step(&mut v.world, &v.terrain);
    assert!(days::rest_of(&v.world, &v.city).is_some(), "nobody went for them in its day");
    v.world.residents[i].down_until = Some(v.world.tick as f64 + crate::survival::DOWN_TICKS);
    runner.step(&mut v.world, &v.terrain);
    assert!(days::rest_of(&v.world, &v.city).is_none());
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

/// A Player's city just gone to rest, its Player's realm and its id.
fn resting_players_city() -> (crate::game_test_world::Game, String, String) {
    let (world, terrain) = crate::test_support::world_with_city();
    let mut game =
        crate::game_test_world::Game::new(world, terrain).checking(&["city-rests-sound"]);
    game.fed = false;
    let city = game.world.cities[0].id.clone();
    let realm = game.world.cities[0].realm_id.clone().expect("a Player's");
    while days::rest_of(&game.world, &city).is_none() {
        game.tick();
        assert!(game.world.tick < 10 * DAY, "the city never rests");
    }
    (game, realm, city)
}

/// What the realm's Player has in sight now, by id, as it is sent to them.
fn in_sight(game: &crate::game_test_world::Game, realm: &str) -> BTreeMap<String, Json> {
    let index = crate::world_index::WorldIndex::new(&game.world, game.terrain.size);
    crate::sight::entities_in_sight(&game.world, &index, Some(realm), None)
        .iter()
        .map(|e| serde_json::to_value(e).expect("it is sent"))
        .map(|e| (format!("{}{}", e["is"], e["id"]), e))
        .collect()
}

/// Its residents see from where they stood when it went to rest (`CONTEXT.md`: Sight of a resting
/// city), and it wakes before anyone can see into it: whoever comes for its goods is in sight
/// before they reach it.
#[test]
fn a_thief_walking_up_to_a_resting_city_is_seen_before_they_reach_it() {
    let (mut game, realm, _) = resting_players_city();
    let hall = building_by_id(&game.world, &game.world.cities[0].town_hall_id).expect("its hall");
    let (hall_x, hall_y) = (hall.x as i32, hall.y as i32);
    let size = game.terrain.size;
    let reaches = Reaches::of(&game.world, size);
    let open = |x: i32, y: i32| {
        let ground = csp_shared::terrain::terrain_at(&game.terrain, x, y);
        ground == csp_shared::terrain::Terrain::Plains as u8
            && crate::world_index::building_indices_covering(&game.world, x, y, size).is_empty()
    };
    // Open land out of its reach and its Player's sight, the nearest on a line from the hall.
    let eyes = in_sight(&game, &realm);
    let seen_from: Vec<(f64, f64)> = eyes
        .values()
        .filter(|e| e["is"] == "resident")
        .map(|e| (e["x"].as_f64().expect("x"), e["y"].as_f64().expect("y")))
        .collect();
    let far = |x: i32, y: i32| {
        seen_from.iter().all(|&(a, b)| {
            csp_shared::terrain::wrap_distance(size, (x, y), (a as i32, b as i32))
                > csp_shared::balance::SIGHT_RANGE + 5.0
        })
    };
    let at = (20..200)
        .flat_map(|d| [(d, 0), (-d, 0), (0, d), (0, -d)])
        .map(|(dx, dy)| {
            let wrap = csp_shared::terrain::wrap;
            (wrap(hall_x + dx, size), wrap(hall_y + dy, size))
        })
        .find(|&(x, y)| open(x, y) && far(x, y) && reaches.cities_near(x, y).is_empty())
        .expect("open land near the city");
    let tick = game.world.tick as f64;
    let mut thief = crate::residents::new_resident(
        &mut || 0.5,
        &crate::residents::NewResident {
            id: "thief",
            owner: None,
            city_id: None,
            x: f64::from(at.0),
            y: f64::from(at.1),
            tick,
        },
        None,
    );
    thief.order = Some(csp_shared::world::ResidentOrder::WalkTo(csp_shared::world::WalkOrder {
        target: csp_shared::world::Tile { x: f64::from(hall_x), y: f64::from(hall_y) },
        path: None,
        progress: 0.0,
        army: None,
    }));
    game.world.residents.push(thief);
    let sees = |game: &crate::game_test_world::Game| {
        in_sight(game, &realm).values().any(|e| e["is"] == "resident" && e["id"] == "thief")
    };
    let inside = |game: &crate::game_test_world::Game| {
        let r = game.world.residents.iter().find(|r| r.id == "thief").expect("the thief");
        reaches.city_at(r.x as i32, r.y as i32).is_some()
    };
    let mut seen_before = 0;
    while !inside(&game) {
        assert!(game.world.tick < tick as u64 + DAY, "the thief never comes near");
        game.tick();
        seen_before += usize::from(sees(&game));
    }
    assert!(seen_before > 5, "in sight for {seen_before} ticks before they reached it");
    assert!(sees(&game), "and still as they are there");
    assert_eq!(game.scratch.rest.wakes, Wakes { traveller: 1, ..Wakes::default() });
}

/// What a Player is sent of their resting city changes only as its day is added (`CONTEXT.md`:
/// Resting city), and then in nothing that moves.
#[test]
fn a_resting_city_sends_nothing_but_its_day() {
    let (mut game, realm, city) = resting_players_city();
    // What is the city's: a stranger may pass by.
    let of_city = |game: &crate::game_test_world::Game| {
        let mut seen = in_sight(game, &realm);
        seen.retain(|_, e| e["cityId"] == city.as_str() || (e["is"] == "city" && e["id"] == city));
        seen
    };
    let mut before = of_city(&game);
    assert!(before.values().any(|e| e["is"] == "resident"));
    assert!(before.values().any(|e| e["is"] == "building" && !e["stock"].is_null()));
    let mut days_added = 0;
    while days_added < 2 {
        assert!(game.world.tick < 20 * DAY, "{days_added} days were added");
        let added = days::rest_of(&game.world, &city).map(|r| r.days);
        game.tick();
        // Somebody came by: on with it once it rests again.
        let Some(rest) = days::rest_of(&game.world, &city) else { continue };
        let Some(added) = added else {
            before = of_city(&game);
            continue;
        };
        let now = of_city(&game);
        if rest.days == added {
            assert_eq!(now, before, "with no day added");
            continue;
        }
        days_added += 1;
        assert!(now.keys().eq(before.keys()));
        for (id, e) in &now {
            for (field, value) in e.as_object().expect("an entity") {
                // Who lives there and where they are stays; a day wears, feeds and teaches.
                let adds = ["stock", "carried", "decay", "skills", "stats", "health", "prices"]
                    .contains(&field.as_str());
                assert!(adds || before[id].get(field) == Some(value), "{id}: {field} {value}");
            }
        }
        before = now;
    }
}

/// The village's city in the world, to change.
fn the_village(v: &mut Village) -> &mut csp_shared::world::City {
    let city = v.city.clone();
    v.world.cities.iter_mut().find(|c| c.id == city).expect("the village")
}

/// #1870: a village went to rest as a trader while its next first planning pass of a day would arm
/// it against the Organization it feared. Played in full it armed, kept a greater reserve, stopped
/// saving for its founding party and built a smelter for its Iron ore; at rest it did none of that.
#[test]
fn a_city_does_not_rest_when_its_next_planning_pass_picks_another_stance() {
    let mut v = resting_village();
    no_pairs(&mut v);
    let resting = v.world.clone();
    let rests = |v: &mut Village| on_a_day(v, |day| day.until = 0);
    let days = |v: &Village| {
        let rest = days::rest_of(&v.world, &v.city).expect("at rest");
        (rest.until - rest.since) as f64 / TICKS_PER_GAME_DAY
    };
    assert!(rests(&mut v), "as it is");
    let as_is = days(&v);
    // Feared enough to arm, it would.
    v.world = resting;
    let c = the_village(&mut v);
    c.temperament = Some(csp_shared::world::Temperament::Militarist);
    c.threats = Some(IndexMap::from([("trade-org".to_string(), 30.0)]));
    let feared = v.world.clone();
    assert!(!rests(&mut v), "it arms at its next pass");
    // Armed already, it rests until its threat has faded below what it arms for: 30 fades to half
    // every 3 days, below the 35 Fortify takes, tilted by its temperament, after some 2.3.
    v.world = feared;
    the_village(&mut v).stance = Some(csp_shared::world::Stance::Fortify);
    assert!(rests(&mut v), "armed already");
    assert!(days(&v) <= 1.1 && days(&v) < as_is, "rests {} days, {as_is} as it is", days(&v));
}

/// #1870: a city that rested wakes with its threats faded as its planning passes would have let them
/// fade meanwhile.
#[test]
fn a_city_wakes_with_its_threats_faded_by_the_days_it_rested() {
    let mut v = resting_village();
    the_village(&mut v).threats = Some(IndexMap::from([("trade-org".to_string(), 40.0)]));
    let since = days::rest_of(&v.world, &v.city).expect("at rest").since;
    // Three days on, the half life of a threat.
    v.world.tick = since + 3 * DAY;
    let city = v.city.clone();
    wake(&mut v.world, &mut crate::tick::Scratch::default(), &city, Why::Changed);
    let threat = the_village(&mut v).threats.as_ref().expect("threats")["trade-org"];
    assert!((threat - 20.0).abs() < 0.5, "{threat}");
}

/// #1870: a town's lone woodcutter was on the way home with a load as its day ended. The day knew no
/// crew at the camp, counted its Wood as come home every day, and the town woke with more Wood in
/// its storage than played in full, where it still lay at the camp.
#[test]
fn a_measured_day_knows_a_load_its_crew_is_carrying_home() {
    let mut v = resting_village();
    let camp = rest_mut(&mut v).day.loads[1].clone();
    assert_eq!(camp.good, Good::Wood);
    let place = v.world.buildings.iter().position(|b| b.id == camp.workplace).expect("the camp");
    let (x, y) = (v.world.buildings[place].x, v.world.buildings[place].y);
    let reaches = Reaches::of(&v.world, v.terrain.size);
    let one = BTreeSet::from([v.city.clone()]);
    let start = measure::count_cities(&v.world, &reaches, &one).shift_remove(&v.city).unwrap();
    let pile = v.world.piles.iter().position(|p| (p.x, p.y) == (x, y)).expect("its pile");
    let lay = held(&v.world.piles.remove(pile).goods, Good::Wood);
    // Its crew is off the camp, by its Work default still of it, and one of them has the load.
    let crew = |r: &csp_shared::world::Resident| matches!(&r.order, Some(csp_shared::world::ResidentOrder::WorkAt(o)) if o.building_id == camp.workplace);
    let mut has = true;
    for r in v.world.residents.iter_mut().filter(|r| crew(r)) {
        r.order = None;
        let script = r.script.as_mut().expect("the Work default");
        script.memory.insert("workplaceId".into(), Json::from(camp.workplace.clone()));
        if std::mem::take(&mut has) {
            r.carried.insert(Good::Wood, lay);
        }
    }
    assert!(!has, "the camp had a crew");
    let now = measure::count_cities(&v.world, &reaches, &one).shift_remove(&v.city).unwrap();
    let home = |_| Some(camp.storage.clone());
    let loads = loads::loads_of(&v.world, (&start, &now), &IndexMap::new(), home);
    let load = loads.into_iter().find(|l| l.workplace == camp.workplace).expect("the camp's load");
    // As much as with the load still at the camp.
    assert_eq!((load.a_day, load.full), (camp.full - lay, camp.full));
}

/// #1870: a town rested on a day its smithy's Bows were a load, and its soldiers' Bows went home with
/// it, still equipped. Only the crew's load goes home, and none of what they have equipped.
#[test]
fn a_load_comes_home_from_its_crew_and_never_what_anyone_has_equipped() {
    let mut v = resting_village();
    let storage = v.storage();
    let id = v.world.buildings[storage].id.clone();
    let load = GatheredLoad {
        workplace: "smithy".into(),
        good: Good::Bow,
        a_day: 1.0,
        full: 9.0,
        storage: id,
    };
    assert!(on_a_day(&mut v, |day| day.loads = vec![load]));
    let smith = of_crew(&mut v, "smithy");
    let stood = rest_mut(&mut v).day.stood.clone();
    let soldier = stood.keys().find(|r| **r != smith).expect("a soldier").clone();
    let mut arm = |who: &str, bows: f64| {
        let r = v.world.residents.iter_mut().find(|r| r.id == who).expect("who");
        r.carried.insert(Good::Bow, bows);
        r.equipped.weapon = Some(Good::Bow);
    };
    // The smith carries three, one their own; the soldier carries their own.
    arm(&smith, 3.0);
    arm(&soldier, 1.0);
    let rest = rest_mut(&mut v).clone();
    loads::come_home(&mut v.world, &rest, (0.0, 1.0));
    let bows = |v: &Village, who: &str| {
        held(&v.world.residents.iter().find(|r| r.id == who).expect("who").carried, Good::Bow)
    };
    let home = held(v.world.buildings[storage].stock.as_ref().unwrap(), Good::Bow);
    assert_eq!((bows(&v, &smith), bows(&v, &soldier)), (1.0, 1.0), "{home} home");
    let broken = check_all(&v.world, &v.terrain);
    assert!(broken.iter().all(|b| b.invariant != "equipment-sound"), "{broken:?}");
}

/// A way found for one of a city's people after it went to rest leaves them be (`resting-city-
/// untouched`, #1935): in a bench-land year 16 resting residents of two cities got the ways they had
/// asked for awake, five ticks after their cities went to rest. Awake again, they ask anew.
#[test]
fn a_way_found_after_the_city_went_to_rest_leaves_its_resident_be() {
    use csp_shared::world::{ResidentOrder, WalkOrder};
    let mut v = resting_village();
    let city = v.city.clone();
    let day = rest_mut(&mut v).day.clone();
    let mut runner = Runner::new(&v.terrain);
    wake(&mut v.world, &mut runner.scratch, &city, Why::Changed);
    let i = v.world.residents.iter().position(|r| r.city_id.as_deref() == Some(&city)).unwrap();
    // A walk to the village's workplace, in its reach.
    let target = Tile { x: 75.0, y: 34.0 };
    let walk = WalkOrder { target, path: None, progress: 0.0, army: None };
    v.world.residents[i].order = Some(ResidentOrder::WalkTo(walk));
    // Asked for, not found yet.
    runner.walking.request_steps(&mut v.world, &mut runner.scratch, 0.0);
    let asked = v.world.residents[i].order.clone();
    assert!(matches!(&asked, Some(ResidentOrder::WalkTo(o)) if o.path.is_none()), "{asked:?}");
    // Its city goes back to rest, and the way is found.
    v.world.rest_changes += 1;
    let one = BTreeSet::from([city.clone()]);
    let reaches = Reaches::of(&v.world, v.terrain.size);
    let parts = measure::parts_of(&v.world, &reaches, &one).remove(&city).expect("its parts");
    let scratch = (DAY, &mut RestScratch::default());
    assert!(rest(&mut v.world, &v.terrain, &city, day, parts, scratch), "it rests again");
    assert!(crate::awake::rests(&v.world, &v.world.residents[i].id));
    runner.walking.request_steps(&mut v.world, &mut runner.scratch, 1000.0);
    assert_eq!(v.world.residents[i].order, asked);
}
