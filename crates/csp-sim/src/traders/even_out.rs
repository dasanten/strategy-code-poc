//! How a wandering trader evens out its load with a warehouse (`CONTEXT.md`: Wandering trader).

use csp_shared::world::{Good, Stock, TraderPlan};

use crate::queries::names::{held, ALL_GOODS};
use crate::queries::residents::stock_weight;
use crate::research::books::unlocking_books;

/// What evens out a trader's load with a warehouse holding `there` (`evenOutLoad`, `CONTEXT.md`:
/// Wandering trader), every good including Food and Coins: of each it means to carry on half way
/// between its load and the warehouse, leaving what it has over that and taking what it has under.
/// When the carriage can't hold all that (`capacity`), each good's half way is cut by the same
/// share, so every good travels. The Food the crew keep on board (`keep_food`) is not load, but it
/// takes up room. So does the Food it wants before it leaves the HQ or a post (`food_to_hold`: what
/// the way to its next stop eats), of which it
/// takes what it lacks, as far as the warehouse has it. Of the Books it was sold it leaves those a
/// warehouse keeps (`unlocking_books`) the same way, but takes none on; any other stays on board
/// and takes up room.
pub fn even_out_load(
    there: &Stock,
    load: &Stock,
    keep_food: f64,
    capacity: f64,
    food_to_hold: f64,
) -> TraderPlan {
    let carried = |g: Good| 0f64.max(held(load, g) - if g == Good::Food { keep_food } else { 0.0 });
    let books: Vec<Good> = load.keys().copied().filter(|g| g.book().is_some()).collect();
    let (to_even, stays): (Vec<Good>, Vec<Good>) =
        books.into_iter().partition(|&b| unlocking_books().any(|u| u == b));
    let mut half_way = Stock::new();
    for g in ALL_GOODS.into_iter().chain(to_even.iter().copied()) {
        half_way.insert(g, 0f64.max((carried(g) + held(there, g)) / 2.0));
    }
    let on_board = held(load, Good::Food);
    let kept = on_board.min(keep_food).max(food_to_hold);
    let mut on_top: Stock = stays.iter().map(|&b| (b, held(load, b))).collect();
    on_top.insert(Good::Food, kept);
    let room = 0f64.max(capacity - stock_weight(&on_top));
    let share = 1f64.min(room / stock_weight(&half_way).max(1e-9));
    let mut leave = Stock::new();
    let mut takes = Stock::new();
    for g in ALL_GOODS.into_iter().chain(to_even) {
        let aim = held(&half_way, g) * share;
        // Rounded so that what it ends up with fits, when it was cut to fit.
        let over = carried(g) - aim;
        let more = if share < 1.0 { (over - 1e-9).ceil() } else { (over + 1e-9).floor() };
        let less = (aim - carried(g) + 1e-9).floor();
        if more > 0.0 {
            leave.insert(g, more);
        } else if less > 0.0 && g.book().is_none() {
            takes.insert(g, less);
        }
    }
    let lacking = (food_to_hold - on_board).min(held(there, Good::Food)).floor();
    if lacking > held(&takes, Good::Food) {
        takes.insert(Good::Food, lacking);
        leave.shift_remove(&Good::Food);
    }
    TraderPlan { leave, take: takes }
}

#[cfg(test)]
pub(crate) mod tests;
