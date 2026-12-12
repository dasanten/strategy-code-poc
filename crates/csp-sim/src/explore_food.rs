//! An explorer's Food (`CONTEXT.md`: Explore): they set out with Food for `EXPLORE_FOOD_DAYS`,
//! never more than they can carry, and whoever comes back from exploring with Food left over puts
//! it back at the first storage of their own they stand at, before they fetch for anything else.
//!
//! The Explore default takes the Food itself (`explore.script`); this module keeps the rest: what
//! an NPC city counts a scout to take ([`explore_food_take`]), the mark on a resident back from
//! exploring (`Resident::explore_food`), putting the Food back ([`put_back_explore_food`]) and
//! its invariant.

use csp_shared::balance::{EXPLORE_FOOD_TAKE, EXPLORE_RIDER_FOOD_TAKE, MAP_SIZE, OWN_FOOD};
use csp_shared::world::{BuildingKind, Good, Resident, Task, WorldState};

use crate::awake;
use crate::holders::{move_between, Holder};
use crate::queries::city::building_realm;
use crate::queries::goods::{carried_food, units_that_fit};
use crate::queries::names::placed;
use crate::sight::InvariantViolation;

/// The Food `r` sets out exploring with at `tick`: `EXPLORE_FOOD_TAKE`, `EXPLORE_RIDER_FOOD_TAKE`
/// riding, beyond what they carry already, as far as it fits.
pub fn explore_food_take(r: &Resident, tick: f64) -> f64 {
    let take = if r.riding.is_some() { EXPLORE_RIDER_FOOD_TAKE } else { EXPLORE_FOOD_TAKE };
    (take - carried_food(r)).floor().max(0.0).min(units_that_fit(r, Good::Food, tick))
}

/// Whether `r` explores now: their script is the Explore task's (the game's default an NPC city
/// runs, or the script a Player's Explore task started), or one a blow set aside to take up again
/// (`CONTEXT.md`: Defence script).
pub fn is_exploring(r: &Resident) -> bool {
    let explore = |s: &csp_shared::world::RunningScript| {
        s.task == Some(Task::Explore) || (s.script_id != 0 && r.explore_food == Some(s.script_id))
    };
    r.script.as_ref().is_some_and(explore)
        || r.interrupted.as_ref().and_then(|i| i.script.as_ref()).is_some_and(explore)
}

/// The finished storage of `r`'s own that they stand at, if any: one of their realm's, or for a
/// resident of no realm one of their city's. A ruin takes nothing in (`CONTEXT.md`: Ruin).
// all: the storage they stand at may be anyone's; only their own takes the Food.
fn own_storage_at(world: &WorldState, r: &Resident) -> Option<usize> {
    let (x, y) = (r.x as i32, r.y as i32);
    world.buildings.iter().position(|b| {
        b.kind == BuildingKind::Storage
            && b.site.is_none()
            && !crate::ruins::is_ruin(b)
            && csp_shared::footprint::covers(placed(b), x, y, MAP_SIZE)
            && match &r.owner {
                Some(realm) => building_realm(world, b) == Some(realm.as_str()),
                None => r.city_id.is_some() && b.city_id == r.city_id,
            }
    })
}

/// Food left over from exploring goes back (`CONTEXT.md`: Explore), each tick before anything is
/// carried. A Player's explorer is marked by their Explore task, an NPC city's here; once they no
/// longer explore, the Food they carry beyond their own food goes into the first storage of their
/// own they stand at, and the mark goes. It goes too once they carry no more than their own food.
pub fn put_back_explore_food(world: &mut WorldState) {
    for i in awake::resident_indices(world) {
        let r = &world.residents[i];
        if is_exploring(r) {
            if r.explore_food.is_none() {
                world.residents[i].explore_food = Some(0);
            }
            continue;
        }
        if r.explore_food.is_none() {
            continue;
        }
        let spare = carried_food(r) - OWN_FOOD;
        if spare <= 0.0 {
            world.residents[i].explore_food = None;
            continue;
        }
        let Some(s) = own_storage_at(world, r) else { continue };
        move_between(world, Holder::Resident(i), Holder::Storage(s), Good::Food, spare);
        world.residents[i].explore_food = None;
    }
}

/// Invariant (ADR 0004): nobody back from exploring stands at a storage of their own with Food left
/// over after the tick: it went back there.
pub fn explore_food_put_back(world: &WorldState) -> Vec<InvariantViolation> {
    awake::residents(world)
        .filter(|r| {
            r.explore_food.is_some()
                && !is_exploring(r)
                && carried_food(r) > OWN_FOOD
                && own_storage_at(world, r).is_some()
        })
        .map(|r| InvariantViolation {
            invariant: "explore-food-put-back".into(),
            message: format!(
                "{} is back from exploring at a storage of their own with {} Food, more than their own food",
                r.id,
                carried_food(r)
            ),
            entity_ids: vec![r.id.clone()],
        })
        .collect()
}

#[cfg(test)]
mod tests;
