//! The wall queries that combat and respect need (`CONTEXT.md`: Walls in combat). Movement's wall
//! map (`wallMap`, `mayStep`, `climbLanding`) is T86.6's to add here.

use crate::world_index::building_by_id;
use csp_shared::balance::{
    BROKEN_MATERIALS_RETURNED, MAP_SIZE, SIGHT_RANGE, STONE_WALL_STRENGTH, TOWER_SIGHT_RANGE,
    WALL_STRENGTH,
};
use csp_shared::footprint::covers;
use csp_shared::world::{Building, BuildingKind, Resident, Stock, WorldState};

use super::alliance::allied;
use super::building::{is_stone, materials_of};
use super::names::placed;

/// Whose side a resident is on at walls and gates (`wallSide`): their realm, or for a resident of
/// an NPC city, that city. None for a resident of nobody.
pub fn wall_side(r: &Resident) -> Option<&str> {
    r.owner.as_deref().or(r.city_id.as_deref())
}

/// Whether a building is a finished wall, gate or tower (`isWallOrGate`, `CONTEXT.md`: Tower): what
/// closes the way, carries the wall walk and is broken by blows.
pub fn is_wall_or_gate(b: &Building) -> bool {
    matches!(b.kind, BuildingKind::Wall | BuildingKind::Gate | BuildingKind::Tower)
        && crate::ruins::standing(b)
}

/// The finished wall or tower standing on tile (x, y), if one does: what a resident there is up on
/// (a gate is passed under). A tower covers its whole footprint.
pub fn wall_or_tower_at(world: &WorldState, x: f64, y: f64) -> Option<&Building> {
    // Only those on the tile are looked at, not every building of the world.
    crate::world_index::building_indices_covering(world, x as i32, y as i32, MAP_SIZE)
        .into_iter()
        .map(|i| &world.buildings[i])
        .find(|b| {
            crate::ruins::standing(b)
                && match b.kind {
                    BuildingKind::Wall => b.x == x && b.y == y,
                    BuildingKind::Tower => covers(placed(b), x as i32, y as i32, MAP_SIZE),
                    BuildingKind::TownHall
                    | BuildingKind::House
                    | BuildingKind::Storage
                    | BuildingKind::Warehouse
                    | BuildingKind::Gate
                    | BuildingKind::Farm
                    | BuildingKind::Stable
                    | BuildingKind::Mine
                    | BuildingKind::Quarry
                    | BuildingKind::LumberCamp
                    | BuildingKind::Smelter
                    | BuildingKind::Mint
                    | BuildingKind::Smithy
                    | BuildingKind::TrainingGround
                    | BuildingKind::Road
                    | BuildingKind::Carriage
                    | BuildingKind::Haven
                    | BuildingKind::Boat
                    | BuildingKind::Ship
                    | BuildingKind::Ram
                    | BuildingKind::Catapult => false,
                }
        })
}

/// Whether a resident is up (`CONTEXT.md`: Wall walk, High ground): on the wall walk, or a climber
/// who made it and came down on top of a finished wall, the far side being no way down. Someone
/// on a gate tile and not on its walk passes under it, on the ground.
pub fn is_up(world: &WorldState, r: &Resident) -> bool {
    r.up.is_some() || wall_or_tower_at(world, r.x, r.y).is_some()
}

/// Whether a blow from `a` can reach `b` for height (`CONTEXT.md`: High ground): nobody on the
/// ground strikes anyone up; whoever is up strikes down, and up against up fights as anywhere.
pub fn reaches_for_height(world: &WorldState, a: &Resident, b: &Resident) -> bool {
    is_up(world, a) || !is_up(world, b)
}

/// Whether a resident is up on a tower (`CONTEXT.md`: Tower): on its walk, on a tile of it. Only
/// those up are looked at, so asking for everyone costs next to nothing.
pub fn up_on_tower(world: &WorldState, r: &Resident) -> bool {
    r.up.is_some()
        && wall_or_tower_at(world, r.x, r.y).is_some_and(|b| b.kind == BuildingKind::Tower)
}

/// How far a resident sees (`CONTEXT.md`: Sight, Tower): `TOWER_SIGHT_RANGE` up on a tower, else
/// `SIGHT_RANGE`.
pub fn sight_range_of(world: &WorldState, r: &Resident) -> f64 {
    if up_on_tower(world, r) {
        TOWER_SIGHT_RANGE
    } else {
        SIGHT_RANGE
    }
}

/// Whether a resident stands on a wall or tower of their own side or an ally's (`onOwnWall`): up
/// there they take the wall's cover (`CONTEXT.md`: High ground, Tower).
pub fn on_own_wall(world: &WorldState, r: &Resident) -> bool {
    let wall = wall_or_tower_at(world, r.x, r.y);
    let city = wall.and_then(|w| {
        w.city_id
            .as_deref()
            .and_then(|id| crate::world_index::city_index(world, id))
            .map(|i| &world.cities[i])
    });
    let (Some(city), Some(side)) = (city, wall_side(r)) else { return false };
    allied(world, city.realm_id.as_deref().unwrap_or(&city.id), side)
}

/// Damage a finished wall or gate takes before it falls (`wallStrength`).
pub fn wall_strength(b: &Building) -> f64 {
    let of = if is_stone(b.kind, b.material) { STONE_WALL_STRENGTH } else { WALL_STRENGTH };
    match b.kind {
        BuildingKind::Gate => of.gate,
        BuildingKind::Tower => of.tower,
        BuildingKind::TownHall
        | BuildingKind::House
        | BuildingKind::Storage
        | BuildingKind::Warehouse
        | BuildingKind::Wall
        | BuildingKind::Farm
        | BuildingKind::Stable
        | BuildingKind::Mine
        | BuildingKind::Quarry
        | BuildingKind::LumberCamp
        | BuildingKind::Smelter
        | BuildingKind::Mint
        | BuildingKind::Smithy
        | BuildingKind::TrainingGround
        | BuildingKind::Road
        | BuildingKind::Carriage
        | BuildingKind::Haven
        | BuildingKind::Boat
        | BuildingKind::Ship
        | BuildingKind::Ram
        | BuildingKind::Catapult => of.wall,
    }
}

/// Damage a wall or gate can still take before it falls (`wallStrengthLeft`).
pub fn wall_strength_left(b: &Building) -> f64 {
    0f64.max(wall_strength(b) - b.damage.unwrap_or(0.0))
}

/// Goods left on the tile of a wall or gate that was broken (`brokenReturns`):
/// `BROKEN_MATERIALS_RETURNED` of its materials, in whole units.
pub fn broken_returns(b: &Building) -> Stock {
    let mut out = Stock::new();
    for (good, units) in materials_of(b) {
        let back = (units * BROKEN_MATERIALS_RETURNED).floor();
        if back > 0.0 {
            out.insert(good, back);
        }
    }
    out
}

/// The finished wall or gate `wall_id` that a resident of `realm_id` may break or climb
/// (`foreignWall`): one of another realm's city, or of none; or why not.
pub fn foreign_wall<'w>(
    world: &'w WorldState,
    realm_id: Option<&str>,
    wall_id: &str,
) -> Result<&'w Building, &'static str> {
    let b = building_by_id(world, wall_id)
        .filter(|b| matches!(b.kind, BuildingKind::Wall | BuildingKind::Gate | BuildingKind::Tower))
        .ok_or("no such wall or gate")?;
    if b.site.is_some() {
        return Err("that wall is not finished yet");
    }
    let city = b
        .city_id
        .as_deref()
        .and_then(|id| crate::world_index::city_index(world, id))
        .map(|i| &world.cities[i]);
    if let Some(own) = city.and_then(|c| c.realm_id.as_deref()) {
        if Some(own) == realm_id {
            return Err("that is one of your own walls");
        }
    }
    Ok(b)
}
