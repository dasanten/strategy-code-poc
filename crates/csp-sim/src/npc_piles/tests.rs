//! Goods on a pile (`CONTEXT.md`): a city short of a good with none of it in its stores sends
//! one of its residents for what lies on a pile in its reach.

use csp_shared::balance::OWN_FOOD;
use csp_shared::time::TICKS_PER_GAME_DAY;

use super::*;
use crate::invariants::check_all;
use crate::npc_behaviour::put_to_work;
use crate::npc_plan::plan_city;
use crate::npc_test_world::{village, Runner, Village};
use crate::test_support::building;

/// Tiles from the village's home to its smelter.
const OUT: f64 = 50.0;

/// A village rich in all but Iron, with a finished smelter of its own `OUT` tiles off, without ore, and
/// `goods` on the smelter's pile.
fn with_pile(goods: &[(Good, f64)]) -> Village {
    let mut v = village(None);
    let s = v.storage();
    v.world.buildings[s].stock =
        Some(Stock::from([(Good::Food, 300.0), (Good::Wood, 400.0), (Good::Stone, 400.0)]));
    let (x, y) = (v.home.x, v.home.y + OUT);
    v.world.buildings.push(building("smelter", BuildingKind::Smelter, None, x, y));
    v.city_mut().workplace_ids.get_or_insert_with(Vec::new).push("smelter".into());
    v.world.piles.push(Pile { id: "p1".into(), x, y, goods: goods.iter().copied().collect() });
    for r in &mut v.world.residents {
        r.carried.insert(Good::Food, OWN_FOOD);
    }
    v
}

fn stored(v: &Village, good: Good) -> f64 {
    held_in(v.world.buildings[v.storage()].stock.as_ref(), good)
}

/// Plans the village and sends for its piles; how many go to p1.
fn sent(v: &mut Village) -> usize {
    plan_city(&mut v.world, &v.city, Some(&v.terrain), None, None);
    send(v)
}

/// Sends for the village's piles, as planned; how many are on the way to p1.
fn send(v: &mut Village) -> usize {
    let city = v.city().clone();
    let adults: Vec<usize> = (0..v.world.residents.len()).collect();
    let storage = Some(v.storage());
    send_for_piles(&mut v.world, &city, &adults, storage, v.terrain.size);
    let to = (v.world.piles[0].x, v.world.piles[0].y);
    let goes = |r: &Resident| matches!(&r.order, Some(ResidentOrder::WalkTo(o)) if (o.target.x, o.target.y) == to);
    adults.into_iter().filter(|&i| goes(&v.world.residents[i])).count()
}

/// Bug #1814: Iron lay beside the smelter for days while the city was short of it.
#[test]
fn iron_left_at_its_smelter_comes_into_its_storage_within_a_day() {
    let mut v = with_pile(&[(Good::Iron, 3.0)]);
    assert!(wanted(&v.world, v.city(), v.terrain.size).contains(&Good::Iron));
    let mut runner = Runner::new(&v.terrain);
    for _ in 0..TICKS_PER_GAME_DAY as usize {
        runner.step(&mut v.world, &v.terrain);
        if stored(&v, Good::Iron) >= 3.0 {
            break;
        }
    }
    assert_eq!(check_all(&v.world, &v.terrain), []);
    assert_eq!(stored(&v, Good::Iron), 3.0);
    assert!(v.world.piles.iter().all(|p| p.id != "p1"), "nothing left on the pile");
}

#[test]
fn one_goes_at_a_time() {
    let mut v = with_pile(&[(Good::Iron, 3.0)]);
    assert_eq!(sent(&mut v), 1);
    assert_eq!(send(&mut v), 1, "no second while one is on the way");
}

#[test]
fn nobody_goes_for_what_it_has_in_store() {
    let mut v = with_pile(&[(Good::Iron, 3.0)]);
    let s = v.storage();
    v.world.buildings[s].stock.as_mut().unwrap().insert(Good::Iron, 1.0);
    assert_eq!(sent(&mut v), 0);
}

#[test]
fn what_a_workplace_uses_and_its_crews_food_stay_there() {
    let mut v = with_pile(&[(Good::IronOre, 4.0), (Good::Food, 9.0)]);
    let s = v.storage();
    v.world.buildings[s].stock = Some(Stock::new());
    let short = wanted(&v.world, v.city(), v.terrain.size);
    assert!(short.contains(&Good::Food), "{short:?}");
    let p = Reached { pile: &v.world.piles[0], on: v.world.buildings.last() };
    assert_eq!(to_fetch(&v.world, p, Good::IronOre), 0.0);
    assert_eq!(to_fetch(&v.world, p, Good::Food), 0.0);
    assert_eq!(sent(&mut v), 0);
}

#[test]
fn only_what_lies_in_its_reach_and_on_nobody_elses_building() {
    // On the open ground, in its set reach.
    let mut v = with_pile(&[(Good::Iron, 3.0)]);
    v.world.piles[0].x += 6.0;
    assert_eq!(sent(&mut v), 1);
    // At a smelter that is another's.
    let mut v = with_pile(&[(Good::Iron, 3.0)]);
    v.city_mut().workplace_ids = None;
    assert_eq!(sent(&mut v), 0);
    // Further off than its set reach: the village's map is too small, so the rule itself is asked.
    let v = with_pile(&[(Good::Iron, 3.0)]);
    let far = |tiles: i32| {
        let home = (v.home.x as i32 - tiles, v.home.y as i32);
        let mut pile = v.world.piles[0].clone();
        (pile.x, pile.y) = (v.home.x, v.home.y + OUT + 6.0);
        reached(&v.world, v.city(), home, &[], &pile, 1000).is_some()
    };
    assert!(far(0) && !far(NPC_NODE_REACH as i32));
}

/// With every hand at work one leaves their work for it, but not while the pile's own workers are
/// there to carry it home.
#[test]
fn one_at_work_goes_unless_the_pile_has_workers_of_its_own() {
    for worked in [false, true] {
        let mut v = with_pile(&[(Good::Iron, 3.0)]);
        plan_city(&mut v.world, &v.city, Some(&v.terrain), None, None);
        let farm = v.world.buildings.iter().find(|b| b.kind == BuildingKind::Farm).unwrap().clone();
        let smelter = v.world.buildings.last().unwrap().clone();
        let ids: Vec<String> = v.world.residents.iter().map(|r| r.id.clone()).collect();
        for (i, id) in ids.iter().enumerate() {
            let place = if worked && i == 0 { &smelter } else { &farm };
            let job = csp_shared::world::CityJob {
                kind: if i == 0 { CityJobKind::Work } else { CityJobKind::Farm },
                building_id: Some(place.id.clone()),
                target_id: None,
                stable_id: None,
                ground_id: None,
                subject: None,
            };
            v.world.city_plans.get_mut(&v.city).unwrap().jobs.insert(id.clone(), job);
            let r = &mut v.world.residents[i];
            put_to_work(r, place);
            (r.x, r.y) = (place.x, place.y);
            let order = serde_json::json!({ "kind": "workAt", "buildingId": place.id, "at": { "x": place.x, "y": place.y }, "progress": 0 });
            r.order = Some(serde_json::from_value(order).unwrap());
        }
        assert_eq!(send(&mut v), usize::from(!worked), "worked: {worked}");
    }
}
