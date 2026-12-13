use std::sync::Arc;

use csp_shared::balance::{CARAVAN_FOOD, FINE_STEPS};
use csp_shared::world::{CaravanStop, Good, Heading, Stock, TraderPlan, TraderStop};

use super::*;
use crate::caravans::{hq_end, place_caravans, post_end};
use crate::invariants::check_all;
use crate::queries::goods::units_that_fit;
use crate::queries::names::held_in;
use crate::queries::residents::is_armed;
use crate::tick::Scratch;
use crate::traders::tests::{fixture, Fixture};
use crate::walking::Walking;
use crate::world::step_world;

const WOOD: f64 = 300.0;

/// Stands convoy `c`, loaded with `WOOD`, at the empty warehouse of post `post_id` and plays one
/// tick. How many handfuls of its driver's it unloaded.
fn handfuls_in_a_tick(f: &mut Fixture, c: Convoy, post_id: &str) -> f64 {
    let world = &mut f.world;
    let w = post_end(world, post_id).warehouse.unwrap();
    let (x, y) = (world.buildings[w].x, world.buildings[w].y);
    world.buildings[w].stock = Some(Stock::new());
    let carriage = c.carriage_id(world);
    let k = world.carriages.iter_mut().find(|k| k.id == carriage).unwrap();
    (k.x, k.y) = (x, y);
    k.load = Stock::from([(Good::Food, CARAVAN_FOOD), (Good::Wood, WOOD)]);
    let horse = k.horse_id.clone();
    let h = world.horses.iter_mut().find(|h| Some(&h.id) == horse.as_ref()).unwrap();
    (h.x, h.y) = (x, y);
    let driver = c.driver_id(world).unwrap();
    for id in c.escort_ids(world).iter().chain([&driver]) {
        let i = resident_index(world, id).unwrap();
        (world.residents[i].x, world.residents[i].y) = (x, y);
    }
    let i = resident_index(world, &driver).unwrap();
    let handful = units_that_fit(&world.residents[i], Good::Wood, world.tick as f64);
    let mut walking = Walking::without_budget(Arc::new(f.terrain.clone()));
    step_world(world, &f.terrain, &mut Scratch::default(), Some(&mut walking), None);
    assert_eq!(check_all(world, &f.terrain), vec![]);
    held_in(world.buildings[w].stock.as_ref(), Good::Wood) / handful
}

#[test]
fn a_trader_unloads_a_handful_every_two_fine_steps() {
    let mut f = fixture();
    let post = f.posts[0].clone();
    let t = &mut f.world.traders[0];
    (t.post_id, t.heading, t.stop) = (post.clone(), Heading::Post, TraderStop::Warehouse);
    assert_eq!(handfuls_in_a_tick(&mut f, Convoy::Trader(0), &post), (FINE_STEPS / 2) as f64);
}

#[test]
fn a_caravan_unloads_a_handful_every_two_fine_steps() {
    let mut f = fixture();
    place_caravans(&mut f.world);
    let c = &mut f.world.caravans[0];
    (c.heading, c.stop) = (Heading::Post, CaravanStop::Warehouse);
    let post = c.post_id.clone();
    assert_eq!(handfuls_in_a_tick(&mut f, Convoy::Caravan(0), &post), (FINE_STEPS / 2) as f64);
}

#[test]
fn a_convoy_that_goes_on_moves_no_more_this_tick() {
    let mut f = fixture();
    let post = f.posts[0].clone();
    let t = &mut f.world.traders[0];
    (t.post_id, t.heading, t.stop) = (post.clone(), Heading::Post, TraderStop::Warehouse);
    let driver = t.driver_id.clone().unwrap();
    // Not at the stop: what it does next is drive there, which is no handful.
    let mut drivers = vec![driver.clone()];
    assert!(load_on(&mut f.world, &mut drivers, f.terrain.size).is_empty());
    assert!(drivers.is_empty());
}

/// Whether everyone of convoy `c`'s escort is armed.
fn escort_armed(world: &WorldState, c: Convoy) -> bool {
    c.escort_ids(world)
        .iter()
        .all(|id| is_armed(&world.residents[resident_index(world, id).unwrap()]))
}

/// Takes what the first of convoy `c`'s escort carries and stands them 10 tiles off, so they have
/// to walk to the warehouse for a new weapon.
fn disarm_one(world: &mut WorldState, c: Convoy) {
    let i = resident_index(world, &c.escort_ids(world)[0]).unwrap();
    let r = &mut world.residents[i];
    r.x += 10.0;
    r.carried = Stock::from([(Good::Food, 2.0)]);
    r.order = None;
}

/// Convoy `c`, its escort armed, stands at the HQ's goods warehouse with one Wood left to load.
/// Plays the tick that loads it, then disarms one of its escort: it must stand there until they
/// are armed again, and only then leave.
fn waits_for_its_escort_after_the_last_handful(f: &mut Fixture, c: Convoy) {
    let world = &mut f.world;
    let w = hq_end(world).warehouse.unwrap();
    let at = (world.buildings[w].x, world.buildings[w].y);
    let carriage = c.carriage_id(world);
    let ki = world.carriages.iter().position(|k| k.id == carriage).unwrap();
    assert_eq!((world.carriages[ki].x, world.carriages[ki].y), at);
    world.carriages[ki].load = Stock::from([(Good::Food, CARAVAN_FOOD)]);
    world.buildings[w].stock = Some(Stock::from([(Good::Wood, 1.0), (Good::Spear, 50.0)]));
    for id in c.escort_ids(world) {
        let i = resident_index(world, &id).unwrap();
        world.residents[i].carried = Stock::from([(Good::Food, 2.0), (Good::Spear, 1.0)]);
        (world.residents[i].x, world.residents[i].y) = at;
    }
    let mut walking = Walking::without_budget(Arc::new(f.terrain.clone()));
    let mut scratch = Scratch::default();
    let mut tick = |world: &mut WorldState| {
        step_world(world, &f.terrain, &mut scratch, Some(&mut walking), None);
    };
    tick(world);
    let load = &world.carriages[ki].load;
    assert_eq!(load.get(&Good::Wood).copied(), Some(1.0), "the last handful is on");
    disarm_one(world, c);
    let mut waited = 0;
    loop {
        tick(world);
        let k = &world.carriages[ki];
        if escort_armed(world, c) {
            break;
        }
        assert_eq!((k.x, k.y), at, "left without its escort");
        waited += 1;
        assert!(waited < 100, "never armed");
    }
    assert!(waited > 1);
    for _ in 0..100 {
        tick(world);
    }
    assert!((world.carriages[ki].x, world.carriages[ki].y) != at, "never left");
}

#[test]
fn a_caravan_waits_for_its_escort_to_arm_after_the_last_handful() {
    let mut f = fixture();
    place_caravans(&mut f.world);
    f.world.traders.clear();
    let c = &mut f.world.caravans[0];
    (c.heading, c.stop) = (Heading::Hq, CaravanStop::Warehouse);
    c.to_load = Some(Stock::from([(Good::Wood, 1.0)]));
    waits_for_its_escort_after_the_last_handful(&mut f, Convoy::Caravan(0));
}

#[test]
fn a_trader_waits_for_its_escort_to_arm_after_the_last_handful() {
    let mut f = fixture();
    let t = &mut f.world.traders[0];
    (t.heading, t.stop) = (Heading::Hq, TraderStop::Warehouse);
    t.plan = Some(TraderPlan { leave: Stock::new(), take: Stock::from([(Good::Wood, 1.0)]) });
    waits_for_its_escort_after_the_last_handful(&mut f, Convoy::Trader(0));
}

#[test]
fn nobody_loads_on_while_the_escort_arms() {
    let mut f = fixture();
    place_caravans(&mut f.world);
    let c = &mut f.world.caravans[0];
    (c.heading, c.stop) = (Heading::Hq, CaravanStop::Warehouse);
    c.to_load = Some(Stock::from([(Good::Wood, 1.0)]));
    let w = hq_end(&f.world).warehouse.unwrap();
    f.world.buildings[w].stock = Some(Stock::from([(Good::Wood, 1.0), (Good::Spear, 50.0)]));
    disarm_one(&mut f.world, Convoy::Caravan(0));
    let mut walking = Walking::without_budget(Arc::new(f.terrain.clone()));
    step_world(&mut f.world, &f.terrain, &mut Scratch::default(), Some(&mut walking), None);
    assert!(f.world.caravans[0].to_load.is_some(), "its load is still to come");
    assert_eq!(f.world.caravans[0].heading, Heading::Hq);
}
