//! Walking home (`CONTEXT.md`: Carrying, Construction site; #1914, decided overnight
//! 2026-12-13, Daniel to confirm): a Player's resident left with nothing to do outside their
//! city's area, where nothing feeds them, walks back into it, where Refilling at home does.

use csp_shared::terrain::wrap_distance;
use csp_shared::world::{BuildingKind, WorldState};

use crate::npc_behaviour::walk_to;
use crate::queries::city_area::{in_city_area, is_city_building, tile_of};
use crate::world_index::buildings_of_city;

/// Resident `i`, a Player's, outside their city's area walks to the nearest of its finished city
/// buildings that isn't a wall. One already in the area stays where they are, and one aboard a
/// boat stays aboard. NPC cities lead their own people (`npc_behaviour`), so theirs never walk.
pub fn walk_home(world: &mut WorldState, i: usize, size: i32) {
    let r = &world.residents[i];
    let Some(city_id) = r.city_id.as_deref() else { return };
    let players = world.cities.iter().any(|c| c.id == city_id && c.realm_id.is_some());
    if !players || r.aboard.is_some() || in_city_area(world, city_id, r.x, r.y, size) {
        return;
    }
    let at = (r.x as i32, r.y as i32);
    let home = buildings_of_city(world, city_id)
        .filter(|(_, b)| is_city_building(b) && b.kind != BuildingKind::Wall)
        .map(|(_, b)| tile_of(b))
        .min_by(|p, q| wrap_distance(size, at, *p).total_cmp(&wrap_distance(size, at, *q)));
    if let Some((x, y)) = home {
        walk_to(&mut world.residents[i], (f64::from(x), f64::from(y)));
    }
}

/// A resident whose Build default ended (`CONTEXT.md`: Construction site): with nothing to follow
/// it (no order, script or queue step left), a Player's builder outside their city's area walks
/// home.
pub fn after_build(world: &mut WorldState, resident_id: &str, size: i32) {
    let Some(i) = crate::world_index::resident_index(world, resident_id) else { return };
    let r = &world.residents[i];
    if r.order.is_none() && r.script.is_none() && r.queue.is_none() {
        walk_home(world, i, size);
    }
}
