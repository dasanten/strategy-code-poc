//! A fine step of walking with a time of its own for the pathfinder, and who waits for it (ADR 0004).

use csp_shared::world::WorldState;

use super::Walking;
use crate::tick::Scratch;

impl Walking {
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
