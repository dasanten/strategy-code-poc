//! Every order kind wakes the cities it changes (`CONTEXT.md`: Waking), each tried as the
//! random-order run gives it: on a copy of the world with every city at rest.

use std::collections::BTreeMap;

use super::*;
use crate::invariants::{all_at_rest, rests_untouched};
use crate::orders::{OrderQueue, OrderReply};
use crate::queries::reach::Reaches;
use crate::resting::changes::{changes_of, rest_all, Changes};
use crate::resting::home::{sent_away, stirred, where_is};
use crate::resting::DAY;
use crate::tick::Scratch;
use crate::world_index::resident_by_id;

/// How often each kind is tried in a seed's run, and the run's ticks.
const TRIES: usize = 2;
const TICKS: u64 = 75;

/// Applies an order to the world with every city at rest. `None` if it is refused; else the cities
/// it woke, and what it changed of one it left at rest.
fn woken(
    world: &WorldState,
    queue: &mut OrderQueue,
    size: i32,
    (user_id, order): &(u64, Value),
) -> Option<(Vec<String>, Vec<String>)> {
    let sender = OrderSender::player(*user_id, &format!("Player {user_id}"));
    let mut world = world.clone();
    world.city_rests.clear();
    rest_all(&mut world, size);
    // A city the asked one is visiting is never at rest: their coming woke it.
    let asked = order["residentId"].as_str().and_then(|id| resident_by_id(&world, id));
    let visited = asked.and_then(|r| {
        let here = where_is(&Reaches::of(&world, size), r)?.to_string();
        (r.city_id.as_ref() != Some(&here)).then_some(here)
    });
    let visited = visited.unwrap_or_default();
    let before = all_at_rest(&world);
    match queue.receive(&world, &sender, &json!("q"), order) {
        OrderReply::Rejected { .. } => return None,
        OrderReply::Ack { .. } => (),
    }
    queue.apply_waiting(&mut world, &mut Scratch::default());
    let woke = before.keys().filter(|id| !world.city_rests.contains_key(*id)).cloned().collect();
    let broken = rests_untouched(&before, &world).into_iter();
    let broken = broken.filter(|v| !v.entity_ids.contains(&visited)).map(|v| v.message).collect();
    Some((woke, broken))
}

/// Tries the orders of a seed's run. Every kind accepted in it was tried, and between them the
/// seeds have every kind accepted (`every_order_kind_is_accepted`).
fn wakes_what_it_changes(seed: u64) {
    let (mut world, terrain) = world::random_world();
    let size = terrain.size;
    let users: Vec<u64> = world.realms.iter().map(|r| r.user_id).collect();
    let kinds = run_kinds(Arc::new(terrain.clone()), &users).kinds;
    let mut queue = OrderQueue::new(kinds, Some(Arc::new(terrain.clone())));
    let mut draws = Draws::new(seed);
    let mut tried: BTreeMap<String, usize> = BTreeMap::new();
    let land = terrain.clone();
    let mut each = |world: &WorldState, at: u64| {
        let given = match at {
            0 => first_requests(world),
            _ => requests(&mut draws, world, &land, &users),
        };
        for request in &given {
            let order = &request.1;
            let Some(kind) = order["kind"].as_str().filter(|k| changes_of(k).is_some()) else {
                continue;
            };
            if tried.get(kind).is_some_and(|n| *n >= TRIES) {
                continue;
            }
            let Some((woke, broken)) = woken(world, &mut queue, size, request) else { continue };
            *tried.entry(kind.to_string()).or_default() += 1;
            assert!(broken.is_empty(), "{order} woke {woke:?}, but {broken:?}");
            let home = order["residentId"].as_str().and_then(|id| {
                world.residents.iter().find(|r| r.id == id).and_then(|r| r.city_id.clone())
            });
            match changes_of(kind).expect("said") {
                Changes::Nothing(_) => assert!(woke.is_empty(), "{order} woke {woke:?}"),
                Changes::Named(_) => {
                    if let Some(home) = home {
                        assert!(woke.contains(&home), "{order} left {home} at rest");
                    }
                }
                Changes::Realm => assert!(!woke.is_empty(), "{order} woke no city"),
            }
        }
        given
    };
    let given =
        play(&mut world, terrain, seed, TICKS, &mut each, &mut |_| {}).expect("a sound run");
    let accepted =
        given.iter().filter(|g| g.refused.is_none()).filter_map(|g| g.order["kind"].as_str());
    let never: Vec<_> = accepted.filter(|k| !tried.contains_key(*k)).collect();
    assert!(never.is_empty(), "never tried: {never:?}");
}

#[test]
fn orders_of_seed_7_wake_the_cities_they_change() {
    wakes_what_it_changes(7);
}

#[test]
fn orders_of_seed_10_wake_the_cities_they_change() {
    wakes_what_it_changes(10);
}

#[test]
fn orders_of_seed_15_wake_the_cities_they_change() {
    wakes_what_it_changes(15);
}

#[test]
fn orders_of_seed_25_wake_the_cities_they_change() {
    wakes_what_it_changes(25);
}

/// Whatever changes a city at rest wakes it, not orders alone: every city left alone rests, in
/// each tick of a seed's run anew, and `resting-city-untouched` is looked at after each. What it
/// finds here is a rule of the tick that changes a city nobody is in.
fn rests_untouched_all_along(seed: u64) {
    let (mut world, terrain) = world::generated_world();
    let size = terrain.size;
    world.tick += DAY;
    let users: Vec<u64> = world.realms.iter().map(|r| r.user_id).collect();
    let mut draws = Draws::new(seed);
    let land = terrain.clone();
    let mut each = |world: &WorldState, at: u64| match at {
        0 => first_requests(world),
        _ => requests(&mut draws, world, &land, &users),
    };
    let mut rested = 0;
    let mut rest = |world: &mut WorldState| {
        rest_all(world, size);
        let reaches = Reaches::of(world, size);
        let stirred = stirred(world, &reaches).into_iter();
        let mut up: Vec<String> = stirred.map(|(id, _)| id).collect();
        up.extend(sent_away(world, &reaches));
        world.city_rests.retain(|id, _| !up.contains(id));
        world.rest_changes += 1;
        rested += world.city_rests.len();
    };
    let run = play(&mut world, terrain, seed, TICKS, &mut each, &mut rest);
    if let Err(f) = run {
        panic!("{f}");
    }
    eprintln!("seed {seed}: {rested} city-ticks at rest");
    assert!(rested > TICKS as usize, "{rested} city-ticks at rest are too few to find anything");
}

#[test]
fn cities_at_rest_are_untouched_under_the_orders_of_seed_7() {
    rests_untouched_all_along(7);
}

#[test]
fn cities_at_rest_are_untouched_under_the_orders_of_seed_10() {
    rests_untouched_all_along(10);
}
