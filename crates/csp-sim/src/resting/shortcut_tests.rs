//! A city that rests fares as it would have fared played in full (`CONTEXT.md`: Resting city), by
//! the tolerance of [`shortcut`](super::shortcut): the only city of a world, for up to a month.

use csp_shared::balance::NPC_TOWN;
use csp_shared::terrain::{tile_index, Terrain, TerrainMap};
use csp_shared::world::{ResourceKind, ResourceNode, WorldState};

use super::shortcut::{
    apart, at_home, beyond, more_food, only, other_meals, Fares, Play, FEW, FOOD,
};
use super::*;
use crate::npc_cities::found_npc_city;
use crate::npc_slow::room_for_daughters_at;
use crate::npc_test_world::{plains, village, village_by, village_that_rests};
use crate::random::Mulberry32;
use crate::test_support::world_with_city;
use crate::world::create_world;

/// A generated NPC town with a forest, stone and iron 60 tiles away, and no room for a daughter: it
/// stays the only city.
fn town() -> (WorldState, TerrainMap) {
    town_by(5.0)
}

/// The town its founding with `seed` makes.
fn town_by(seed: f64) -> (WorldState, TerrainMap) {
    let mut terrain = plains(400);
    let mut world = create_world(&terrain, 1);
    let mut m = Mulberry32::new(seed);
    let city = found_npc_city(&mut world, &terrain, &NPC_TOWN, 140, 140, &mut || m.next(), None);
    let home = crate::npc_behaviour::npc_home(&world, &city).expect("a home");
    let (hx, hy) = (home.x, home.y);
    for (kind, ground, x, y) in [
        (ResourceKind::Forest, Terrain::Forest, hx + 60.0, hy),
        (ResourceKind::Stone, Terrain::Hills, hx, hy + 60.0),
        (ResourceKind::IronOre, Terrain::Hills, hx + 60.0, hy + 60.0),
    ] {
        let id = format!("{kind:?}");
        let richness = Default::default();
        world.nodes.push(ResourceNode { id, kind, x, y, richness, stock: None });
        terrain.tiles[tile_index(terrain.size, x as i32, y as i32)] = ground as u8;
    }
    room_for_daughters_at(&mut world, terrain.size, (hx as i32, hy as i32), &[]);
    (world, terrain)
}

/// The only city of a world, played in full for `warm` days and on until it goes to rest, then for
/// `days` more, rested whenever it can be and in full, and compared after each of `at`. Returns
/// how many of the days it rested.
pub(super) fn compare(
    world: WorldState,
    terrain: &TerrainMap,
    warm: u64,
    at: &[usize],
    food: &[f64],
) -> f64 {
    let mut before = Play::new(world, terrain, None, true);
    for _ in 0..warm * DAY {
        before.tick();
    }
    let mut rested = Play::new(before.game.world, terrain, None, false);
    while !rested.rests() {
        rested.tick();
        assert!(rested.game.world.tick < (warm + 60) * DAY, "the city never rests");
    }
    // From here on, with its first day of rest before it.
    let rests = std::mem::take(&mut rested.game.world);
    let wakes = std::mem::take(&mut rested.game.scratch);
    let mut rested = Play::new(rests, terrain, None, false);
    rested.game.scratch = wakes;
    let days = *at.last().expect("a day to compare");
    let home = at_home(&rested.game.world, None);
    let in_full: Vec<Vec<Fares>> = food
        .iter()
        .map(|more| {
            let mut world = rested.game.world.clone();
            world.city_rests.clear();
            world.rest_changes += 1;
            more_food(&mut world, None, *more);
            other_meals(&mut world, &home, *more);
            let mut play = Play::new(world, terrain, None, true);
            for _ in 0..(days as u64 + 2) * DAY {
                play.tick();
            }
            play.days
        })
        .collect();
    let mut resting = 0;
    for _ in 0..days as u64 * DAY {
        rested.tick();
        resting += u64::from(rested.rests());
    }
    for &day in at {
        let worst = apart(&rested.days[day], &in_full, day);
        assert!(worst.of <= 1.0, "the rested city fares otherwise: {}", worst.what);
    }
    let resting = resting as f64 / TICKS_PER_GAME_DAY;
    eprintln!("rested {resting:.1} of {days} days, {:?}", rested.game.scratch.rest.wakes);
    resting
}

/// The only city of a world, rested whenever it can be for `days` from its first rest on, each of its
/// rests compared by itself with full plays from the moment it begins. For a city whose month hangs
/// on chance: a town played in full with 18 Food less, or everyone a point hungrier, ends it several
/// times the tolerance from where it ends otherwise, so its last day says nothing about its rests.
/// Returns how many of the days it rested.
fn compare_each_rest(world: WorldState, terrain: &TerrainMap, warm: u64, days: u64) -> f64 {
    let mut before = Play::new(world, terrain, None, true);
    for _ in 0..warm * DAY {
        before.tick();
    }
    let mut play = Play::new(before.game.world, terrain, None, false);
    while !play.rests() {
        play.tick();
        assert!(play.game.world.tick < (warm + 60) * DAY, "the city never rests");
    }
    let begun = play.game.world.tick;
    let (mut rested, mut rests) = (false, 0);
    let mut resting = 0;
    while play.game.world.tick < begun + days * DAY {
        if play.rests() && !rested {
            rests += 1;
            let world = &play.game.world;
            let home = at_home(world, None);
            let after = |more: Option<f64>| {
                let mut world = world.clone();
                if let Some(more) = more {
                    world.city_rests.clear();
                    world.rest_changes += 1;
                    more_food(&mut world, None, more);
                    other_meals(&mut world, &home, more);
                }
                let mut play = Play::new(world, terrain, None, more.is_some());
                for _ in 0..7 * DAY {
                    play.tick();
                }
                play.days
            };
            let in_full: Vec<Vec<Fares>> = FOOD.iter().map(|more| after(Some(*more))).collect();
            let at_rest = after(None);
            for day in [1, 5] {
                let worst = apart(&at_rest[day], &in_full, day);
                let day = (world.tick - begun) / DAY;
                assert!(worst.of <= 1.0, "the rest of day {day} fares otherwise: {}", worst.what);
            }
        }
        rested = play.rests();
        resting += u64::from(rested);
        play.tick();
    }
    let resting = resting as f64 / TICKS_PER_GAME_DAY;
    eprintln!("rested {resting:.1} of {days} days in {rests} rests");
    resting
}

#[test]
fn a_rested_village_fares_as_one_played_in_full() {
    let v = village_that_rests();
    assert!(compare(v.world, &v.terrain, 0, &[1, 5], FEW) >= 1.9);
}

/// How many days one village rests is chance: a Food more or less, or the tick its people decide on
/// (`NPC_DECIDE_TICKS`), and it rests 3 of 30 days or 12. The mean of many is not.
#[test]
#[ignore = "12 s alone; see #1789"]
fn villages_rest_a_share_of_their_month() {
    let rested = |seed: i32| {
        let v = village_by(f64::from(seed), None);
        let mut play = Play::new(v.world, &v.terrain, None, false);
        let mut ticks = 0;
        for _ in 0..30 * DAY {
            play.tick();
            ticks += u64::from(play.rests());
        }
        ticks as f64 / TICKS_PER_GAME_DAY
    };
    let days: Vec<f64> = (1..=12).map(rested).collect();
    let mean = days.iter().sum::<f64>() / days.len() as f64;
    eprintln!("rested {mean:.1} of 30 days: {days:.1?}");
    assert!(mean >= 7.0, "villages rest {mean:.1} of 30 days: {days:.1?}");
}

#[test]
fn a_rested_players_city_fares_as_one_played_in_full() {
    let (world, terrain) = world_with_city();
    assert!(compare(world, &terrain, 0, &[1], FEW) >= 0.9);
}

#[test]
#[ignore = "51 s alone; see #1789"]
fn a_village_rested_for_a_month_fares_as_one_played_in_full() {
    // Of 20 starts a unit of Food apart each rests 15 to 35 of 60 days: how many is chance.
    let v = village_that_rests();
    assert!(compare(v.world, &v.terrain, 0, &[1, 5, 30], &FOOD) >= 9.0);
    let v = village_that_rests();
    assert!(compare(v.world, &v.terrain, 40, &[1, 5, 30], &FOOD) >= 9.0);
}

#[test]
#[ignore = "45 s alone; see #1789"]
fn a_players_city_rested_for_a_month_fares_as_one_played_in_full() {
    let (world, terrain) = world_with_city();
    assert!(compare(world, &terrain, 0, &[1, 5, 30], &FOOD) >= 11.0);
}

/// While it grows it rests only between two projects, more once it has grown.
#[test]
#[ignore = "180 s alone; see #1789"]
fn a_town_rested_for_a_month_fares_as_one_played_in_full() {
    // Many a town never rests in months (of 64, 13 in 120 days): these are two that do.
    for (seed, warm, least) in [(16.0, 6, 1.0), (13.0, 50, 3.0)] {
        let (world, terrain) = town_by(seed);
        assert!(compare_each_rest(world, &terrain, warm, 30) >= least);
    }
}

/// The tolerance is what it says: between the full plays is none of it, and past it too far.
#[test]
fn how_far_apart_is_a_share_of_the_tolerance() {
    let food = |n: f64| beyond(n, (60.0, 80.0), 3.0, 0.1);
    assert_eq!((food(60.0), food(70.0), food(80.0)), (0.0, 0.0, 0.0));
    // 3 units and a tenth of the 60 or 80 beyond it.
    assert_eq!((food(51.0), food(91.0)), (1.0, 1.0));
    assert!(food(50.0) > 1.0 && food(92.0) > 1.0);
    // Where nothing is let by, the least bit is too far.
    assert!(beyond(5.0, (6.0, 6.0), 0.0, 0.0) > 1.0);
}

/// A city that holds what it would never have held played in full is found.
#[test]
fn a_city_of_many_that_fares_otherwise_is_found() {
    let v = village(None);
    let fares = |more: f64, ticks: u64| {
        let mut world = v.world.clone();
        more_food(&mut world, Some(&v.city), more);
        let mut play = Play::new(world, &v.terrain, Some(&v.city), true);
        (0..ticks).for_each(|_| play.tick());
        play.days
    };
    let in_full = [fares(0.0, 3 * DAY), fares(1.0, 3 * DAY)];
    assert!(apart(&fares(0.0, DAY)[1], &in_full, 1).of <= 1.0);
    let worst = apart(&fares(60.0, DAY)[1], &in_full, 1);
    assert!(worst.of > 1.0 && worst.what.contains("Food"), "{worst:?}");
}

/// Found by the game year: at rest the meters at home stand still and the travellers' run on, so one
/// average of both was at no hour of a full day what it was at rest.
#[test]
fn those_at_home_and_those_away_are_each_as_hungry_as_played_in_full() {
    let mut v = village(None);
    let of = v.world.residents.iter_mut().filter(|r| r.city_id.as_ref() == Some(&v.city));
    let mut people: Vec<_> = of.collect();
    people.iter_mut().for_each(|r| r.hunger = 90.0);
    people[0].hunger = 50.0;
    let away = BTreeSet::from([people[0].id.clone()]);
    let play = Play::new(v.world, &v.terrain, Some(&v.city), true).with_away(&away);
    let day = &play.days[0];
    assert_eq!(day.hunger, [90.0, 50.0]);
    let in_full = [vec![day.clone(); 3]];
    assert_eq!(apart(day, &in_full, 0).of, 0.0);
    for (hunger, whose) in [([80.0, 50.0], "at home"), ([90.0, 40.0], "away")] {
        let mut rested = day.clone();
        rested.hunger = hunger;
        let worst = apart(&rested, &in_full, 0);
        assert!(worst.of > 1.0 && worst.what.contains(whose), "{worst:?}");
    }
}

/// Found by the game year (#1884): played in full, a town's miner far out left his load on a pile
/// at the mine, rested he still carried it, and the comparison counted it only on him.
#[test]
fn a_pile_at_a_workplace_out_of_reach_is_the_city_s() {
    use csp_shared::world::{BuildingKind, Good, Pile, Stock};
    let (mut world, terrain) = town();
    let city = world.cities[0].id.clone();
    let size = terrain.size;
    // Across the map from the town.
    let home = crate::npc_behaviour::npc_home(&world, &city).expect("a home");
    let (hx, hy) = (home.x, home.y);
    let far = |d: f64| ((hx + 200.0 + d).rem_euclid(400.0), (hy + 200.0).rem_euclid(400.0));
    let (x, y) = far(0.0);
    world.buildings.push(crate::test_support::building("far mine", BuildingKind::Mine, None, x, y));
    let c = world.cities.iter_mut().find(|c| c.id == city).expect("the town");
    c.workplace_ids.get_or_insert_with(Vec::new).push("far mine".into());
    for (id, (x, y)) in [("at the mine", far(0.0)), ("beside it", far(2.0))] {
        let goods = Stock::from([(Good::IronOre, 21.0)]);
        world.piles.push(Pile { id: id.into(), x, y, goods });
    }
    let reaches = crate::queries::reach::Reaches::of(&world, size);
    assert_eq!(reaches.city_at(x as i32, y as i32), None, "the mine is out of reach");
    let piles: Vec<String> = only(&world, size, &city).piles.into_iter().map(|p| p.id).collect();
    assert_eq!(piles, ["at the mine"]);
}
