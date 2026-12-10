use std::sync::Arc;

use csp_shared::balance::{CARAVAN_FOOD, FINE_STEPS};
use csp_shared::world::{CaravanStop, Good, Heading, Stock, TraderStop};

use super::*;
use crate::caravans::{place_caravans, post_end};
use crate::invariants::check_all;
use crate::queries::goods::units_that_fit;
use crate::queries::names::held_in;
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
