//! Who works a workplace.

use csp_shared::balance::MAP_SIZE;
use csp_shared::footprint::{is_at, LARGEST_SIDE};
use csp_shared::world::{Building, Resident, ResidentOrder, WorldState};

use super::names::placed;
use crate::crowd::held_near;

/// Whether a resident works a workplace: holds a work-at order for it and stands at it.
fn works(r: &Resident, workplace: &Building) -> bool {
    matches!(&r.order, Some(ResidentOrder::WorkAt(o)) if o.building_id == workplace.id)
        && is_at((r.x as i32, r.y as i32), placed(workplace), MAP_SIZE)
}

/// The residents working a workplace (`workersOf`), in the world's order.
pub fn workers_of<'w>(world: &'w WorldState, workplace: &Building) -> Vec<&'w Resident> {
    worker_indices(world, workplace).into_iter().map(|i| &world.residents[i]).collect()
}

/// Where in `world.residents` the workers of a workplace are (`workersOf`).
pub fn worker_indices(world: &WorldState, workplace: &Building) -> Vec<usize> {
    let works = |i: &usize| works(&world.residents[*i], workplace);
    let at = (workplace.x as i32, workplace.y as i32);
    match held_near(world, at, LARGEST_SIDE, MAP_SIZE) {
        Some(near) => near.into_iter().filter(works).collect(),
        None => (0..world.residents.len()).filter(works).collect(),
    }
}
