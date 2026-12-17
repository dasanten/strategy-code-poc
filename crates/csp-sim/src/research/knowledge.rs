//! What a realm knows (`docs/context/research.md`: Knowing a topic): the one place every rule asks
//! whether a realm knows a topic and at which level. A realm is a Player's realm, kept by its id,
//! or an NPC city, a realm of its own here, kept by its city's id (its "knower").

use csp_shared::world::{Building, Resident, Topic, WorldState};

use crate::queries::city::building_realm;
use crate::world_index::city_by_id;

/// Who knows for a building: its realm, or the NPC city it belongs to.
pub fn knower_of_building(world: &WorldState, b: &Building) -> Option<String> {
    if let Some(realm) = building_realm(world, b) {
        return Some(realm.to_string());
    }
    let city = b.city_id.as_deref().and_then(|id| city_by_id(world, id))?;
    city.realm_id.is_none().then(|| city.id.clone())
}

/// Who an Academy researches for (`docs/context/research.md`: Academy): like a workplace it has
/// no owner and is held by whoever works it (Holding a workplace), so the realm of its scholars;
/// nobody while it has none.
pub fn academy_holder(world: &WorldState, academy: &Building) -> Option<String> {
    super::scholars_of(world, academy).into_iter().find_map(knower_of_resident)
}

/// Who knows for a resident: their realm, or the NPC city they live in.
pub fn knower_of_resident(r: &Resident) -> Option<String> {
    r.owner.clone().or_else(|| r.city_id.clone())
}

/// The level at which `knower` knows `topic`: 1 for a known unlocking topic, the levels finished
/// for an improvement topic; 0 for one it doesn't know. The Trade Organization's cities know every
/// unlocking topic and no improvement level (`docs/context/research.md`: The Trade Organization).
pub fn level_of(world: &WorldState, knower: &str, topic: Topic) -> u32 {
    if city_by_id(world, knower).is_some_and(|c| c.trade_org.is_some()) {
        return u32::from(!topic.spec().improvement());
    }
    world.research.get(knower).and_then(|r| r.known.get(&topic)).copied().unwrap_or(0)
}

/// Whether `knower` knows `topic` (at any level).
pub fn knows(world: &WorldState, knower: &str, topic: Topic) -> bool {
    level_of(world, knower, topic) > 0
}

/// The level `knower` researches next of `topic`: the one after the level it knows.
pub fn next_level(world: &WorldState, knower: &str, topic: Topic) -> u32 {
    level_of(world, knower, topic) + 1
}

/// The topics `knower` knows, with their levels, in the order of `Topic`.
pub fn known_topics(world: &WorldState, knower: &str) -> Vec<(Topic, u32)> {
    Topic::ALL
        .iter()
        .map(|&t| (t, level_of(world, knower, t)))
        .filter(|&(_, level)| level > 0)
        .collect()
}
