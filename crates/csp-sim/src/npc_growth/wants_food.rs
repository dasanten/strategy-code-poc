//! Whether an NPC city wants more Food than it holds (`npc_growth`).

use super::*;

/// Whether an NPC city wants more Food than it holds (`CONTEXT.md`: NPC city, Full city): it is
/// short of its reserve, or nothing else keeps it from being full and it doesn't yet hold the Food
/// surplus that comes before its founding party's materials (`holds_food_first`). With every farm
/// full it then builds another.
pub fn wants_food(world: &WorldState, city: &City, home: &Building, size: i32) -> bool {
    use crate::npc_founding::{founding_party, holds_food_first, short_for_founding};
    if food_below_reserve(world, city) {
        return true;
    }
    city.trade_org.is_none()
        && !no_storage_yet(world, city)
        && founding_party(world.city_plans.get(&city.id)).is_empty()
        && !holds_food_first(world, city)
        && short_for_founding(world, city, Some(home), size).is_empty()
}
