//! Trade Org warehouse queries, read only (`CONTEXT.md`: Warehouse, Stock floor, Warehouse prices).

use csp_shared::balance::{
    BUY_SHARE, HQ_FLOOR_FACTOR, HQ_FOOD_FLOOR_FACTOR, NPC_TRADER_REACH, PRICE_ELASTICITY,
    PRICE_RANGE, PRICE_REFERENCE_FLOORS,
};
use csp_shared::terrain::wrap_distance;
use csp_shared::world::warehouse::ShownWarehousePrice;
use csp_shared::world::PricedGood;
use csp_shared::world::{Building, BuildingKind, Good, Stock, TradeOrgCity, WorldState};
use ts_rs::TS;

use super::city::town_hall_of;
use super::js_round;
use super::names::{held_in, ALL_GOODS, PRICED_GOODS};
use super::trade_org::in_inner_ring_around;
use crate::research::books::unlocking_books;
use crate::world_index::{buildings_of_kinds, city_by_id, city_index};

/// Where the HQ's coin warehouse stands from its town hall, north-west tile from north-west tile
/// (`HQ_COIN_WAREHOUSE`).
pub const HQ_COIN_WAREHOUSE: (f64, f64) = (4.0, -4.0);

/// The goods caravans even out between the Trade Org's warehouses (`CARRIED`): not Food, which
/// lives in the storages, nor coins; and its Books, which a post gets no other way (T135.8).
pub fn caravan_goods() -> Vec<Good> {
    let plain = ALL_GOODS.into_iter().filter(|g| *g != Good::Food && *g != Good::Coins);
    plain.chain(unlocking_books()).collect()
}

/// The goods a finished Trade Org warehouse keeps (`warehouseKeeps`): a post's every good, the
/// HQ's coin warehouse its coins and its other warehouse every other good; none otherwise.
pub fn warehouse_keeps(world: &WorldState, b: &Building) -> Vec<Good> {
    if b.kind != BuildingKind::Warehouse || b.site.is_some() {
        return Vec::new();
    }
    let Some(city_id) = b.city_id.as_deref() else {
        return Vec::new();
    };
    let city = city_by_id(world, city_id);
    match city.and_then(|c| c.trade_org) {
        Some(TradeOrgCity::Post) => ALL_GOODS.iter().copied().chain(unlocking_books()).collect(),
        Some(TradeOrgCity::Hq) => {
            let Some(hall) = town_hall_of(world, city.expect("an HQ")) else {
                return Vec::new();
            };
            let coins = b.x == hall.x + HQ_COIN_WAREHOUSE.0 && b.y == hall.y + HQ_COIN_WAREHOUSE.1;
            if coins {
                vec![Good::Coins]
            } else {
                PRICED_GOODS.iter().copied().chain(unlocking_books()).collect()
            }
        }
        None => Vec::new(),
    }
}

/// A warehouse's stock floor (`stockFloor`): `WAREHOUSE_FLOOR` of every good it keeps, more at
/// the HQ; empty for any building that is not a Trade Org warehouse.
pub fn stock_floor(world: &WorldState, b: &Building) -> Stock {
    let keeps = warehouse_keeps(world, b);
    let city = b.city_id.as_deref().and_then(|id| city_index(world, id));
    let hq = city.is_some_and(|i| world.cities[i].trade_org == Some(TradeOrgCity::Hq));
    let factor = |g: Good| {
        if !hq {
            1.0
        } else if g == Good::Food {
            HQ_FOOD_FLOOR_FACTOR
        } else {
            HQ_FLOOR_FACTOR
        }
    };
    // A good with no floor (the steel weapons and armour, T101.5) is not traded at a warehouse yet.
    keeps
        .into_iter()
        .map(|g| (g, g.spec().warehouse_floor * factor(g)))
        .filter(|(_, floor)| *floor > 0.0)
        .collect()
}

/// What a warehouse pays for (`buy`) and asks for (`sell`) one unit of a good (`Price`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Price {
    pub buy: f64,
    pub sell: f64,
}

/// The price of a good with none (`has_price`), Coins:
/// nothing paid for it and never sold, so whoever weighs a trade by price takes none of it.
pub const NO_PRICE: Price = Price { buy: 0.0, sell: f64::INFINITY };

/// Whether a good has a price (`Good::base_price`): every good but Coins, Books too (T135.8). Coins
/// are what prices are paid in.
pub fn has_price(good: Good) -> bool {
    good.base_price().is_some()
}

/// A warehouse's price for one good from its stock and floor (`priceFor`): the base price at
/// `PRICE_REFERENCE_FLOORS` floors of stock, within `PRICE_RANGE`; it buys at `BUY_SHARE` of
/// that, at least a coin lower. Whole coins.
/// For a good with no price (`has_price`) it is `NO_PRICE`.
pub fn price_for(good: Good, stock: f64, floor: f64) -> Price {
    let Some(base) = good.base_price() else { return NO_PRICE };
    let reference = 1f64.max(floor * PRICE_REFERENCE_FLOORS);
    let factor = PRICE_RANGE
        .max
        .min(PRICE_RANGE.min.max((reference / 1f64.max(stock)).powf(PRICE_ELASTICITY)));
    let sell = 2f64.max(js_round(base * factor));
    let buy = 1f64.max((sell - 1.0).min((sell * BUY_SHARE).floor()));
    Price { buy, sell }
}

/// One line of a warehouse's prices (`WarehousePrice`): the good, how much it holds, its price.
#[derive(Debug, Clone, PartialEq, TS)]
#[ts(rename_all = "camelCase")]
pub struct WarehousePrice {
    #[ts(as = "PricedGood")]
    pub good: Good,
    pub stock: f64,
    pub buy: f64,
    pub sell: f64,
}

impl WarehousePrice {
    /// The line as a side sees it (`Shown<WarehousePrice>`): what is held only when it sees inside.
    pub fn shown(&self, inside: bool) -> ShownWarehousePrice {
        ShownWarehousePrice {
            good: self.good,
            buy: self.buy,
            sell: self.sell,
            stock: inside.then_some(self.stock),
        }
    }
}

/// A Trade Org warehouse's prices (`warehousePrices`): every good it keeps but coins, from its
/// own stock; empty for any other building and for the HQ's coin warehouse.
pub fn warehouse_prices(world: &WorldState, b: &Building) -> Vec<WarehousePrice> {
    let floor = stock_floor(world, b);
    PRICED_GOODS
        .iter()
        .chain(floor.keys().filter(|g| g.book().is_some()))
        .filter_map(|&good| {
            let f = *floor.get(&good)?;
            let stock = held_in(b.stock.as_ref(), good);
            let p = price_for(good, stock, f);
            Some(WarehousePrice { good, stock, buy: p.buy, sell: p.sell })
        })
        .collect()
}

/// Where a Trade Org warehouse's coins are when someone trades there (`tradeCoinWarehouse`): a
/// post's own warehouse, at the HQ its coin warehouse; none for a building that prices nothing or
/// when the coin warehouse is gone.
pub fn trade_coin_warehouse<'w>(
    world: &'w WorldState,
    warehouse: &'w Building,
) -> Option<&'w Building> {
    let keeps = warehouse_keeps(world, warehouse);
    if !keeps.iter().any(|g| *g != Good::Coins) {
        return None;
    }
    if keeps.contains(&Good::Coins) {
        return Some(warehouse);
    }
    buildings_of_kinds(world, &[BuildingKind::Warehouse]).map(|(_, b)| b).find(|b| {
        b.city_id == warehouse.city_id && warehouse_keeps(world, b).contains(&Good::Coins)
    })
}

/// Whether a building of the HQ's stands inside its inner ring, which keeps everyone out: its
/// warehouses there are no place to trade in person (`CONTEXT.md`: Trade Org HQ).
pub fn in_hqs_inner_ring(world: &WorldState, b: &Building, size: i32) -> bool {
    let city = b.city_id.as_deref().and_then(|id| city_by_id(world, id));
    city.filter(|c| c.trade_org == Some(TradeOrgCity::Hq))
        .and_then(|hq| town_hall_of(world, hq))
        .is_some_and(|hall| in_inner_ring_around(hall, (b.x, b.y), size))
}

/// How far from `home` a warehouse lies that an NPC city's trader can go to (`CONTEXT.md`: NPC
/// trader): a finished one within `NPC_TRADER_REACH`, not in the HQ's inner ring. None for any
/// other.
pub fn in_traders_reach(
    world: &WorldState,
    home: (i32, i32),
    warehouse: &Building,
    size: i32,
) -> Option<f64> {
    let d = wrap_distance(size, home, (warehouse.x as i32, warehouse.y as i32));
    (d <= NPC_TRADER_REACH
        && warehouse.site.is_none()
        && !in_hqs_inner_ring(world, warehouse, size))
    .then_some(d)
}

/// The nearest Trade Org warehouse in an NPC city's trader's reach of `home` (`in_traders_reach`)
/// that prices `good` and has its coins at hand (`nearestWarehouse`).
pub fn nearest_pricing(
    world: &WorldState,
    home: (i32, i32),
    good: Good,
    size: i32,
) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, b) in buildings_of_kinds(world, &[BuildingKind::Warehouse]) {
        let Some(d) = in_traders_reach(world, home, b, size) else { continue };
        if best.is_none_or(|bb| d < bb.1)
            && stock_floor(world, b).contains_key(&good)
            && trade_coin_warehouse(world, b).is_some()
        {
            best = Some((i, d));
        }
    }
    best.map(|b| b.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_rise_as_stock_falls_and_buy_below_sell() {
        let low = price_for(Good::Wood, 10.0, 100.0);
        let high = price_for(Good::Wood, 1000.0, 100.0);
        assert!(low.sell > high.sell);
        for p in [low, high] {
            assert!(p.buy < p.sell && p.buy >= 1.0 && p.sell >= 2.0);
            assert_eq!(p.sell.fract(), 0.0);
        }
    }
}
