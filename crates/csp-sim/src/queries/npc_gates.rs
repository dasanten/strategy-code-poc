//! An NPC city's gates and whom they shut out (`CONTEXT.md`: NPC city): it closes them when armed
//! outsiders come near, and the game says so before it sends one in, not leaving them at the wall
//! (#1878).

use std::collections::HashSet;

use csp_shared::world::{BuildingKind, City, Resident, WorldState};

use crate::crimes::city_organization;
use crate::queries::alliance::allied;
use crate::queries::city::{in_city_area, npc_city_refuses};
use crate::queries::residents::is_armed;
use crate::queries::standing::TRADE_ORG;
use crate::queries::walls::wall_side;
use crate::world_index::buildings_of_city;

/// The Trade Org army an NPC city keeps its gates open for, by id (`armyLetPast`).
pub fn army_let_past(world: &WorldState, city: &City) -> HashSet<String> {
    let mut ids = HashSet::new();
    if npc_city_refuses(world, city, TRADE_ORG) {
        return ids;
    }
    let org = city_organization(city);
    let aimed_here = |pid: Option<&String>| {
        pid.and_then(|id| world.punishments.iter().find(|p| &p.id == id))
            .is_some_and(|p| p.culprit_org == org)
    };
    for p in &world.punishments {
        if p.culprit_org != org {
            ids.extend(p.members.iter().map(|m| m.resident_id.clone()));
        }
    }
    for w in &world.supply_wagons {
        if let Some(d) = &w.driver_id {
            if !aimed_here(w.punishment_id.as_ref()) {
                ids.insert(d.clone());
            }
        }
    }
    ids
}

/// Whether `r` coming near makes the NPC city close its gates (`watchGates`): alive, armed, not
/// of the army it lets past (`army_let_past`), and neither of the city nor allied with it.
pub fn shuts_gates_to(
    world: &WorldState,
    city: &City,
    let_past: &HashSet<String>,
    r: &Resident,
) -> bool {
    r.health > 0.0
        && is_armed(r)
        && !let_past.contains(&r.id)
        && !allied(world, &city.id, wall_side(r).unwrap_or(""))
}

/// Why `r` can't go to (x, y), as far as an NPC city's gates go (`gates_shut_by`).
pub fn gates_shut_to(
    world: &WorldState,
    size: i32,
    walled: impl Fn((i32, i32)) -> bool,
    r: &Resident,
    to: (i32, i32),
) -> Option<String> {
    gates_shut_by(world, size, walled, r, to).map(|c| gates_shut(&c.name))
}

/// The NPC city that keeps `r` from (x, y): the tile is inside its walls, and its gates shut as
/// `r`, an armed outsider, comes near. Outside its area, with a finished gate, and the tile shut
/// in as `walled` tells: the server asks `walled_in` on the terrain; the client's world mirror,
/// which sees only the part of the wall in sight, counts the area of a city with a finished gate
/// as walled, and the server has the last word when the order comes.
pub fn gates_shut_by<'w>(
    world: &'w WorldState,
    size: i32,
    walled: impl Fn((i32, i32)) -> bool,
    r: &Resident,
    (x, y): (i32, i32),
) -> Option<&'w City> {
    if !is_armed(r) {
        return None;
    }
    let city = world.cities.iter().find(|c| {
        c.realm_id.is_none() && c.trade_org.is_none() && in_city_area(world, &c.id, x, y, size)
    })?;
    let gated = buildings_of_city(world, &city.id)
        .any(|(_, b)| b.kind == BuildingKind::Gate && b.site.is_none());
    if !gated || in_city_area(world, &city.id, r.x as i32, r.y as i32, size) {
        return None;
    }
    let shut = shuts_gates_to(world, city, &army_let_past(world, city), r) && walled((x, y));
    shut.then_some(city)
}

/// What the game says of a walk into an NPC city whose gates shut to the armed (`gates_shut_to`).
pub fn gates_shut(city: &str) -> String {
    format!("{city} closes its gates to armed outsiders: take off the weapon to go in")
}
