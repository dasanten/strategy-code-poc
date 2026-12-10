//! The step of a siege machine pushed on (`CONTEXT.md`: Siege machine): who of its crew goes along.

use csp_shared::world::{Resident, SiegeMachine, WorldState};

use super::{in_contact, reset_path, target_of};
use crate::combat::strikes_from_here;
use crate::running::{moving, RunningOrder, To};
use crate::siege::{machine_can_enter, machine_index, push_problem};
use crate::world_index::resident_index;

/// Moves the machine `machine_id` onto `to` with its crew, but for its pusher `i`, whose step it
/// is: it needs the machine on their tile, still crewed, and ground a carriage could take. One of
/// the crew ordered elsewhere is left behind and goes on with their walk. Whether it moved: if
/// not, the push ended or looks for another way.
pub(super) fn push_on(
    world: &mut WorldState,
    size: i32,
    i: usize,
    machine_id: &str,
    to: (f64, f64),
    ground: u8,
) -> bool {
    let here = tile(&world.residents[i]);
    let ready = machine_index(world, machine_id).filter(|&mi| {
        let m = &world.siege_machines[mi];
        (m.x as i32, m.y as i32) == here && push_problem(world, &world.residents[i], m).is_none()
    });
    let Some(mi) = ready else {
        world.residents[i].order = None;
        return false;
    };
    if !machine_can_enter(ground) {
        reset_path(world, i);
        return false;
    }
    let m = &world.siege_machines[mi];
    let crew: Vec<usize> = m
        .crew_ids
        .iter()
        .filter_map(|id| resident_index(world, id))
        .filter(|&c| {
            c != i && tile(&world.residents[c]) == here && !ordered_elsewhere(world, size, c, m)
        })
        .collect();
    (world.siege_machines[mi].x, world.siege_machines[mi].y) = to;
    for c in crew {
        let r = &mut world.residents[c];
        (r.x, r.y) = to;
        // Whatever path they were on starts again from the new tile.
        if let Some(going) = r.order.as_mut().and_then(|o| o.going_mut()) {
            going.reset();
        }
    }
    true
}

fn tile(r: &Resident) -> (i32, i32) {
    (r.x as i32, r.y as i32)
}

/// Whether the order of `c`, on the machine's tile, takes them off it: they walk to another tile,
/// or after a foe they can't strike from where they stand.
fn ordered_elsewhere(world: &WorldState, size: i32, c: usize, m: &SiegeMachine) -> bool {
    let r = &world.residents[c];
    let Some(going) = moving(r.order.as_ref()) else { return false };
    let Some(target) = target_of(world, going.to) else { return false };
    match going.to {
        To::Machine(id) if id == m.id => false,
        To::Foe(id) => {
            let shoots = resident_index(world, id)
                .is_some_and(|t| t != c && strikes_from_here(world, size, c, t));
            !shoots && !in_contact(size, (r.x, r.y), target)
        }
        To::At(_) | To::Place(_) | To::Machine(_) | To::Nowhere => {
            (target.0 as i32, target.1 as i32) != tile(r)
        }
    }
}
