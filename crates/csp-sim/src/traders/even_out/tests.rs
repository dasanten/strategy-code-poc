//! Tests of evening out a trader's load.

use csp_shared::balance::{CARAVAN_FOOD, CARRIAGE_CAPACITY};

use super::*;

fn stock(pairs: &[(Good, f64)]) -> Stock {
    pairs.iter().copied().collect()
}

#[test]
fn leaves_half_of_what_the_load_has_more_of_and_takes_half_of_what_it_has_less_of() {
    let plan = even_out_load(
        &stock(&[
            (Good::Wood, 100.0),
            (Good::Iron, 2.0),
            (Good::Coins, 2_000.0),
            (Good::Spear, 11.0),
        ]),
        &stock(&[(Good::Iron, 30.0), (Good::Stone, 20.0), (Good::Coins, 400.0)]),
        0.0,
        CARRIAGE_CAPACITY,
        0.0,
    );
    let sorted = |s: &Stock| {
        let mut v: Vec<(Good, f64)> = s.iter().map(|(&g, &n)| (g, n)).collect();
        v.sort_by_key(|(g, _)| good_name_of(*g));
        v
    };
    assert_eq!(sorted(&plan.leave), sorted(&stock(&[(Good::Iron, 14.0), (Good::Stone, 10.0)])));
    assert_eq!(
        sorted(&plan.take),
        sorted(&stock(&[(Good::Wood, 50.0), (Good::Coins, 800.0), (Good::Spear, 5.0)]))
    );
}

fn good_name_of(g: Good) -> &'static str {
    crate::queries::names::good_name(g)
}

pub(crate) fn plan_eq(plan: &TraderPlan, leave: &[(Good, f64)], take: &[(Good, f64)]) {
    let as_set = |s: &Stock| {
        let mut v: Vec<(&'static str, f64)> =
            s.iter().map(|(&g, &n)| (good_name_of(g), n)).collect();
        v.sort_by(|a, b| a.0.cmp(b.0));
        v
    };
    assert_eq!(as_set(&plan.leave), as_set(&stock(leave)), "leave");
    assert_eq!(as_set(&plan.take), as_set(&stock(take)), "take");
}

#[test]
fn evens_out_food_like_any_good_but_keeps_the_food_the_crew_keep_on_board() {
    let food = |n: f64| stock(&[(Good::Food, n)]);
    plan_eq(
        &even_out_load(&food(60.0), &food(72.0), 72.0, CARRIAGE_CAPACITY, 0.0),
        &[],
        &[(Good::Food, 30.0)],
    );
    plan_eq(
        &even_out_load(&food(10.0), &food(102.0), 72.0, CARRIAGE_CAPACITY, 0.0),
        &[(Good::Food, 10.0)],
        &[],
    );
    // Short of its own Food it leaves none, and takes as if it had no load of it.
    plan_eq(
        &even_out_load(&food(10.0), &food(40.0), 72.0, CARRIAGE_CAPACITY, 0.0),
        &[],
        &[(Good::Food, 5.0)],
    );
}

#[test]
fn makes_room_for_food_and_coins_on_a_carriage_full_of_goods_the_place_has_as_much_of() {
    let there = stock(&[
        (Good::Wood, 200.0),
        (Good::Stone, 200.0),
        (Good::Food, 300.0),
        (Good::Coins, 5_000.0),
    ]);
    let load = stock(&[(Good::Wood, 200.0), (Good::Stone, 200.0), (Good::Food, CARAVAN_FOOD)]);
    let TraderPlan { leave, take } =
        even_out_load(&there, &load, CARAVAN_FOOD, CARRIAGE_CAPACITY, 0.0);
    assert!(held(&take, Good::Food) > 50.0);
    assert!(held(&take, Good::Coins) > 1_000.0);
    assert_eq!(held(&leave, Good::Wood), held(&leave, Good::Stone));
    assert!(held(&leave, Good::Wood) > 0.0);
    let after = 400.0 - held(&leave, Good::Wood) - held(&leave, Good::Stone)
        + held(&take, Good::Food)
        + held(&take, Good::Coins) * 0.02
        + CARAVAN_FOOD;
    assert!(after <= CARRIAGE_CAPACITY && after > CARRIAGE_CAPACITY - 10.0, "{after}");
}

#[test]
fn takes_only_what_the_carriage_holds_cutting_every_good_by_the_same_share() {
    let there = stock(&[(Good::Wood, 2_000.0), (Good::Stone, 2_000.0), (Good::Spear, 400.0)]);
    let load = stock(&[(Good::Food, CARAVAN_FOOD)]);
    let TraderPlan { take, .. } =
        even_out_load(&there, &load, CARAVAN_FOOD, CARRIAGE_CAPACITY, 0.0);
    let weight = stock_weight(&take) + CARAVAN_FOOD;
    assert!(weight <= CARRIAGE_CAPACITY && weight > CARRIAGE_CAPACITY - 10.0, "{weight}");
    assert_eq!(held(&take, Good::Wood), held(&take, Good::Stone));
    assert!(held(&take, Good::Spear) > 0.0);
}

#[test]
fn counts_on_the_room_what_it_leaves_there() {
    let plan = even_out_load(
        &stock(&[(Good::Stone, 100.0)]),
        &stock(&[(Good::Wood, 400.0)]),
        0.0,
        400.0,
        0.0,
    );
    plan_eq(&plan, &[(Good::Wood, 200.0)], &[(Good::Stone, 50.0)]);
}

#[test]
fn leaves_what_is_over_with_a_load_more_than_its_horse_can_pull() {
    let TraderPlan { leave, take } = even_out_load(
        &stock(&[(Good::Wood, 100.0)]),
        &stock(&[(Good::Stone, 500.0)]),
        0.0,
        100.0,
        0.0,
    );
    assert!(500.0 - held(&leave, Good::Stone) + held(&take, Good::Wood) <= 100.0);
    assert!(held(&take, Good::Wood) > 0.0);
}

#[test]
fn takes_nothing_with_no_room_beside_the_food_the_crew_keep_on_board() {
    let plan = even_out_load(
        &stock(&[(Good::Wood, 100.0)]),
        &stock(&[(Good::Food, 100.0)]),
        100.0,
        100.0,
        0.0,
    );
    plan_eq(&plan, &[], &[]);
}

#[test]
fn leaves_half_of_the_books_it_was_sold_takes_none_and_counts_the_rest_as_weight() {
    use crate::research::books::book;
    use csp_shared::world::Topic;
    let (mining, forestry) = (book(Topic::Mining, 1), book(Topic::Forestry, 2));
    let plan = even_out_load(
        &stock(&[(Good::Wood, 1_000.0), (book(Topic::Smelting, 1), 5.0)]),
        &stock(&[(mining, 4.0), (forestry, 10.0)]),
        0.0,
        100.0,
        0.0,
    );
    let left = held(&plan.leave, mining);
    assert!(left >= 2.0, "{left}");
    assert!(plan.leave.keys().all(|&g| g == mining) && plan.take.keys().all(|&g| g == Good::Wood));
    let mut after = stock(&[(mining, 4.0 - left), (forestry, 10.0)]);
    after.insert(Good::Wood, held(&plan.take, Good::Wood));
    assert!(held(&after, Good::Wood) > 0.0 && stock_weight(&after) <= 100.0);
}
