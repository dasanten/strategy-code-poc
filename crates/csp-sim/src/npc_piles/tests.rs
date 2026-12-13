//! Goods on a pile (`CONTEXT.md`): a city short of a good with none of it in its stores sends
//! one of its residents for what lies on a pile in its reach.

use csp_shared::balance::OWN_FOOD;
use csp_shared::terrain::{tile_index, Terrain};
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
    send_for_piles(&mut v.world, &city, &adults, storage, None, v.terrain.size);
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
    let on = v.world.buildings.last();
    let p = Reached { pile: &v.world.piles[0], on, far: OUT, way: None };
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
    // However far off, on any tile of one of its own workplaces.
    let home = (v.home.x as i32 - NPC_NODE_REACH as i32 - 50, v.home.y as i32);
    let own = own_workplace_indices(&v.world, v.city());
    for by in [0.0, 1.0] {
        let mut pile = v.world.piles[0].clone();
        (pile.x, pile.y) = (pile.x + by, pile.y + by);
        let at = |own: &[usize]| reached(&v.world, v.city(), home, own, &pile, 1000);
        assert!(at(&own).is_some_and(|p| p.far > NPC_NODE_REACH && p.on.is_some()));
        assert!(at(&[]).is_none());
    }
}

/// A pile with no way to it keeps nobody from the next one.
#[test]
fn a_pile_with_no_way_to_it_is_passed_over_for_the_next() {
    let mut v = with_pile(&[(Good::Iron, 3.0)]);
    let (x, y) = (v.home.x, v.home.y + 35.0);
    let goods = Stock::from([(Good::Iron, 3.0)]);
    v.world.piles.insert(0, Pile { id: "p0".into(), x, y, goods });
    for dy in -2..=2_i32 {
        for dx in -2..=2_i32 {
            if dx.abs().max(dy.abs()) == 2 {
                let t = tile_index(v.terrain.size, x as i32 + dx, y as i32 + dy);
                v.terrain.tiles[t] = Terrain::Sea as u8;
            }
        }
    }
    let mut runner = Runner::new(&v.terrain);
    for _ in 0..TICKS_PER_GAME_DAY as usize {
        runner.step(&mut v.world, &v.terrain);
    }
    assert_eq!(stored(&v, Good::Iron), 3.0);
}

/// Ways of which the one to this tile is none.
struct NoWayTo((i32, i32));

impl WayFinder for NoWayTo {
    fn way(
        &mut self,
        _key: &str,
        _from: (i32, i32),
        to: (i32, i32),
        _side: Option<&str>,
        _area: Option<std::collections::HashSet<usize>>,
    ) -> PathResult {
        if to == self.0 {
            return PathResult::Unreachable;
        }
        PathResult::Found { path: Vec::new(), cost: 0.0 }
    }

    fn no_way(&self, _r: &Resident, _to: (i32, i32)) -> bool {
        false
    }
}

/// Nobody leaves what they do for a pile its city finds no way to.
#[test]
fn nobody_sets_out_for_a_pile_with_no_way_to_it() {
    for cut_off in [false, true] {
        let mut v = with_pile(&[(Good::Iron, 3.0)]);
        plan_city(&mut v.world, &v.city, Some(&v.terrain), None, None);
        let city = v.city().clone();
        let adults: Vec<usize> = (0..v.world.residents.len()).collect();
        let pile = (v.world.piles[0].x as i32, v.world.piles[0].y as i32);
        let mut ways = NoWayTo(if cut_off { pile } else { (0, 0) });
        let (storage, size) = (Some(v.storage()), v.terrain.size);
        send_for_piles(&mut v.world, &city, &adults, storage, Some(&mut ways), size);
        let goes = v.world.residents.iter().any(|r| {
            matches!(&r.order, Some(ResidentOrder::WalkTo(o)) if (o.target.x as i32, o.target.y as i32) == pile)
        });
        assert_eq!(goes, !cut_off);
    }
}

/// A city out of Food fetches its horses' fodder and eats it (Daniel, 2026-12-11), but not while it
/// has some in store.
#[test]
fn a_city_out_of_food_fetches_its_horses_fodder() {
    for (stored, goes) in [(300.0, 0), (0.0, 1)] {
        let mut v = with_pile(&[]);
        v.world.piles.clear();
        v.world.horses.clear();
        let city = v.city.clone();
        crate::npc_cities::give_npc_horses(&mut v.world, &v.terrain, &city);
        let (pile, horse) = (&v.world.piles[0], &v.world.horses[0]);
        assert_eq!((pile.x, pile.y), (horse.x, horse.y), "the fodder lies by them");
        let s = v.storage();
        v.world.buildings[s].stock.as_mut().unwrap().insert(Good::Food, stored);
        assert_eq!(sent(&mut v), goes, "{stored} Food in store");
    }
}

/// With no Food on them and none in the storage nobody sets out, but for a pile with Food.
#[test]
fn nobody_sets_out_hungry_with_no_food_to_take() {
    for (stored, on_pile, goes) in [(0.0, 0.0, 0), (1.0, 0.0, 0), (0.0, 5.0, 1)] {
        let mut v = with_pile(&[(Good::Iron, 3.0), (Good::Food, on_pile)]);
        v.world.piles[0].x += 6.0;
        v.world.horses.clear();
        let s = v.storage();
        v.world.buildings[s].stock.as_mut().unwrap().insert(Good::Food, stored);
        for r in &mut v.world.residents {
            r.carried.clear();
        }
        assert_eq!(sent(&mut v), goes, "{stored} in store, {on_pile} on the pile");
        let fetches = |r: &Resident| matches!(r.order, Some(ResidentOrder::Fetch(_)));
        assert!(!v.world.residents.iter().any(fetches));
    }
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

/// Ways that go `cost` tiles of plains to every tile, as round water.
struct WayRound(f64);

impl WayFinder for WayRound {
    fn way(
        &mut self,
        _key: &str,
        _from: (i32, i32),
        _to: (i32, i32),
        _side: Option<&str>,
        _area: Option<std::collections::HashSet<usize>>,
    ) -> PathResult {
        PathResult::Found { path: Vec::new(), cost: self.0 }
    }

    fn no_way(&self, _r: &Resident, _to: (i32, i32)) -> bool {
        false
    }
}

/// Bug #1930: city4242's lumber camp lay 62 tiles off as the crow flies and 618 round water. Its
/// farmer was sent for the Wood on its pile with 2 Food, the Food for the crow's line, and went Down
/// on the way home. The Food for the way is for the way they walk: with what lasts the crow's line
/// nobody sets out, and one who carries what the way round eats does.
#[test]
fn the_food_for_the_way_to_a_pile_is_for_the_way_round() {
    // 600 tiles each way, there and back: over 6 days, more than 3 Food.
    for (on_them, goes) in [(OWN_FOOD, 0), (5.0, 1)] {
        let mut v = with_pile(&[(Good::Iron, 3.0)]);
        plan_city(&mut v.world, &v.city, Some(&v.terrain), None, None);
        for r in &mut v.world.residents {
            r.carried.insert(Good::Food, on_them);
        }
        let city = v.city().clone();
        let adults: Vec<usize> = (0..v.world.residents.len()).collect();
        let pile = (v.world.piles[0].x as i32, v.world.piles[0].y as i32);
        let mut ways = WayRound(600.0);
        let (storage, size) = (Some(v.storage()), v.terrain.size);
        send_for_piles(&mut v.world, &city, &adults, storage, Some(&mut ways), size);
        let to_pile = |r: &&Resident| matches!(&r.order, Some(ResidentOrder::WalkTo(o)) if (o.target.x as i32, o.target.y as i32) == pile);
        assert_eq!(
            v.world.residents.iter().filter(to_pile).count(),
            goes,
            "{on_them} Food on them"
        );
    }
}
