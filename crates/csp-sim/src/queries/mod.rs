//! Read-only world queries that sight calls (ADR 0002: the game API orders, scripts and the UI
//! share), ported from the TypeScript with their rules unchanged (ADR 0030). Nothing here changes
//! the world. Each function keeps its TypeScript name in Rust spelling, so the rule tickets find
//! them here instead of porting them again.
//!
//! Where the TypeScript leaves a map size out (`covers(b, x, y)`, `isAt(p, b)`), it is
//! `MAP_SIZE`; these do the same, which only matters for a footprint across a smaller map's join.

pub mod alliance;
pub mod alliance_rules;
pub mod army;
pub mod balance;
pub mod breeding;
pub mod building;
pub mod building_info;
pub mod carriages;
pub mod city;
pub mod city_area;
pub mod combat;
pub mod command;
pub mod contract;
pub mod crew;
pub mod demand;
pub mod direct_offer;
pub mod driving;
pub mod estimates;
pub mod first_hour;
pub mod goods;
pub mod guard;
pub mod horse_market;
pub mod horses;
pub mod leader;
pub mod names;
pub mod npc_gates;
pub mod npc_idle;
pub mod npc_trade;
pub mod offers;
pub mod pace;
pub mod people;
pub mod persuasion;
pub mod player_land;
pub mod reach;
pub mod region_map;
pub mod residents;
pub mod riding;
pub mod standing;
pub mod territory;
pub mod trade_org;
pub mod trade_quotes;
pub mod trader_trade;
pub mod transfer;
pub mod vessels;
pub mod walls;
pub mod warehouse;
pub mod warehouse_trade;
mod workers;

/// `Math.round`: halves round up, toward +âˆž (`Math.round(-2.5)` is -2), unlike `f64::round`.
pub fn js_round(x: f64) -> f64 {
    let floor = x.floor();
    if x - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

#[cfg(test)]
mod tests {
    use super::js_round;

    #[test]
    fn rounds_halves_up_as_javascript_does() {
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(-2.5), -2.0);
        assert_eq!(js_round(-2.6), -3.0);
        assert_eq!(js_round(0.49999999999999994), 0.0);
        assert_eq!(js_round(7.0), 7.0);
    }
}
