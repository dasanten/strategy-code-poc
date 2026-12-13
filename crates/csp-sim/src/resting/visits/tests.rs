//! Travellers and resting cities (`CONTEXT.md`: Traveller, Waking, Back to rest): who wakes one,
//! when it goes back to rest on the same day, and that visitors fare in it as in one played in
//! full.

use csp_shared::terrain::{tile_index, Terrain, TerrainMap};
use csp_shared::world::{CityRest, Good, MeasuredDay, WorldState};
use serde_json::json;

use super::*;
use crate::game_test_world::Game;
use crate::npc_test_world::{plains, FOREST};
use crate::resting::rest_tests::resting_village;
use crate::resting::{days::rest_of, DAY};
use crate::test_support::resident;
use crate::test_world::realm;

/// The village gone to rest, on a wide map, with strangers of Mara's realm on the plain east of
/// it, out of its sight.
struct Visit {
    game: Game,
    city: String,
    /// Its storage.
    storage: String,
    at: (f64, f64),
}

const FAR: f64 = 200.0;

fn visit(strangers: &[&str], all_awake: bool) -> Visit {
    let v = resting_village();
    let mut terrain: TerrainMap = plains(600);
    terrain.tiles[tile_index(600, FOREST.0, FOREST.1)] = Terrain::Forest as u8;
    let storage = v.world.buildings[v.storage()].clone();
    let mut world = v.world;
    realm(&mut world, "mara", 7, strangers.first().unwrap_or(&"nobody"));
    for id in strangers {
        let mut r = resident(id);
        (r.x, r.y, r.owner) = (storage.x + FAR, storage.y, Some("mara".into()));
        r.carried = Stock::from([(Good::Food, 8.0)]);
        world.residents.push(r);
    }
    world.next_id += 1;
    let mut game = Game::new(world, terrain).checking(&[
        "city-rests-sound",
        "measured-days-true",
        "goods-in-whole-units",
        "dead-leave-loot",
    ]);
    game.fed = false;
    game.scratch.rest.all_awake = all_awake;
    if all_awake {
        game.world.city_rests.clear();
        game.world.rest_changes += 1;
    }
    Visit { game, city: v.city, storage: storage.id, at: (storage.x, storage.y) }
}

impl Visit {
    fn rests(&self) -> bool {
        rest_of(&self.game.world, &self.city).is_some()
    }

    fn day(&self) -> Option<&MeasuredDay> {
        match self.game.world.city_rests.get(&self.city)? {
            CityRest::Measuring(_) => None,
            CityRest::Measured(day) => Some(day),
            CityRest::Resting(r) => Some(&r.day),
        }
    }

    fn walk(&mut self, who: &str, x: f64, y: f64) {
        let o = json!({ "kind": "walkTo", "residentId": who, "x": x, "y": y });
        assert_eq!(self.game.order(7, o), "ack");
    }
}

/// Walks `who` along their way for at most `ticks` ticks until `done`; how many it took.
fn until(v: &mut Visit, ticks: usize, done: impl Fn(&Visit) -> bool) -> usize {
    for n in 0..ticks {
        if done(v) {
            return n;
        }
        v.game.tick();
    }
    panic!("not within {ticks} ticks");
}

fn held_in(world: &WorldState, building: &str, good: Good) -> f64 {
    let b = building_by_id(world, building).expect("a building");
    b.stock.as_ref().and_then(|s| s.get(&good)).copied().unwrap_or(0.0)
}

#[test]
fn someone_passing_through_wakes_a_city_before_they_see_it_and_it_rests_again_on_its_day() {
    let mut v = visit(&["a"], false);
    let day = v.day().expect("a day").clone();
    let (x, y) = v.at;
    v.walk("a", x + 17.0, y);
    let reaches = Reaches::of(&v.game.world, 600);
    let gap = |v: &Visit| {
        let r = v.game.r("a");
        reaches.cities_near(r.x as i32, r.y as i32).len()
    };
    until(&mut v, 2 * DAY as usize, |v| !v.rests());
    assert_eq!(gap(&v), 1);
    assert!(reaches.city_at(v.game.r("a").x as i32, y as i32).is_none(), "not in its reach yet");
    assert_eq!(v.game.scratch.rest.wakes.traveller, 1);
    until(&mut v, DAY as usize, |v| v.game.r("a").order.is_none());
    assert!(reaches.city_at(v.game.r("a").x as i32, y as i32).is_some(), "at its wall");
    v.walk("a", x + FAR, y);
    until(&mut v, DAY as usize, |v| v.rests());
    assert_eq!(gap(&v), 0, "and are out of sight of it");
    let again = v.day().expect("a day");
    assert_eq!((again.from, again.to, &again.adds), (day.from, day.to, &day.adds));
}

#[test]
fn whoever_stays_in_a_city_keeps_it_awake_until_they_leave() {
    let mut v = visit(&["a"], false);
    let (x, y) = v.at;
    v.walk("a", x, y);
    until(&mut v, 2 * DAY as usize, |v| v.game.r("a").order.is_none());
    for _ in 0..DAY / 2 {
        v.game.tick();
        assert!(!v.rests());
    }
}

/// What a stranger who walks into the village, does as `errand` says at its storage and leaves
/// finds and leaves behind, with it resting and with it played in full.
fn errand(start: Stock, order: serde_json::Value) -> [(Stock, f64, f64, usize, bool); 2] {
    [false, true].map(|all_awake| {
        let mut v = visit(&["a"], all_awake);
        let (x, y) = v.at;
        v.game.r_mut("a").carried.extend(start.clone());
        let i = v.game.world.buildings.iter().position(|b| b.id == v.storage).unwrap();
        v.game.world.buildings[i].stock.as_mut().unwrap().insert(Good::Iron, 9.0);
        v.walk("a", x, y);
        let there = |v: &Visit| (v.game.r("a").x, v.game.r("a").y) == (x, y);
        until(&mut v, 2 * DAY as usize, there);
        let mut order = order.clone();
        order["spot"] = json!({ "kind": "storage", "storageId": v.storage });
        assert_eq!(v.game.order(7, order), "ack");
        v.game.run(2);
        let iron = held_in(&v.game.world, &v.storage, Good::Iron);
        let steel = held_in(&v.game.world, &v.storage, Good::Steel);
        let mut carried = v.game.r("a").carried.clone();
        carried.shift_remove(&Good::Food);
        let keeps_its_day = v.day().is_some();
        (carried, iron, steel, v.game.world.crimes.len(), keeps_its_day)
    })
}

#[test]
fn a_thief_finds_in_a_resting_city_what_it_holds_and_its_day_is_over() {
    let take = json!({ "kind": "pickUp", "residentId": "a", "goods": { "iron": 4 } });
    let [rested, in_full] = errand(Stock::new(), take);
    assert_eq!(rested, in_full);
    assert_eq!(rested.0, Stock::from([(Good::Iron, 4.0)]));
    assert_eq!((rested.1, rested.3, rested.4), (5.0, 1, false));
}

#[test]
fn a_delivery_to_a_resting_city_arrives_and_its_day_is_over() {
    let put = json!({ "kind": "drop", "residentId": "a", "goods": { "steel": 3 } });
    let [rested, in_full] = errand(Stock::from([(Good::Steel, 3.0)]), put);
    assert_eq!(rested, in_full);
    assert_eq!((rested.2, rested.4), (3.0, false));
}

#[test]
fn an_army_attacking_a_resting_citys_people_fares_as_at_one_played_in_full() {
    let fares = [false, true].map(|all_awake| {
        let who = ["a", "b", "c"];
        let mut v = visit(&who, all_awake);
        let (x, y) = v.at;
        let people = |w: &WorldState| w.residents.iter().filter(|r| r.owner.is_none()).count();
        let before = people(&v.game.world);
        for r in v.game.world.residents.iter_mut().filter(|r| r.owner.is_none()) {
            r.carried.insert(Good::Spear, 1.0);
        }
        for id in who {
            let r = v.game.r_mut(id);
            r.carried.insert(Good::Sword, 1.0);
            r.carried.insert(Good::Armour, 1.0);
            // Its forest, where some of them gather.
            v.walk(id, x + 40.0, y);
        }
        let someone_close = |w: &WorldState| {
            let a = w.residents.iter().find(|r| r.id == "a").expect("a");
            let near = |r: &&Resident| r.owner.is_none() && r.city_id.is_some();
            let d = |r: &Resident| (r.x - a.x).abs().max((r.y - a.y).abs());
            let all = w.residents.iter().filter(near);
            all.filter(|r| d(r) < 8.0).map(|r| r.id.clone()).next()
        };
        until(&mut v, 2 * DAY as usize, |v| someone_close(&v.game.world).is_some());
        let victim = someone_close(&v.game.world).expect("somebody");
        for id in who {
            let o = json!({ "kind": "attack", "residentId": id, "targetId": victim });
            assert_eq!(v.game.order(7, o), "ack");
        }
        let hit = v.game.until_hit(&victim, 60).is_some();
        let attacked = {
            let c = v.game.world.cities.iter().find(|c| c.id == v.city).unwrap();
            crate::alarms::under_attack(&v.game.world, c)
        };
        let mut defends = false;
        for _ in 0..60 {
            v.game.tick();
            defends |=
                v.game.world.residents.iter().any(|r| {
                    r.owner.is_none() && matches!(r.order, Some(ResidentOrder::Attack(_)))
                });
        }
        assert!(v.day().is_none(), "its day is over");
        (hit, attacked, defends, before - people(&v.game.world))
    });
    assert_eq!(fares[0], fares[1]);
    assert_eq!((fares[0].0, fares[0].3), (true, 1), "one of them dies");
}

#[test]
fn a_wall_of_a_resting_city_is_battered_as_of_one_played_in_full() {
    let fares = [false, true].map(|all_awake| {
        let mut v = visit(&["a"], all_awake);
        let (x, y) = v.at;
        let wall = v.game.world.buildings.iter().find(|b| (b.x, b.y) == (x + 14.0, y));
        let wall = wall.expect("its east wall").id.clone();
        v.game.r_mut("a").carried.insert(Good::Sword, 1.0);
        v.walk("a", x + 20.0, y);
        until(&mut v, 2 * DAY as usize, |v| v.game.r("a").x < x + 22.0);
        assert!(v.day().is_some() != all_awake);
        let o = json!({ "kind": "attack", "residentId": "a", "targetId": wall });
        assert_eq!(v.game.order(7, o), "ack");
        v.game.run(60);
        assert!(!v.rests() && v.day().is_none(), "its day is over");
        building_by_id(&v.game.world, &wall).and_then(|b| b.damage)
    });
    assert_eq!(fares[0], fares[1]);
    assert!(fares[0].is_some_and(|d| d > 0.0), "{fares:?}");
}

/// The Trade Org HQ and two trading posts far from it and each other, with its traders going round.
#[test]
fn a_trader_goes_between_two_resting_cities_as_between_two_played_in_full() {
    let play = |all_awake: bool| {
        let f = crate::traders::tests::fixture_at(&[(400, 128), (400, 400)]);
        let mut game = Game::new(f.world, f.terrain).checking(&[
            "city-rests-sound",
            "traders-sound",
            "goods-in-whole-units",
        ]);
        game.scratch.rest.all_awake = all_awake;
        let (mut calls, mut rested, mut load) = (0, BTreeSet::new(), Vec::new());
        for _ in 0..4 * DAY {
            game.tick();
            let w = &game.world;
            // At rest, or keeping its day: a post whose day ends between two passes of its plan keeps
            // it until the next (#1899), and a trader who comes by then calls as on a resting one.
            let kept = w.city_rests.iter().filter(|(_, r)| !matches!(r, CityRest::Measuring(_)));
            rested.extend(kept.map(|(id, _)| id.clone()));
            let now: Vec<Stock> = w
                .traders
                .iter()
                .filter_map(|t| w.carriages.iter().find(|k| k.id == t.carriage_id))
                .map(|k| k.load.clone())
                .collect();
            calls += usize::from(now != load);
            load = now;
        }
        (calls, rested.len())
    };
    let ((rested, resting), (in_full, awake)) = std::thread::scope(|s| {
        let in_full = s.spawn(|| play(true));
        (play(false), in_full.join().expect("the run in full"))
    });
    assert!(resting >= 2 && awake == 0, "{resting} cities rested or kept their day");
    // How much they load hangs on what lies there at that hour, and with it how many ticks it takes.
    let off = (rested as f64 - in_full as f64).abs();
    assert!(in_full > 20 && off <= 0.05 * in_full as f64, "{rested} and {in_full}");
}

#[test]
fn a_blow_at_one_who_rests_out_of_reach_wakes_their_city_first() {
    let mut v = visit(&["a"], false);
    let someone = {
        let r = rest_of(&v.game.world, &v.city).expect("at rest");
        r.day.stood.keys().next().unwrap().clone()
    };
    let blow = StrikeAction { attacker_id: "a".into(), target_id: someone, fine: 0 };
    let mut scratch = std::mem::take(&mut v.game.scratch);
    let size = v.game.terrain.size;
    struck(&mut v.game.world, &mut scratch, &[blow], size);
    assert!(!v.rests() && v.day().is_none());
}

/// An admin puts somebody down beside a resting city: nobody walked up to it.
#[test]
fn whoever_is_put_down_near_a_resting_city_wakes_it_first() {
    for (off, rests) in [(0.0, false), (FAR, true)] {
        let mut v = visit(&["a"], false);
        let (size, at) = (v.game.terrain.size, (v.at.0 + off, v.at.1));
        let mut scratch = std::mem::take(&mut v.game.scratch);
        crate::resting::changes::put_at(&mut v.game.world, &mut scratch, size, at);
        assert_eq!((v.rests(), v.day().is_some()), (rests, rests), "{off} tiles off");
    }
}

/// One out in the land is none of the routine: what befalls them there is not their city's, but for
/// their going Down or dying.
#[test]
fn a_blow_at_one_far_away_leaves_their_city_at_rest() {
    let mut v = visit(&["a"], false);
    let mut soldier = resident("soldier");
    (soldier.x, soldier.y) = (v.at.0 + FAR, v.at.1);
    soldier.city_id = Some(v.city.clone());
    v.game.world.residents.push(soldier);
    let blow = StrikeAction { attacker_id: "a".into(), target_id: "soldier".into(), fine: 0 };
    let mut scratch = std::mem::take(&mut v.game.scratch);
    let size = v.game.terrain.size;
    struck(&mut v.game.world, &mut scratch, std::slice::from_ref(&blow), size);
    assert!(v.rests());
    v.game.world.residents.last_mut().unwrap().x = v.at.0;
    struck(&mut v.game.world, &mut scratch, &[blow], size);
    assert!(!v.rests() && v.day().is_none(), "a fight in the city");
}

/// One of a resting city sent out, as the Trade Organization sends a driver, walks from where they
/// stood.
#[test]
fn one_sent_out_of_a_resting_city_is_played_from_where_they_stood() {
    let mut v = visit(&["a"], false);
    let stood = {
        let r = rest_of(&v.game.world, &v.city).expect("at rest");
        r.day.stood.clone()
    };
    let (who, at) = stood.iter().next().unwrap();
    let caravan = json!({
        "id": "caravan", "postId": "post", "carriageId": "carriage", "driverId": who,
        "escortIds": [], "heading": "post", "stop": "storage", "toLoad": null,
        "holding": null
    });
    v.game.world.caravans.push(serde_json::from_value(caravan).expect("a caravan"));
    let Game { world, terrain, scratch, .. } = &mut v.game;
    crate::resting::step_resting(world, terrain, scratch);
    assert!(!v.rests() && v.day().is_some_and(|day| !day.stood.contains_key(who)));
    let r = v.game.r(who);
    assert_eq!((r.x, r.y), (at.x, at.y));
}

/// What visitors hand each other or eat of their own is none of the city's.
#[test]
fn only_what_visitors_give_or_take_ends_a_day() {
    let holds = |food: f64, hunger: f64| Holds {
        goods: Stock::from([(Good::Food, food)]),
        hunger: Some(hunger),
        inside: true,
        elsewhere: false,
        spoils: true,
    };
    let world = crate::test_world::empty_world();
    let party = |a: Holds, b: Holds| Party::from([("a".to_string(), a), ("b".to_string(), b)]);
    let before = party(holds(5.0, 50.0), holds(2.0, 60.0));
    let changed = |a, b| changed_hands(&world, &before, &party(a, b));
    assert!(!changed(holds(5.0, 49.0), holds(2.0, 59.0)));
    assert!(!changed(holds(4.0, 90.0), holds(2.0, 59.0)), "a meal of their own");
    assert!(changed(holds(5.0, 90.0), holds(2.0, 59.0)), "a meal of the city's");
    assert!(!changed(holds(3.0, 49.0), holds(4.0, 59.0)), "one handed the other two");
    assert!(changed(holds(3.0, 49.0), holds(2.0, 59.0)), "two given");
    assert!(changed_hands(&world, &before, &Party::new()), "both died there");
}

/// Somebody of `of` sent out who takes Food for the way at the next city's storage, within sight of
/// the village kept on its day, or with `off_its_reach` just off that city's reach: whether they come
/// to the village, and the cities that counts as given something.
fn takes_food_near_the_village(of: &str, off_its_reach: bool) -> (bool, Vec<String>) {
    let mut v = visit(&[], false);
    let Game { world, scratch, terrain, .. } = &mut v.game;
    wake(world, scratch, &v.city, Why::Traveller);
    assert!(matches!(world.city_rests.get(&v.city), Some(CityRest::Measured(_))));
    let mut store = building_by_id(world, &v.storage).expect("its storage").clone();
    (store.id, store.city_id) = ("next storage".into(), Some("next".into()));
    world.buildings.push(store);
    crate::world_index::forget_building_lookups();
    // Its storage just beyond the village's reach, where the village is in sight.
    let reaches = loop {
        world.buildings.last_mut().expect("the next storage").x += 1.0;
        let reaches = Reaches::of(world, terrain.size);
        let x = world.buildings.last().expect("the next storage").x as i32;
        let y = v.at.1 as i32;
        if reaches.city_at(x, y) == Some("next") && reaches.cities_near(x, y).contains(&&*v.city) {
            break reaches;
        }
    };
    let next = world.buildings.last().expect("the next storage").clone();
    let mut scout = resident("scout");
    (scout.x, scout.y, scout.city_id) = (next.x, next.y, Some(of.into()));
    if off_its_reach {
        while reaches.city_at(scout.x as i32, scout.y as i32).is_some() {
            scout.x -= 1.0;
        }
        assert_eq!(reaches.city_of(Some("next"), scout.x, scout.y), Some("next"), "on its land");
        assert!(reaches.cities_near(scout.x as i32, scout.y as i32).contains(&&*v.city));
    }
    let target = csp_shared::world::Tile { x: next.x + FAR, y: next.y };
    let walk = csp_shared::world::WalkOrder { target, path: None, progress: 0.0, army: None };
    scout.order = Some(ResidentOrder::WalkTo(walk));
    scout.carried = Stock::from([(Good::Food, 2.0)]);
    world.residents.push(scout);
    let comes = Comes::new(world, &reaches).to(world.residents.last().expect("the scout"));
    let comes = comes.contains(&&*v.city);
    let visits = &mut scratch.rest.visits;
    assert_eq!(visits.touched(world, &reaches), Vec::<String>::new());
    world.residents.last_mut().expect("the scout").carried.insert(Good::Food, 28.0);
    (comes, visits.touched(world, &reaches))
}

/// Found by `bench-sim resting-1000` (#1877): travellers took Food for the way at the storage of the
/// next city within sight of cities kept on their day, and every one of those had to measure a day
/// anew.
#[test]
fn what_one_takes_in_the_next_city_is_none_of_a_city_kept_on_its_day() {
    assert_eq!(takes_food_near_the_village("a third city", false).1, Vec::<String>::new());
    let (comes, touched) = takes_food_near_the_village("a third city", true);
    assert!(comes && touched.len() == 1, "taken on nobody's reach");
}

/// Found by `bench-sim resting-1000` (#1877): scouts, builders and drivers sent out, travellers from
/// the moment they were sent, kept the cities around awake while still on their own city's land.
#[test]
fn one_sent_out_comes_to_the_cities_around_only_once_off_their_own_citys_land() {
    assert_eq!(takes_food_near_the_village("next", true), (false, Vec::new()));
}

/// Found by `bench-sim resting-1000` (#1877): Food that went bad on travellers in sight of a city
/// kept on its day, as the day ended, counted as Food they gave it.
#[test]
fn what_spoils_on_a_visitor_is_none_of_a_city_kept_on_its_day() {
    let touched = |given: f64| {
        let mut v = visit(&["a"], false);
        let Game { world, scratch, terrain, .. } = &mut v.game;
        wake(world, scratch, &v.city, Why::Traveller);
        let reaches = Reaches::of(world, terrain.size);
        let a = world.residents.iter_mut().find(|r| r.id == "a").expect("the stranger");
        (a.x, a.y) = v.at;
        while reaches.city_at(a.x as i32, a.y as i32).is_some() {
            a.x += 1.0;
        }
        assert!(reaches.cities_near(a.x as i32, a.y as i32).contains(&v.city.as_str()));
        a.carried.insert(Good::Food, 200.0);
        world.tick = DAY - 1;
        let visits = &mut scratch.rest.visits;
        assert_eq!(visits.touched(world, &reaches), Vec::<String>::new());
        crate::spoilage::step_spoilage(world);
        let a = world.residents.iter_mut().find(|r| r.id == "a").expect("the stranger");
        assert_eq!(held(&a.carried, Good::Food), 199.0, "one unit went bad");
        a.carried.insert(Good::Food, 199.0 - given);
        world.tick = DAY;
        visits.touched(world, &reaches)
    };
    assert_eq!(touched(0.0), Vec::<String>::new());
    assert_eq!(touched(1.0).len(), 1, "one more given");
}
