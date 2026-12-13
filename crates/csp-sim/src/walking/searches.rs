//! A fine step of walking with a time of its own for the pathfinder, and who waits for it (ADR 0004).

use std::sync::Arc;

use csp_shared::terrain::TerrainMap;
use csp_shared::world::WorldState;

use super::Walking;
use crate::tick::Scratch;

impl Walking {
    /// With `clock` (milliseconds) for the pathfinder's budget instead of the wall clock.
    pub fn with_clock(terrain: Arc<TerrainMap>, clock: Box<dyn FnMut() -> f64>) -> Walking {
        Walking { clock: Some(clock), ..Walking::new(terrain) }
    }

    /// With a clock that stands still, so every search settles in the tick it is asked for however
    /// busy the machine is (bug #1609), as tests count on.
    pub fn without_budget(terrain: Arc<TerrainMap>) -> Walking {
        Walking::with_clock(terrain, Box::new(|| 0.0))
    }

    /// One fine step of everyone's walking, with `budget_ms` a tick for the path searches. Whoever
    /// stepped is noted, as they wake the resting cities they come to (`resting::visits`): all
    /// walking goes through here. Returns how many steps were taken.
    pub fn walk_within(
        &mut self,
        world: &mut WorldState,
        scratch: &mut Scratch,
        budget_ms: f64,
    ) -> usize {
        let steps = self.request_steps(world, scratch, budget_ms);
        scratch.rest.visits.note(world, &steps);
        self.resolve(world, scratch, &steps);
        steps.len()
    }

    /// The residents whose way is still being looked for, by id.
    pub fn waiting_for_a_way(&self) -> impl Iterator<Item = &str> {
        self.searching_order.iter().map(String::as_str)
    }
}
