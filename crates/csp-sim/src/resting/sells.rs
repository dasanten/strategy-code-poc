//! What an NPC city would send a trader with, asked of a resting city (`resting::asks`).

use csp_shared::goods::WEAPONS;
use csp_shared::terrain::wrap_distance;
use csp_shared::world::{City, Good, WorldState};

use crate::npc_behaviour::npc_home;
use crate::npc_trader::trader_load;
use crate::queries::names::{good_name, held, PRICED_GOODS};
use crate::queries::npc_trade::{npc_city_stock, npc_reserve};
use crate::queries::residents::carry_capacity;
use crate::queries::warehouse::nearest_pricing;

/// The goods a city holds enough of past its reserve for a load to a warehouse that buys them
/// (`plan_trader`), by what the strongest of its `adults` carries: what it would send a trader with.
pub fn could_sell(world: &WorldState, city: &City, adults: &[usize], size: i32) -> Vec<Good> {
    let tick = world.tick as f64;
    let strongest = adults.iter().copied().max_by(|&a, &b| {
        let carries = |i: usize| carry_capacity(&world.residents[i], tick);
        carries(a).total_cmp(&carries(b))
    });
    let (Some(r), Some(home)) = (strongest, npc_home(world, &city.id)) else { return Vec::new() };
    if city.trade_org.is_some() {
        return Vec::new();
    }
    let (stock, reserve) = (npc_city_stock(world, city), npc_reserve(world, city));
    let home_at = (home.x as i32, home.y as i32);
    let sells = |good: &Good| {
        let surplus = held(&stock, *good) - held(&reserve, *good);
        if WEAPONS.contains(&good_name(*good)) || surplus < 1.0 {
            return false;
        }
        nearest_pricing(world, home_at, *good, size).is_some_and(|w| {
            let wb = &world.buildings[w];
            let tiles = wrap_distance(size, home_at, (wb.x as i32, wb.y as i32));
            let units = trader_load(world, r, *good, tiles);
            units >= 1.0 && surplus >= units
        })
    };
    PRICED_GOODS.into_iter().filter(sells).collect()
}
