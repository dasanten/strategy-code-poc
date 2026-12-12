//! Tests of a convoy's crew walking on when its horse is Down (`CONTEXT.md`: Crew walks on, #1896).

use std::collections::HashSet;
use std::sync::Arc;

use csp_shared::balance::{CARAVAN_SPREAD, MAX_HUNGER};
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{Good, GoodsSpot, PickUpOrder, ResidentOrder, Stock, WorldState};

use super::{crews_walk_on_sound, stranded, walk_reach};
use crate::caravans::{post_end, step_caravans};
use crate::horses::HORSE_DOWN_TICKS;
use crate::invariants::check_all;
use crate::queries::city_area::in_city_area;
use crate::queries::goods::carried_food;
use crate::tick::Scratch;
use crate::traders::step_traders;
use crate::traders::tests::{carriage_of, crew_of, fixture, put, Fixture};
use crate::walking::Walking;
use crate::world::step_world;

/// Lays the hitched horse of carriage `ki` Down, as one whose meter and health ran out.
fn lay_down(world: &mut WorldState, ki: usize) {
    let id = world.carriages[ki].horse_id.clone().expect("a hitched horse");
    let until = world.tick as f64 + HORSE_DOWN_TICKS;
    let h = world.horses.iter_mut().find(|h| h.id == id).expect("the horse");
    (h.health, h.hunger, h.down_until) = (0.0, 0.0, Some(until));
}

/// Trader 0 out on the land at (`x`, 128), its horse Down with an empty load, as trader5976's on
/// its long first leg (#1884), its crew with no Food on them and `meter` of their hunger meter
/// left. The post at (220, 128) is the nearest place of the Trade Organization, with Food in its
/// storage.
fn stranded_trader(x: f64, meter: f64) -> Fixture {
    let mut f = fixture();
    put(&mut f.world, 0, x, 128.0);
    let ki = carriage_of(&f.world, 0);
    f.world.carriages[ki].load = Stock::new();
    lay_down(&mut f.world, ki);
    for ri in crew_of(&f.world, 0) {
        let r = &mut f.world.residents[ri];
        r.carried.shift_remove(&Good::Food);
        r.hunger = meter * MAX_HUNGER;
    }
    let storage = post_end(&f.world, &f.posts[0]).storage.expect("the post's storage");
    f.world.buildings[storage].stock = Some(Stock::from([(Good::Food, 200.0)]));
    f
}

#[test]
fn a_trader_crew_whose_horse_is_down_walks_to_the_post_and_brings_food_back_so_nobody_starves() {
    // 150 tiles from the post, about 0.8 of a game day's walk; their meters hold 1.8 days.
    let Fixture { mut world, terrain, posts, .. } = stranded_trader(370.0, 0.6);
    let ki = carriage_of(&world, 0);
    assert!(stranded(&world, ki));
    let crew: Vec<String> =
        crew_of(&world, 0).iter().map(|&ri| world.residents[ri].id.clone()).collect();
    let mut been = HashSet::new();
    let done = |w: &WorldState| !stranded(w, carriage_of(w, 0));
    let mut walking = Walking::without_budget(Arc::new(terrain.clone()));
    let mut scratch = Scratch::default();
    let mut ticks = 0;
    while !done(&world) && ticks < 2 * TICKS_PER_GAME_DAY as usize {
        step_world(&mut world, &terrain, &mut scratch, Some(&mut walking), None);
        for r in world.residents.iter().filter(|r| crew.contains(&r.id)) {
            if in_city_area(&world, &posts[0], r.x, r.y, terrain.size) {
                been.insert(r.id.clone());
            }
        }
        ticks += 1;
    }
    assert!(done(&world), "the horse is still Down after {ticks} ticks");
    assert_eq!(been.len(), crew.len(), "only {been:?} of {crew:?} reached the post");
    for id in &crew {
        let r = world.residents.iter().find(|r| &r.id == id).expect("alive");
        assert!(r.down_until.is_none(), "{id} is Down");
    }
    let ki = carriage_of(&world, 0);
    assert!(world.carriages[ki].horse_id.is_some(), "the horse lives");
    assert_eq!(check_all(&world, &terrain), vec![]);
}

#[test]
fn a_crew_with_no_post_they_can_walk_to_stays_by_the_carriage() {
    // The same 150 tiles, but their meters hold only a tenth of a game day's walk.
    let Fixture { mut world, terrain, .. } = stranded_trader(370.0, 0.1);
    let ki = carriage_of(&world, 0);
    for &ri in &crew_of(&world, 0) {
        assert!(walk_reach(&world.residents[ri]) < 150.0);
    }
    for _ in 0..50 {
        step_traders(&mut world, terrain.size, None);
        for &ri in &crew_of(&world, 0) {
            let r = &world.residents[ri];
            assert!(
                !matches!(r.order, Some(ResidentOrder::WalkTo(_) | ResidentOrder::PickUp(_))),
                "{} goes off: {:?}",
                r.id,
                r.order
            );
            let k = &world.carriages[ki];
            assert!((r.x - k.x).abs() <= CARAVAN_SPREAD && (r.y - k.y).abs() <= CARAVAN_SPREAD);
        }
    }
    assert!(stranded(&world, ki));
}

#[test]
fn a_crew_whose_horse_is_up_or_has_food_on_board_stays_with_the_carriage() {
    let Fixture { mut world, terrain, .. } = stranded_trader(370.0, 0.6);
    let ki = carriage_of(&world, 0);
    world.carriages[ki].load = Stock::from([(Good::Food, 1.0)]);
    assert!(!stranded(&world, ki), "with Food on board the horse eats and gets up");
    step_traders(&mut world, terrain.size, None);
    for ri in crew_of(&world, 0) {
        assert!(!matches!(world.residents[ri].order, Some(ResidentOrder::WalkTo(_))));
    }
}

#[test]
fn a_caravan_crew_walks_on_too() {
    let Fixture { mut world, terrain, posts, .. } = stranded_trader(370.0, 0.6);
    crate::caravans::place_caravans(&mut world);
    let ci = world.caravans.iter().position(|c| c.post_id == posts[0]).expect("its caravan");
    let kid = world.caravans[ci].carriage_id.clone();
    let ki = world.carriages.iter().position(|k| k.id == kid).unwrap();
    let (x, y) = (370.0, 300.0);
    world.carriages[ki].x = x;
    world.carriages[ki].y = y;
    world.carriages[ki].load = Stock::new();
    lay_down(&mut world, ki);
    let driver = world.caravans[ci].driver_id.clone().expect("a driver");
    let di = world.residents.iter().position(|r| r.id == driver).unwrap();
    let r = &mut world.residents[di];
    (r.x, r.y, r.order, r.hunger) = (x, y, None, 0.6 * MAX_HUNGER);
    r.carried.shift_remove(&Good::Food);
    step_caravans(&mut world, terrain.size);
    let Some(ResidentOrder::WalkTo(o)) = &world.residents[di].order else {
        panic!("the driver stays: {:?}", world.residents[di].order)
    };
    let to = world.buildings.iter().find(|b| b.x == o.target.x && b.y == o.target.y);
    let city = to.and_then(|b| b.city_id.clone()).expect("a building");
    assert!(world.cities.iter().any(|c| c.id == city && c.trade_org.is_some()), "{city}");
}

#[test]
fn the_food_brought_back_goes_on_board_but_their_own() {
    let Fixture { mut world, terrain, .. } = stranded_trader(370.0, 0.6);
    let ki = carriage_of(&world, 0);
    let ri = crew_of(&world, 0)[0];
    world.residents[ri].carried.insert(Good::Food, 9.0);
    super::crew_walks_on(&mut world, crate::caravans::Convoy::Trader(0), ki, terrain.size);
    let Some(ResidentOrder::Drop(o)) = &world.residents[ri].order else {
        panic!("{:?}", world.residents[ri].order)
    };
    assert_eq!(o.goods, Stock::from([(Good::Food, 7.0)]));
    assert_eq!(o.to, GoodsSpot::Carriage { carriage_id: world.carriages[ki].id.clone() });
    assert_eq!(carried_food(&world.residents[ri]), 9.0);
}

#[test]
fn the_invariant_finds_a_stranded_crew_taking_food_from_someone_elses_storage() {
    let Fixture { mut world, .. } = stranded_trader(370.0, 0.6);
    assert_eq!(crews_walk_on_sound(&world), vec![]);
    let ri = crew_of(&world, 0)[0];
    world.residents[ri].order = Some(ResidentOrder::PickUp(PickUpOrder {
        from: GoodsSpot::Storage { storage_id: "somebody-elses".into() },
        goods: Stock::from([(Good::Food, 3.0)]),
    }));
    let found = crews_walk_on_sound(&world);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].message.contains("takes Food from somebody-elses"), "{}", found[0].message);
}
