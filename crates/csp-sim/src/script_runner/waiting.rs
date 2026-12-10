//! The order a waiting script waits on (`waitingOn`).

use crate::world_index::resident_by_id;
use std::collections::HashMap;

use csp_shared::world::{Resident, ResidentOrder, WorldState};

use crate::awake;
use crate::sight::InvariantViolation;

/// The order a waiting script waits on (`waitingOn`), by resident. The TypeScript keeps the order
/// object itself, so the script wakes once the order is replaced by any other, even one of the
/// same kind, while the world advancing the order in place keeps it. Rust orders have no
/// identity, so this keeps the order's value as it stood at the end of the last world step
/// (`settle`): that is when the world is done advancing orders in place (walking, work, fights),
/// and before the next scripts run, so an order that differs from it then was replaced
/// (by an order a Player sent, a queue's next step, or anything else that sets it). Scratch memory,
/// never saved, but a world loaded from a save holds it: see [`Waiting::of`].
#[derive(Debug, Default)]
pub struct Waiting {
    on: HashMap<String, ResidentOrder>,
}

impl Waiting {
    /// The waits of a world loaded from a save, as they stood when it was saved (T111.5): a save
    /// is taken between ticks, after `settle`, so every waiting resident with an order waits on the
    /// order they have. A server that restarts goes on as one that kept running, and a waiting
    /// script does not run once more.
    // all: everyone’s wait, as the save left it.
    pub fn of(world: &WorldState) -> Self {
        let on = world
            .residents
            .iter()
            .filter(|r| r.script.as_ref().is_some_and(|s| s.waiting_since.is_some()))
            .filter_map(|r| Some((r.id.clone(), r.order.clone()?)))
            .collect();
        Waiting { on }
    }

    /// Whether resident `r`'s script waits this tick (`waits`): it called `wait()` and the order
    /// it waits on still runs, and no blow struck them since. Otherwise its wait is over.
    pub(super) fn waits(&self, r: &mut Resident) -> bool {
        let Some(running) = r.script.as_mut() else { return false };
        let Some(since) = running.waiting_since else { return false };
        let struck = r.struck.as_ref().is_some_and(|s| s.tick >= since);
        let same = r.order.as_ref().is_some_and(|o| self.on.get(&r.id) == Some(o));
        if same && !struck {
            return true;
        }
        running.waiting_since = None;
        false
    }

    /// After a run that called `wait()`, the script waits on the order the resident has now
    /// (`startWaiting`); with none, or with its script ended, it does nothing.
    pub(super) fn start(&mut self, world: &mut WorldState, id: &str, script_id: u64) {
        let tick = world.tick as f64;
        let Some(r) =
            crate::world_index::resident_index(world, &id[..]).map(|i| &mut world.residents[i])
        else {
            return;
        };
        let (Some(order), Some(s)) = (&r.order, r.script.as_mut()) else { return };
        if s.script_id != script_id {
            return;
        }
        s.waiting_since = Some(tick);
        self.on.insert(r.id.clone(), order.clone());
    }

    /// Takes the orders the world advanced in place this step as the ones still waited on
    /// (`settle`), at the end of every world step. A waiting resident whose script ended, who
    /// no longer waits or who is gone is forgotten.
    pub fn settle(&mut self, world: &WorldState) {
        if self.on.is_empty() {
            return;
        }
        let mut kept = HashMap::with_capacity(self.on.len());
        for r in awake::residents(world) {
            if !self.on.contains_key(&r.id) {
                continue;
            }
            let waiting = r.script.as_ref().is_some_and(|s| s.waiting_since.is_some());
            if let (true, Some(order)) = (waiting, &r.order) {
                kept.insert(r.id.clone(), order.clone());
            }
        }
        self.on = kept;
    }

    /// Takes up what a run of the scripts left waiting, beside the waits of those whose city it
    /// woke meanwhile.
    pub(super) fn join(&mut self, ran: Waiting) {
        self.on.extend(ran.on);
    }

    /// The waits of residents of a city that wakes (`CONTEXT.md`: Waking), as they stood when it went
    /// to rest: nobody advanced or replaced their orders since, so each waits on the one they have.
    pub fn resume<'a>(&mut self, world: &WorldState, ids: impl Iterator<Item = &'a String>) {
        for r in ids.filter_map(|id| crate::world_index::resident_by_id(world, id)) {
            let waiting = r.script.as_ref().is_some_and(|s| s.waiting_since.is_some());
            if let (true, Some(order)) = (waiting, &r.order) {
                self.on.insert(r.id.clone(), order.clone());
            }
        }
    }

    /// Invariant (`waiting-has-an-order`): every waiting script of `residents` has an order to
    /// wait on, the one it called `wait()` with, and began waiting no later than now
    /// (`waitingSound`).
    pub fn sound(&self, world: &WorldState, residents: &[String]) -> Vec<InvariantViolation> {
        let mut out = Vec::new();
        for id in residents {
            let Some(r) = resident_by_id(world, id) else { continue };
            let Some(since) = r.script.as_ref().and_then(|s| s.waiting_since) else { continue };
            let mut fail = |m: String| {
                out.push(InvariantViolation {
                    invariant: "waiting-has-an-order".into(),
                    message: format!("{} {m}", r.id),
                    entity_ids: vec![r.id.clone()],
                })
            };
            match &r.order {
                None => fail("waits with no order".into()),
                Some(o) if self.on.get(&r.id).is_some_and(|w| w != o) => {
                    fail("waits past the end of the order it waited on".into())
                }
                _ => {}
            }
            if since > world.tick as f64 {
                fail(format!(
                    "began waiting at tick {}, after {}",
                    csp_lang::js::number_to_string(since),
                    world.tick
                ));
            }
        }
        out
    }
}
