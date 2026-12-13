//! Spoilage (`CONTEXT.md`: Spoilage).

use std::collections::HashMap;

use csp_shared::balance::FOOD_SPOIL_PER_DAY;
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{Good, RealmEventWhat, Stock, WorldState};

use crate::awake;
use crate::events::record_event;
use crate::queries::names::held;

/// Spoilage (`stepSpoilage`, `CONTEXT.md`: Spoilage): at the end of each game day,
/// `FOOD_SPOIL_PER_DAY` of the Food in every place goes bad: in storages, carried by residents, on
/// carriages and in piles. Other goods keep. Goods stay whole units: the part of a unit left over
/// spoils by chance, so on average the share is exact, and the chance is drawn from the world's
/// seed so a replay matches. A pile left with nothing is gone. What a realm lost (in its cities'
/// storages, its residents' loads and its carriages) goes in its Player's log as one event.
pub fn step_spoilage(world: &mut WorldState) {
    let day = TICKS_PER_GAME_DAY as u64;
    if world.tick % day != day - 1 {
        return;
    }
    let (seed, tick) = (world.seed, world.tick);
    // By realm, in the order the realms first lost Food (a `Map`'s order).
    let mut lost: Vec<(String, f64)> = Vec::new();
    let mut spoil = |holder: &str, stock: Option<&mut Stock>, realm_id: Option<String>| {
        let Some(stock) = stock else { return };
        let food = held(stock, Good::Food);
        if food <= 0.0 {
            return;
        }
        let units = spoils(seed, tick, holder, food);
        let left = food - units;
        if left > 0.0 {
            stock.insert(Good::Food, left);
        } else {
            stock.shift_remove(&Good::Food);
        }
        if let Some(realm_id) = realm_id {
            if units > 0.0 {
                match lost.iter_mut().find(|(id, _)| *id == realm_id) {
                    Some((_, n)) => *n += units,
                    None => lost.push((realm_id, units)),
                }
            }
        }
    };
    let city_realm: HashMap<String, Option<String>> =
        // all: Food spoils by the day in a resting city too (`CONTEXT.md`: Resting city).
        world.cities.iter().map(|c| (c.id.clone(), c.realm_id.clone())).collect();
    // all: as above. What those at rest have on them is on its way to a storage (`resting::measure`).
    for i in 0..world.buildings.len() {
        let b = &mut world.buildings[i];
        if b.stock.is_none() {
            continue;
        }
        let realm = b.city_id.as_ref().and_then(|id| city_realm.get(id).cloned().flatten());
        spoil(&b.id, b.stock.as_mut(), realm);
    }
    for i in awake::resident_indices(world) {
        let r = &mut world.residents[i];
        spoil(&r.id, Some(&mut r.carried), r.owner.clone());
    }
    let at_rest: Vec<bool> = world.carriages.iter().map(|k| awake::rests(world, &k.id)).collect();
    for (k, _) in world.carriages.iter_mut().zip(at_rest).filter(|(_, rests)| !rests) {
        spoil(&k.id, Some(&mut k.load), k.realm_id.clone());
    }
    for i in awake::pile_indices(world) {
        let p = &mut world.piles[i];
        spoil(&p.id, Some(&mut p.goods), None);
    }
    // all: an empty pile goes, wherever it lies.
    world.piles.retain(|p| p.goods.values().any(|n| *n > 0.0));
    for (realm_id, units) in lost {
        record_event(world, Some(&realm_id), RealmEventWhat::FoodSpoiled { units });
    }
}

/// A number in [0, 1) that depends only on its inputs (`chance`: FNV-1a hash of
/// `${seed}:${tick}:${id}`, then an integer mix). `for (const ch of text)` walks code points, and
/// `ch.charCodeAt(0)` is the first UTF-16 unit of each.
/// The units of `food` that `holder` holds which go bad at the end of the day whose last tick is
/// `tick`.
pub fn spoils(seed: i64, tick: u64, holder: &str, food: f64) -> f64 {
    let due = food * FOOD_SPOIL_PER_DAY;
    let extra = if chance(seed, tick, holder) < due % 1.0 { 1.0 } else { 0.0 };
    food.min(due.floor() + extra)
}

fn chance(seed: i64, tick: u64, id: &str) -> f64 {
    let mut h = 0x811c_9dc5_u32 as i32;
    for ch in format!("{seed}:{tick}:{id}").chars() {
        let mut units = [0u16; 2];
        let first = ch.encode_utf16(&mut units)[0];
        h = (h ^ i32::from(first)).wrapping_mul(0x0100_0193);
    }
    let mix = |h: i32| h ^ (((h as u32) >> 16) as i32);
    h = mix(h).wrapping_mul(0x045d_9f3b);
    h = mix(h).wrapping_mul(0x045d_9f3b);
    f64::from(mix(h) as u32) / 4_294_967_296.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use csp_shared::world::Pile;

    use crate::invariants::check_all;
    use crate::npc_test_world::Runner;
    use crate::test_support::{same_json, world_with_city};

    /// Runs spoilage alone for some game days (`wait`).
    fn wait(world: &mut WorldState, days: f64) {
        for _ in 0..(days * TICKS_PER_GAME_DAY) as u64 {
            step_spoilage(world);
            world.tick += 1;
        }
    }

    fn storage(world: &mut WorldState) -> &mut Stock {
        let b =
            world.buildings.iter_mut().find(|b| b.kind == csp_shared::world::BuildingKind::Storage);
        b.unwrap().stock.get_or_insert_with(Stock::new)
    }

    // spoilage.test.ts: spoils the balance share of a storage’s food each game day, and nothing else
    #[test]
    fn spoils_the_balance_share_of_a_storages_food_each_game_day_and_nothing_else() {
        let (mut world, _) = world_with_city();
        let all = Stock::from([(Good::Food, 1000.0), (Good::Wood, 1000.0), (Good::Coins, 1000.0)]);
        *storage(&mut world) = all.clone();
        wait(&mut world, 0.99);
        assert_eq!(*storage(&mut world), all);
        wait(&mut world, 0.02);
        let mut spoiled = all.clone();
        spoiled.insert(Good::Food, 1000.0 - 1000.0 * FOOD_SPOIL_PER_DAY);
        assert_eq!(*storage(&mut world), spoiled);
    }

    // spoilage.test.ts: spoils food carried by residents and carriages, and in piles
    #[test]
    fn spoils_food_carried_by_residents_and_carriages_and_in_piles() {
        let (mut world, _) = world_with_city();
        world.residents[0].carried = Stock::from([(Good::Food, 10.0), (Good::Stone, 5.0)]);
        world.carriages[0].load = Stock::from([(Good::Food, 400.0)]);
        let (x, y) = (world.residents[0].x, world.residents[0].y);
        let goods = Stock::from([(Good::Food, 400.0), (Good::Iron, 2.0)]);
        world.piles.push(Pile { id: "p1".into(), x, y, goods });
        wait(&mut world, 1.0);
        assert!(held(&world.residents[0].carried, Good::Food) <= 10.0);
        assert_eq!(held(&world.residents[0].carried, Good::Stone), 5.0);
        let left = 400.0 - 400.0 * FOOD_SPOIL_PER_DAY;
        assert_eq!(world.carriages[0].load, Stock::from([(Good::Food, left)]));
        assert_eq!(world.piles[0].goods, Stock::from([(Good::Food, left), (Good::Iron, 2.0)]));
    }

    // spoilage.test.ts: keeps small stocks in whole units and spoils them at the right rate on average
    #[test]
    fn keeps_small_stocks_in_whole_units_and_spoils_them_at_the_right_rate_on_average() {
        let (mut world, _) = world_with_city();
        for i in 0..1000 {
            world.piles.push(Pile {
                id: format!("p{i}"),
                x: f64::from(i % 300),
                y: f64::from(i / 300),
                goods: Stock::from([(Good::Food, 10.0)]),
            });
        }
        wait(&mut world, 1.0);
        let left: Vec<f64> = world.piles.iter().map(|p| held(&p.goods, Good::Food)).collect();
        assert!(left.iter().all(|n| *n == 9.0 || *n == 10.0));
        let lost = 10_000.0 - left.iter().sum::<f64>();
        assert!((lost - 10_000.0 * FOOD_SPOIL_PER_DAY).abs() < 50.0);
    }

    // spoilage.test.ts: lets a pile of food rot away entirely
    #[test]
    fn lets_a_pile_of_food_rot_away_entirely() {
        let (mut world, _) = world_with_city();
        let goods = Stock::from([(Good::Food, 1.0)]);
        world.piles.push(Pile { id: "p1".into(), x: 0.0, y: 0.0, goods });
        wait(&mut world, 1000.0);
        assert!(world.piles.is_empty());
    }

    // spoilage.test.ts: spoils the same way given the same seed
    #[test]
    fn spoils_the_same_way_given_the_same_seed() {
        let run = || {
            let (mut world, _) = world_with_city();
            for r in &mut world.residents {
                r.carried = Stock::from([(Good::Food, 7.0)]);
            }
            wait(&mut world, 5.0);
            world.residents.iter().map(|r| held(&r.carried, Good::Food)).collect::<Vec<_>>()
        };
        assert_eq!(run(), run());
    }

    // spoilage.test.ts: keeps the invariants over a game day
    #[test]
    fn keeps_the_invariants_over_a_game_day() {
        let (mut world, terrain) = world_with_city();
        world.residents[0].carried = Stock::from([(Good::Food, 3.0)]);
        let mut runner = Runner::new(&terrain);
        for _ in 0..TICKS_PER_GAME_DAY as usize {
            runner.step(&mut world, &terrain);
        }
        assert_eq!(check_all(&world, &terrain), []);
    }

    // spoilage.test.ts: reports goods held in part units
    #[test]
    fn reports_goods_held_in_part_units() {
        let (mut world, terrain) = world_with_city();
        *storage(&mut world) = Stock::from([(Good::Food, 2.5)]);
        let id = world
            .buildings
            .iter()
            .find(|b| b.kind == csp_shared::world::BuildingKind::Storage)
            .unwrap()
            .id
            .clone();
        let found: Vec<(String, Vec<String>)> =
            check_all(&world, &terrain).into_iter().map(|v| (v.invariant, v.entity_ids)).collect();
        assert_eq!(found, [("goods-in-whole-units".to_string(), vec![id])]);
    }

    #[test]
    fn writes_what_a_realm_lost_in_its_log() {
        let (mut world, _) = world_with_city();
        *storage(&mut world) = Stock::from([(Good::Food, 1000.0)]);
        wait(&mut world, 1.0);
        let spoiled: Vec<f64> = world
            .events
            .iter()
            .filter_map(|e| {
                if let RealmEventWhat::FoodSpoiled { units } = e.what {
                    Some(units)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(spoiled.len(), 1);
        assert!(spoiled[0] >= 1000.0 * FOOD_SPOIL_PER_DAY);
    }

    #[test]
    fn spoils_what_the_typescript_spoils_unit_for_unit() {
        let expected: serde_json::Value =
            serde_json::from_str(include_str!("residents/expected.json")).expect("expected.json");
        for case in expected["spoiled"].as_array().unwrap() {
            let want = &case["world"];
            let (mut world, _) = world_with_city();
            world.seed = case["seed"].as_i64().unwrap();
            // The tick the TypeScript spoiled them at, the last of a game day by today's clock too.
            world.tick = 4319;
            assert_eq!((world.tick + 1) as f64 % TICKS_PER_GAME_DAY, 0.0);
            world.next_id = 10;
            world.events.clear();
            world.realms.truncate(1);
            world.realms[0].id = "realm1".into();
            world.cities.truncate(1);
            world.cities[0].id = "city1".into();
            world.cities[0].realm_id = Some("realm1".into());
            world.buildings.truncate(1);
            world.buildings[0].id = "b1".into();
            world.buildings[0].city_id = Some("city1".into());
            world.buildings[0].stock = Some(Stock::from([(Good::Food, 337.0), (Good::Wood, 4.0)]));
            let template = world.residents[0].clone();
            world.residents = (0..20)
                .map(|i| {
                    let mut r = template.clone();
                    r.id = format!("r{i}");
                    r.owner = (i % 2 == 1).then(|| "realm1".to_string());
                    r.carried = Stock::from([(Good::Food, f64::from(i))]);
                    r
                })
                .collect();
            world.carriages.truncate(1);
            world.carriages[0].id = "k1".into();
            world.carriages[0].realm_id = Some("realm1".into());
            world.carriages[0].load = Stock::from([(Good::Food, 55.0)]);
            world.piles = (0..30)
                .map(|i| Pile {
                    id: format!("pile{i}"),
                    x: f64::from(i),
                    y: 0.0,
                    goods: Stock::from([(Good::Food, f64::from(i % 7 + 1))]),
                })
                .collect();
            step_spoilage(&mut world);
            let seed = &case["seed"];
            assert!(same_json(&world.piles, &want["piles"]), "seed {seed}");
            assert!(same_json(&world.events, &want["events"]), "seed {seed}");
            assert!(same_json(&world.buildings[0].stock, &want["buildings"][0]["stock"]));
            assert!(same_json(&world.carriages[0].load, &want["carriages"][0]["load"]));
            for (r, w) in world.residents.iter().zip(want["residents"].as_array().unwrap()) {
                assert!(same_json(&r.carried, &w["carried"]), "{}", r.id);
            }
        }
    }
}
