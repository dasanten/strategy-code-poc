//! Caravans and wandering traders load and unload by hand in every fine step of a tick (ADR 0049,
//! #1824), as haulers do (`fine_steps::haul_on`): a load takes the game time it took at the clock's
//! normal speed. Their tick's order is their first handful; the rest are here.

use csp_shared::world::WorldState;

use crate::caravans::{convoys_of, run_caravan, Convoy};
use crate::carrying::{carry_of, CarryAction};
use crate::traders::run_trader;
use crate::world_index::resident_index;

/// The drivers of caravans and traders who take or put a handful this tick, asked before it is
/// resolved.
pub(crate) fn loading(world: &WorldState) -> Vec<String> {
    convoys_of(world)
        .into_iter()
        .filter_map(|c| c.driver_id(world))
        .filter(|id| {
            resident_index(world, id).is_some_and(|i| carry_of(&world.residents[i]).is_some())
        })
        .collect()
}

/// The next handful of each of `drivers` in another fine step of the tick. One with none left to
/// move, or who goes on, drops out until the next tick.
///
/// It needs none of `step_crew`'s gates (the escort armed, the driver fit to work and at the
/// carriage): `loading` lists only drivers who passed them this tick. The call that moves nothing
/// takes the route one stop on at most and gives no drive there, so the next tick's gates come
/// before the convoy leaves.
pub(crate) fn load_on(
    world: &mut WorldState,
    drivers: &mut Vec<String>,
    size: i32,
) -> Vec<CarryAction> {
    let mut hauls = Vec::new();
    drivers.retain(|id| {
        let haul = next_handful(world, id, size);
        let more = haul.is_some();
        hauls.extend(haul);
        more
    });
    hauls
}

fn next_handful(world: &mut WorldState, driver: &str, size: i32) -> Option<CarryAction> {
    let c =
        convoys_of(world).into_iter().find(|c| c.driver_id(world).as_deref() == Some(driver))?;
    let ri = resident_index(world, driver)?;
    let carriage = c.carriage_id(world);
    let ki = world.carriages.iter().position(|k| k.id == carriage)?;
    if world.residents[ri].order.is_some() {
        return None;
    }
    match c {
        Convoy::Caravan(ci) => run_caravan(world, ci, ri, ki, size),
        Convoy::Trader(ti) => run_trader(world, ti, ri, ki, size),
    }
    carry_of(&world.residents[ri])
}

#[cfg(test)]
mod tests;
