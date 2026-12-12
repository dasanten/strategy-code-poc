//! Errands (`CONTEXT.md`: Errand; Daniel, 2026-12-12): a Fetch the Player gives from a single
//! resident's card (`errand: true` on the order) returns the resident to what they were doing.
//! What that was (their script with its memory, their order, their queue) is kept aside on the
//! resident as plain data (`Resident.errand`) while they fetch; once the fetch is over, however it
//! ended, it goes on. Any other order the Player gives them in between drops it. A script's
//! `fetch()` and a queue's Fetch step never come through here, so they behave as before.

use csp_shared::world::{Errand, OrderRequest, Resident, ResidentOrder, Task, WorldState};
use serde_json::Value;

use crate::running::RunningOrder;
use crate::sight::InvariantViolation;

/// What `order`, given by the Player to `r`, keeps aside for when it is done: for a fetch marked
/// as an errand, what they are doing now (a defence or Alarm script's interrupted work in its
/// place, and an errand already kept stays kept). None for any other order, or with nothing to go
/// back to.
pub fn kept_for(r: &Resident, order: &OrderRequest) -> Option<Errand> {
    if order.kind != "fetch" || order.fields.get("errand") != Some(&Value::Bool(true)) {
        return None;
    }
    if let Some(kept) = &r.errand {
        return Some(kept.clone());
    }
    let (order, script) = match &r.interrupted {
        Some(i) => (i.order.clone(), i.script.clone()),
        None => (r.order.clone(), r.script.clone()),
    };
    let kept = Errand { order, script, queue: r.queue.clone() };
    (kept.order.is_some() || kept.script.is_some() || kept.queue.is_some()).then_some(kept)
}

/// The errand's fetch was given (`kept_for`): keep what they were doing, if it took.
pub fn start(r: &mut Resident, kept: Errand) {
    if matches!(r.order, Some(ResidentOrder::Fetch(_))) {
        r.errand = Some(kept);
    }
}

/// Everyone whose errand is over goes back to what they were doing: once their fetch is no
/// longer their order and nothing else runs (a defence script that struck in between has ended).
/// A script goes on with its memory and finds its own way back (the Work default walks back to
/// its workplace); a plain order where it was, its way found again; a queue at its step.
pub fn return_from_errands(world: &mut WorldState) {
    // all: anyone may be on an errand, asleep or not, and few are.
    for i in 0..world.residents.len() {
        let r = &world.residents[i];
        let Some(_) = &r.errand else { continue };
        if matches!(r.order, Some(ResidentOrder::Fetch(_))) || r.script.is_some() {
            continue;
        }
        let kept = world.residents[i].errand.take().expect("checked above");
        let order = match (&kept.script, kept.order) {
            // The script asks for its own orders again from where they stand.
            (Some(_), _) => None,
            (None, Some(mut o)) => o.resume(world, &world.residents[i]).then_some(o),
            (None, None) => None,
        };
        let r = &mut world.residents[i];
        r.order = order;
        r.script = kept.script;
        r.queue = kept.queue;
    }
}

/// Invariant (`errandSound`): a resident on an errand runs no queue, and no script but a defence
/// or Alarm script that struck in between; what is kept aside is for after the fetch.
pub fn errand_sound(world: &WorldState) -> Vec<InvariantViolation> {
    world
        .residents
        .iter()
        .filter(|r| r.errand.is_some())
        .filter(|r| {
            let task = r.script.as_ref().and_then(|s| s.task);
            r.queue.is_some()
                || (r.script.is_some() && task != Some(Task::Defend) && task != Some(Task::Alarm))
        })
        .map(|r| InvariantViolation {
            invariant: "errand-sound".into(),
            message: format!("{} is on an errand but runs a queue or a script of their own", r.id),
            entity_ids: vec![r.id.clone()],
        })
        .collect()
}
