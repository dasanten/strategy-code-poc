//! A city's measured day (`docs/context/resting-cities.md`): it is what really changed, and only a
//! city left alone begins one.

use std::collections::BTreeMap;

use csp_shared::terrain::TerrainMap;
use csp_shared::world::{
    Alarm, AlarmKind, Building, BuildingKind, Caravan, CaravanStop, CityJobKind, Good, HaulOrder,
    HaulPhase, HaulStop, Heading, MeasuredDay, ResidentOrder, Stock, Tile, WalkOrder, WallMaterial,
};

use super::*;
use crate::game_test_world::Game;
use crate::goods_made::tally_goods;
use crate::horses::{new_horse, NewHorse};
use crate::invariants::{check_invariants_with, invariant_named, Ledgers};
use crate::npc_test_world::{village, Runner, Village};
use crate::queries::reach::Reaches;
use crate::test_support::{building, resident, world_with_city};

/// The day the city rests on, which it must, or keeps until its plan passes on it (#1899).
fn measured<'w>(world: &'w WorldState, city: &str) -> &'w MeasuredDay {
    match world.city_rests.get(city) {
        Some(CityRest::Resting(r)) => &r.day,
        Some(CityRest::Measured(day)) => day,
        other => panic!("a resting city: {other:?}"),
    }
}

/// The day that ended with the latest tick.
fn just_measured(scratch: &Scratch) -> &MeasuredNow {
    scratch.rest.measured.first().expect("a day that just ended")
}

fn measuring(world: &WorldState, city: &str) -> bool {
    matches!(world.city_rests.get(city), Some(CityRest::Measuring(_)))
}

/// What the latest tick's measured days break of the invariants over them.
fn broken(world: &WorldState, terrain: &TerrainMap, scratch: &Scratch) -> Vec<String> {
    let ledgers = Ledgers { measured: &scratch.rest.measured, ..Ledgers::default() };
    let both = ["city-rests-sound", "measured-days-true"].map(|n| invariant_named(n).unwrap());
    check_invariants_with(world, terrain, &both, &ledgers).into_iter().map(|v| v.message).collect()
}

/// All goods of a day's result together.
fn goods_of(change: &CityCount) -> Stock {
    let mut out = Stock::new();
    let built = change.buildings.values().flat_map(|b| [&b.stock, &b.delivered]);
    let carried = change.residents.values().map(|r| &r.carried);
    let lying = change.piles.values().chain(change.carriages.values());
    for (good, n) in built.chain(carried).chain(lying).flatten() {
        *out.entry(*good).or_default() += n;
    }
    out
}

/// The day's result is the difference between the world as the day began and as it ended, where
/// the city is all there is in it.
fn same_as_the_world(before: &WorldState, after: &WorldState, scratch: &Scratch) {
    let change = &just_measured(scratch).change;
    let day = measured(after, &just_measured(scratch).city);
    let (was, is) = (tally_goods(before), tally_goods(after));
    let goods = goods_of(change);
    for good in was.keys().chain(is.keys()) {
        let of = |s: &Stock| s.get(good).copied().unwrap_or(0.0);
        assert!((of(&is) - of(&was) - of(&goods)).abs() < 1e-6, "{good:?}");
    }
    for (a, b) in before.residents.iter().zip(&after.residents) {
        let r = change.residents.get(&b.id);
        let hunger = r.map_or(0.0, |r| r.hunger);
        assert!((b.hunger - a.hunger - hunger).abs() < 1e-6, "{}'s hunger", b.id);
        for (skill, n) in &b.skills {
            let learned = r.and_then(|r| r.skills.get(skill)).copied().unwrap_or(0.0);
            let had = a.skills.get(skill).copied().unwrap_or(0.0);
            assert!((n - had - learned).abs() < 1e-9, "{}'s {skill:?}", b.id);
        }
        assert_eq!(day.stood[&b.id], Tile { x: b.x, y: b.y });
    }
    for (a, b) in before.buildings.iter().zip(&after.buildings) {
        let of = |b: &Building, g: Good| {
            b.stock.as_ref().and_then(|s| s.get(&g)).copied().unwrap_or(0.0)
        };
        let least = day.least.get(&b.id);
        let food = least.and_then(|l| l.get(&Good::Food)).copied().unwrap_or(0.0);
        assert!(food <= of(b, Good::Food) - of(a, Good::Food), "{} sank at least so far", b.id);
        assert!(of(a, Good::Food) + food >= 0.0);
    }
}

// The long way to a generated village's and a Player's city's measured day.

#[test]
fn a_generated_village_measures_a_day_and_the_result_is_what_changed() {
    let mut v = village(None);
    let mut runner = Runner::new(&v.terrain);
    let mut turns: BTreeMap<u64, WorldState> = BTreeMap::new();
    let city = v.city.clone();
    // Its day, as it rests on it or keeps it until its plan passes on it (#1899).
    let kept = |w: &WorldState| match w.city_rests.get(&city) {
        Some(CityRest::Resting(r)) => Some(r.day.clone()),
        Some(CityRest::Measured(day)) => Some(day.clone()),
        Some(CityRest::Measuring(_)) | None => None,
    };
    while kept(&v.world).is_none() {
        runner.step(&mut v.world, &v.terrain);
        assert_eq!(broken(&v.world, &v.terrain, &runner.scratch), Vec::<String>::new());
        if v.world.tick.is_multiple_of(DAY) {
            turns.insert(v.world.tick, v.world.clone());
        }
        assert!(v.world.tick < 10 * DAY, "a village left alone measures a day");
    }
    let day = kept(&v.world).expect("its day");
    assert_eq!((day.from + DAY, day.to), (day.to, v.world.tick));
    assert_eq!(day.stood.len(), v.world.residents.len());
    same_as_the_world(&turns[&day.from], &v.world, &runner.scratch);
    let change = &just_measured(&runner.scratch).change;
    assert!(goods_of(change).values().any(|n| *n != 0.0), "the village did something");
    // It rests on it once its plan passed, within the hour.
    while days::rest_of(&v.world, &v.city).is_none() {
        runner.step(&mut v.world, &v.terrain);
        assert!(v.world.tick <= day.to + TICKS_PER_GAME_HOUR as u64, "it rests");
    }
    assert_eq!(measured(&v.world, &v.city).adds, day.adds);
    let planned = v.world.city_plans[&v.city].planned_at;
    assert_eq!(planned + 1.0, days::rest_of(&v.world, &v.city).unwrap().since as f64);
    let counts = CityRestCounts::of(&v.world);
    assert_eq!(counts, CityRestCounts { awake: 0, measuring: 0, resting: 1 });
}

#[test]
fn a_players_starting_city_measures_a_day_and_the_result_is_what_changed() {
    let (world, terrain) = world_with_city();
    let city = world.cities[0].id.clone();
    let mut game = Game::new(world, terrain).checking(&["city-rests-sound"]);
    game.fed = false;
    game.run(DAY as usize);
    assert!(measuring(&game.world, &city));
    let before = game.world.clone();
    game.run(DAY as usize);
    assert_eq!(broken(&game.world, &game.terrain, &game.scratch), Vec::<String>::new());
    assert!(days::rest_of(&game.world, &city).is_some());
    same_as_the_world(&before, &game.world, &game.scratch);
    let change = &just_measured(&game.scratch).change;
    assert!(goods_of(change).values().any(|n| *n != 0.0), "the farm was worked");
}

/// A day measured across a save ends the same.
#[test]
fn a_saved_day_is_measured_on() {
    let mut v = village(None);
    let mut runner = Runner::new(&v.terrain);
    for _ in 0..2 * DAY + DAY / 2 {
        runner.step(&mut v.world, &v.terrain);
    }
    assert!(measuring(&v.world, &v.city));
    let save = serde_json::to_string(&v.world).unwrap();
    let mut loaded: WorldState = serde_json::from_str(&save).unwrap();
    let mut again = Runner::new(&v.terrain);
    for _ in 0..DAY {
        runner.step(&mut v.world, &v.terrain);
        again.step(&mut loaded, &v.terrain);
    }
    assert_eq!(v.world.city_rests, loaded.city_rests);
}

// Who keeps a city awake, the turn of a day alone (`step_resting`).

/// The village at the turn of a day, everyone at their home with nothing to do.
fn at_a_turn() -> (Village, Scratch) {
    let mut v = village(None);
    v.world.tick = DAY;
    (v, Scratch::default())
}

fn turn(v: &mut Village, scratch: &mut Scratch) {
    step_resting(&mut v.world, &v.terrain, scratch);
}

/// Whether the village begins its measured day with the world as `change` leaves it.
fn begins(change: impl Fn(&mut Village, &mut Scratch)) -> bool {
    let (mut v, mut scratch) = at_a_turn();
    change(&mut v, &mut scratch);
    turn(&mut v, &mut scratch);
    measuring(&v.world, &v.city)
}

/// Whether the village goes on with its measured day, a tick after it began, as `change` leaves
/// the world.
fn goes_on(change: impl Fn(&mut Village, &mut Scratch)) -> bool {
    let (mut v, mut scratch) = at_a_turn();
    turn(&mut v, &mut scratch);
    assert!(measuring(&v.world, &v.city));
    v.world.tick += 1;
    change(&mut v, &mut scratch);
    turn(&mut v, &mut scratch);
    measuring(&v.world, &v.city)
}

/// Both for the same change.
fn both(change: impl Fn(&mut Village, &mut Scratch)) -> (bool, bool) {
    (begins(&change), goes_on(&change))
}

#[test]
fn a_village_left_alone_measures_from_the_turn_of_a_day_only() {
    assert_eq!(both(|_, _| ()), (true, true));
    assert!(!begins(|v, _| v.world.tick += 1), "in the middle of a day");
}

/// A sample that looks at one city lets only that one rest (#1900): another is played in full, and a
/// day it was measuring ends.
#[test]
fn only_the_city_a_sample_looks_at_measures_a_day() {
    fn only(city: String) -> impl Fn(&mut Village, &mut Scratch) {
        move |_, scratch| scratch.rest.only = Some(city.clone())
    }
    assert!(begins(only(village(None).city)));
    assert!(!begins(only("another".into())));
    // A day under way when the switch is set ends at the next turn, and the village rests on none.
    let (mut v, mut scratch) = at_a_turn();
    turn(&mut v, &mut scratch);
    assert!(measuring(&v.world, &v.city));
    only("another".into())(&mut v, &mut scratch);
    v.world.tick += DAY;
    turn(&mut v, &mut scratch);
    assert_eq!(v.world.city_rests.get(&v.city), None);
}

/// A caravan at the village: its driver, of no city here, with a carriage.
fn caravan(v: &mut Village, at: (f64, f64)) {
    let mut driver = resident("driver");
    (driver.x, driver.y) = at;
    v.world.residents.push(driver);
    v.world.caravans.push(Caravan {
        id: "caravan".into(),
        post_id: "post".into(),
        carriage_id: "carriage".into(),
        driver_id: Some("driver".into()),
        escort_ids: Vec::new(),
        heading: Heading::Post,
        stop: CaravanStop::Storage,
        to_load: None,
        holding: None,
        job: None,
        transfer: None,
    });
}

#[test]
fn a_caravan_in_reach_keeps_a_city_awake_and_one_passing_far_off_does_not() {
    assert_eq!(both(|v, _| caravan(v, (v.home.x, v.home.y))), (false, false));
    assert_eq!(both(|v, _| caravan(v, (v.home.x + 90.0, v.home.y + 90.0))), (true, true));
}

#[test]
fn the_crew_of_a_caravan_is_none_of_its_own_citys_routine() {
    let crew = |v: &mut Village, _: &mut Scratch| {
        caravan(v, (v.home.x + 90.0, v.home.y + 90.0));
        v.world.caravans[0].escort_ids.push(v.world.residents[0].id.clone());
    };
    assert_eq!(both(crew), (true, true), "its escort waits at home to set out");
}

#[test]
fn a_city_under_attack_is_awake() {
    let attack = |v: &mut Village, _: &mut Scratch| {
        let tick = v.world.tick as f64;
        v.city_mut().alarmed_attackers = Some([("thief".to_string(), tick)].into_iter().collect());
    };
    assert_eq!(both(attack), (false, false));
    let fight = |v: &mut Village, _: &mut Scratch| {
        let o = serde_json::json!({
            "kind": "attack", "targetId": "x", "path": null, "progress": 0, "strike": 0,
            "started": true
        });
        v.world.residents[0].order = Some(serde_json::from_value(o).unwrap());
    };
    assert_eq!(both(fight), (false, false));
}

#[test]
fn a_city_with_an_alarm_running_is_awake() {
    let alarm = |v: &mut Village, _: &mut Scratch| {
        let raised = Alarm {
            kind: AlarmKind::Outsider,
            city_id: v.city.clone(),
            realm_id: None,
            about: "thief".into(),
            x: 0.0,
            y: 0.0,
            tick: 0.0,
        };
        let script = serde_json::json!({
            "scriptId": 0, "task": "alarm", "memory": {}, "alarm": raised
        });
        v.world.residents[0].script = Some(serde_json::from_value(script).unwrap());
    };
    assert_eq!(both(alarm), (false, false));
}

/// Watching keeps a city from beginning; a day already begun is played in full either way.
#[test]
fn a_watched_city_does_not_begin_its_day() {
    let watch = |v: &mut Village, s: &mut Scratch| {
        s.watched.insert(v.city.clone());
    };
    assert_eq!(both(watch), (false, true));
}

#[test]
fn whoever_is_sent_beyond_reach_keeps_the_city_from_no_measured_day() {
    let walk = |to: (f64, f64)| {
        move |v: &mut Village, _: &mut Scratch| {
            v.world.residents[0].order = Some(ResidentOrder::WalkTo(WalkOrder {
                target: Tile { x: to.0, y: to.1 },
                path: None,
                progress: 0.0,
                army: None,
            }));
        }
    };
    // On a wider map, where the village has a far land round it.
    let far = |v: &mut Village, s: &mut Scratch| {
        v.terrain = crate::test_support::plains(600);
        walk((334.0, 334.0))(v, s);
    };
    assert_eq!(both(far), (true, true));
    assert_eq!(both(walk((44.0, 44.0))), (true, true), "a short walk off");
    let haul = |v: &mut Village, _: &mut Scratch| {
        let (here, there) = ((v.home.x, v.home.y), (v.home.x + 99.0, v.home.y + 99.0));
        v.world.residents[0].order = Some(ResidentOrder::Haul(HaulOrder {
            carriage_id: "k".into(),
            from: Tile { x: here.0, y: here.1 },
            to: Tile { x: there.0, y: there.1 },
            to_army: Some("army".into()),
            goods: Vec::new(),
            return_goods: Vec::new(),
            keep_food: 0.0,
            stop: HaulStop::From,
            phase: HaulPhase::Loading,
            path: None,
            progress: 0.0,
            moving: None,
        }));
    };
    assert_eq!(both(haul), (true, true));
    let gone = |v: &mut Village, _: &mut Scratch| {
        v.terrain = crate::test_support::plains(600);
        (v.world.residents[0].x, v.world.residents[0].y) = (334.0, 334.0);
    };
    assert!(goes_on(gone));
}

/// Stands the first resident on the land between the village and its workplaces, on a wider map,
/// and gives them an order.
fn on_the_land(v: &mut Village, order: Option<ResidentOrder>) {
    v.terrain = crate::test_support::plains(600);
    let reaches = Reaches::of(&v.world, 600);
    let r = &mut v.world.residents[0];
    r.x = v.home.x;
    while reaches.city_at(r.x as i32, r.y as i32).is_some() {
        r.x += 1.0;
    }
    r.x += 10.0;
    assert_eq!(reaches.city_of(r.city_id.as_deref(), r.x, r.y), r.city_id.as_deref());
    r.order = order;
}

fn walk(x: f64, y: f64) -> Option<ResidentOrder> {
    let target = Tile { x, y };
    Some(ResidentOrder::WalkTo(WalkOrder { target, path: None, progress: 0.0, army: None }))
}

/// Gives the village a plan with these jobs.
fn plan(v: &mut Village, jobs: serde_json::Value) {
    let plan = serde_json::json!({ "plannedAt": v.world.tick, "jobs": jobs });
    v.world.city_plans.insert(v.city.clone(), serde_json::from_value(plan).expect("a plan"));
}

/// Daniel, 2026-12-10 (#1826, #1832): from the moment they are sent they are a traveller, and the city
/// is measured on the days that go on without them.
#[test]
fn whoever_was_sent_out_is_not_measured_with_the_city() {
    let counted = |v: &Village| match &v.world.city_rests[&v.city] {
        CityRest::Measuring(m) => m.start.residents.contains_key(&v.world.residents[0].id),
        CityRest::Measured(_) | CityRest::Resting(_) => panic!("not measuring"),
    };
    let home = || {
        let v = village(None);
        walk(v.home.x, v.home.y)
    };
    let day = |order: Option<ResidentOrder>, job: Option<CityJobKind>| {
        let (mut v, mut scratch) = at_a_turn();
        on_the_land(&mut v, order);
        let who = v.world.residents[0].id.clone();
        if let Some(kind) = job {
            plan(&mut v, serde_json::json!({ who: { "kind": kind } }));
        }
        turn(&mut v, &mut scratch);
        counted(&v)
    };
    assert!(day(None, None), "one who crosses it to their work is at home");
    assert!(day(home(), None), "or comes back to the city");
    assert!(!day(walk(334.0, 334.0), None), "one sent far off is not");
    assert!(!day(home(), Some(CityJobKind::Scout)), "nor a scout, out or on the way back");
}

/// What they ride or drive goes with them and is none of the city's.
#[test]
fn the_horse_and_carriage_of_one_sent_out_travel_with_them() {
    for (order, home) in [(None, true), (walk(334.0, 334.0), false)] {
        let (mut v, mut scratch) = at_a_turn();
        on_the_land(&mut v, order);
        let (city, x, y) = (v.city.clone(), v.world.residents[0].x, v.world.residents[0].y);
        let horse = NewHorse {
            id: "h".into(),
            realm_id: None,
            city_id: Some(city.clone()),
            x,
            y,
            tick: 0.0,
        };
        v.world.horses.push(new_horse(&mut || 0.5, horse));
        let carriage = serde_json::json!({
            "id": "k", "realmId": null, "cityId": city, "x": x, "y": y, "horseId": "h", "load": {}
        });
        v.world.carriages.push(serde_json::from_value(carriage).expect("a carriage"));
        v.world.residents[0].aboard = Some("k".into());
        turn(&mut v, &mut scratch);
        let CityRest::Measuring(m) = &v.world.city_rests[&v.city] else { panic!("not measuring") };
        let counted = (m.start.horses.contains_key("h"), m.start.carriages.contains_key("k"));
        assert_eq!(counted, (home, home));
    }
}

/// Daniel, 2026-12-10 (#1826).
#[test]
fn one_down_out_of_reach_keeps_the_city_awake_only_while_somebody_is_on_the_way_to_them() {
    let down = |far: bool, revives: bool| {
        begins(|v, _| {
            on_the_land(v, None);
            let r = &mut v.world.residents[0];
            if far {
                (r.x, r.y) = (334.0, 334.0);
            }
            (r.health, r.down_until) = (0.0, Some(v.world.tick as f64 + 100.0));
            let (id, by) = (v.world.residents[0].id.clone(), v.world.residents[1].id.clone());
            if revives {
                plan(v, serde_json::json!({ by: { "kind": "revive", "targetId": id } }));
            }
        })
    };
    for far in [false, true] {
        assert!(down(far, false), "nobody comes: {far}");
        assert!(!down(far, true), "somebody is on the way: {far}");
    }
}

/// The city, played in full, may send somebody: it has a day for it.
#[test]
fn one_who_goes_down_out_of_reach_begins_the_day_again() {
    let down = |v: &mut Village, _: &mut Scratch| {
        on_the_land(v, None);
        v.world.residents[0].health = 0.0;
        v.world.residents[0].down_until =
            Some(v.world.tick as f64 + 1.0 + crate::survival::DOWN_TICKS);
    };
    assert!(!goes_on(down));
}

#[test]
fn one_born_one_dead_or_one_down_begins_the_day_again() {
    let born = |v: &mut Village, _: &mut Scratch| {
        let mut child = v.world.residents[0].clone();
        child.id = "child".into();
        v.world.residents.push(child);
    };
    assert_eq!(both(born), (true, false));
    let dead = |v: &mut Village, _: &mut Scratch| {
        v.world.residents.remove(0);
    };
    assert_eq!(both(dead), (true, false));
    let down = |v: &mut Village, _: &mut Scratch| v.world.residents[0].down_until = Some(1e9);
    assert!(!begins(down));
}

/// The day after the first turn, `change` made in it: whether it counts, or the village begins
/// another.
fn counts(change: impl Fn(&mut Village)) -> bool {
    let (mut v, mut scratch) = at_a_turn();
    turn(&mut v, &mut scratch);
    change(&mut v);
    v.world.tick += DAY;
    turn(&mut v, &mut scratch);
    assert_eq!(broken(&v.world, &v.terrain, &scratch), Vec::<String>::new());
    assert_eq!(scratch.rest.measured.len(), usize::from(!measuring(&v.world, &v.city)));
    !measuring(&v.world, &v.city)
}

#[test]
fn a_day_in_which_a_building_is_finished_does_not_count() {
    assert!(counts(|_| ()));
    assert!(!counts(|v| {
        let (x, y) = (v.home.x, v.home.y + 3.0);
        v.world.buildings.push(building("new", BuildingKind::House, Some(&v.city), x, y));
    }));
}

/// Found by a town rested for a month: it built its wall up in stone, two stretches a day, rested on
/// such a day, and its wall and the Stone for it stood still for two.
#[test]
fn a_day_in_which_a_wooden_wall_was_built_up_in_stone_does_not_count() {
    let walled = |material: WallMaterial| {
        let (mut v, mut scratch) = at_a_turn();
        let (x, y) = (v.home.x, v.home.y + 3.0);
        v.world.buildings.push(building("wall", BuildingKind::Wall, Some(&v.city), x, y));
        turn(&mut v, &mut scratch);
        v.world.buildings.last_mut().unwrap().material = Some(material);
        v.world.tick += DAY;
        turn(&mut v, &mut scratch);
        !measuring(&v.world, &v.city)
    };
    assert!(walled(WallMaterial::Wood) && !walled(WallMaterial::Stone));
}

/// Found by the game year: a daughter city with a town hall and no storage yet rested, and as what is
/// eaten is taken from the storage, its founders ate nothing and got no hungrier.
#[test]
fn a_day_a_city_with_nothing_in_store_lived_from_its_peoples_hands_does_not_count() {
    let empty = |v: &mut Village| {
        for b in &mut v.world.buildings {
            b.stock = b.stock.as_ref().map(|_| Stock::new());
        }
    };
    assert!(!counts(empty));
}

/// Found by T135.12's season runs: a day in which a scholar carried the Book just written to the
/// storage was rested on, and each day at rest put another copy of it there.
#[test]
fn a_day_in_which_a_book_is_carried_to_the_storage_does_not_count() {
    let carried = |v: &mut Village| {
        let s = v.storage();
        let book = Good::Book(csp_shared::world::BookOf {
            topic: csp_shared::world::Topic::Mining,
            level: 1,
        });
        v.world.buildings[s].stock.get_or_insert_with(Stock::new).insert(book, 1.0);
    };
    assert!(!counts(carried));
}

#[test]
fn a_day_in_which_a_child_grows_up_does_not_count() {
    let grown = |v: &mut Village| {
        let turns = v.world.tick as f64 + DAY as f64 / 2.0;
        v.world.residents[0].born_at =
            turns - csp_shared::balance::ticks_for_age(csp_shared::balance::ADULT_AGE);
    };
    assert!(!counts(grown));
}

#[test]
fn a_day_keeps_how_low_each_storage_sank() {
    let (mut v, mut scratch) = at_a_turn();
    let s = v.storage();
    let id = v.world.buildings[s].id.clone();
    let hold = |v: &mut Village, wood: f64| {
        v.world.buildings[s].stock = Some(Stock::from([(Good::Wood, wood)]));
    };
    hold(&mut v, 50.0);
    turn(&mut v, &mut scratch);
    for wood in [20.0, 90.0] {
        v.world.tick += 1;
        hold(&mut v, wood);
        turn(&mut v, &mut scratch);
    }
    v.world.tick += DAY - 2;
    hold(&mut v, 60.0);
    turn(&mut v, &mut scratch);
    let day = measured(&v.world, &v.city);
    assert_eq!(day.adds.buildings[&id].stock, Stock::from([(Good::Wood, 10.0)]));
    assert_eq!(day.least[&id], Stock::from([(Good::Wood, -30.0)]));
}

#[test]
fn the_invariants_find_a_day_that_is_not_true() {
    let (mut v, mut scratch) = at_a_turn();
    turn(&mut v, &mut scratch);
    v.world.tick += DAY;
    turn(&mut v, &mut scratch);
    assert_eq!(broken(&v.world, &v.terrain, &scratch), Vec::<String>::new());
    let s = v.storage();
    v.world.buildings[s].stock.as_mut().unwrap().insert(Good::Iron, 7.0);
    v.world.residents[0].hunger -= 1.0;
    assert_eq!(broken(&v.world, &v.terrain, &scratch).len(), 2);
    // A city that is no more, and a day that should be over.
    scratch.rest.measured.clear();
    let day = measured(&v.world, &v.city).clone();
    v.world.city_rests.clear();
    v.world.rest_changes += 1;
    v.world.city_rests.insert("nowhere".into(), CityRest::Measured(day));
    assert_eq!(
        broken(&v.world, &v.terrain, &scratch),
        ["nowhere is no city, but has a day measured"]
    );
    turn(&mut v, &mut scratch);
    assert!(measuring(&v.world, &v.city), "the city that is no more is forgotten");
    v.world.tick += DAY;
    assert_eq!(broken(&v.world, &v.terrain, &scratch).len(), 1);
}
