//! The Player's first-day and first-hour cards on the socket: read for the welcome, ticked as the
//! Player's orders and the world show a step done, and sent to every tab of theirs
//! (`CONTEXT.md`: First day, First hour).

use csp_shared::world::protocol::OrderRequest;
use csp_shared::world::WorldState;
use csp_sim::explored::ExploredTerrain;
use rusqlite::Connection;
use serde_json::{json, Value};

use super::{Client, Hub, Realtime};
use crate::first_day::{first_day_line_of, mark_first_day, read_first_day, FirstDay};
use crate::first_hour::{
    mark_first_hour, newly_done, read_first_hour, scripts_to_look_up, wrote_one_of, FirstHour,
    FirstHourStep, FIRST_HOUR_EVERY, FIRST_HOUR_STEPS,
};

/// What a socket's look at the world found for its Player's first-hour card: the steps it shows
/// done, and the library scripts the realm runs, to look up for the Script step.
pub(super) struct FirstHourLook {
    user_id: i64,
    steps: Vec<FirstHourStep>,
    scripts: Vec<u64>,
}

/// Both cards of the Player's account row, for the welcome; none where it has no row.
pub(super) fn read_cards(conn: &Connection, user_id: i64) -> (Option<FirstDay>, Option<FirstHour>) {
    (read_first_day(conn, user_id).ok(), read_first_hour(conn, user_id).ok())
}

/// The first-hour steps a new socket starts from: with no card to tick (no account row), every
/// one, so nothing is looked for.
pub(super) fn first_hour_ticked(card: Option<&FirstHour>) -> Vec<FirstHourStep> {
    card.map_or_else(|| FIRST_HOUR_STEPS.to_vec(), |c| c.done.clone())
}

/// The first-hour steps still open on a socket's card that the world shows done now, looked for
/// every [`FIRST_HOUR_EVERY`] ticks; each one seen stays ticked on the socket. The Script step is
/// looked up in the script library once the hub is free (`tick_first_hour_for`).
pub(super) fn look_for_first_hour(
    client: &mut Client,
    world: &WorldState,
    explored: &ExploredTerrain,
    size: i32,
) -> Option<FirstHourLook> {
    if client.first_hour_done.len() >= FIRST_HOUR_STEPS.len()
        || !world.tick.is_multiple_of(FIRST_HOUR_EVERY)
    {
        return None;
    }
    let user_id = client.user_id as u64;
    let seen = |x: i32, y: i32| explored.is_explored(user_id, x, y);
    let steps = newly_done(&client.first_hour_done, world, &client.realm_id, user_id, &seen, size);
    let scripts = scripts_to_look_up(&client.first_hour_done, world, &client.realm_id);
    if steps.is_empty() && scripts.is_empty() {
        return None;
    }
    client.first_hour_done.extend(steps.iter().copied());
    Some(FirstHourLook { user_id: client.user_id, steps, scripts })
}

impl Realtime {
    /// Ticks the first-day line an accepted order of the Player's ticks, if any, and tells every
    /// tab of theirs when that changed their card (`tickFirstDayFor`).
    pub(super) fn tick_first_day_for(&self, user_id: i64, order: &Value) {
        let Ok(order) = serde_json::from_value::<OrderRequest>(order.clone()) else { return };
        let Some(line) = first_day_line_of(&order) else { return };
        let Ok(Some(card)) = mark_first_day(&self.db(), user_id, line) else { return };
        let msg = json!({ "type": "firstDay", "firstDay": card }).to_string();
        let hub = self.hub();
        for (socket, client) in &hub.clients {
            if client.user_id == user_id {
                if let Some(s) = hub.sessions.get(socket) {
                    s.send(msg.clone());
                }
            }
        }
    }

    /// Ticks first-hour steps the world showed done on the Player's card, the Script step once one
    /// of the scripts the realm runs is one they wrote, and tells every tab of theirs when that
    /// changed it.
    pub(super) fn tick_first_hour_for(&self, look: FirstHourLook) {
        let FirstHourLook { user_id, mut steps, scripts } = look;
        let db = self.db();
        if !scripts.is_empty() && wrote_one_of(&db, user_id, &scripts).unwrap_or(false) {
            steps.push(FirstHourStep::Script);
        }
        if steps.is_empty() {
            return;
        }
        let Ok(Some(card)) = mark_first_hour(&db, user_id, &steps) else { return };
        drop(db);
        let msg = json!({ "type": "firstHour", "firstHour": card }).to_string();
        let mut hub = self.hub();
        let Hub { sessions, clients, .. } = &mut *hub;
        for (socket, client) in clients.iter_mut() {
            if client.user_id == user_id {
                // Another tab of theirs learns of them too, so it doesn't look again.
                client.first_hour_done.clone_from(&card.done);
                if let Some(s) = sessions.get(socket) {
                    s.send(msg.clone());
                }
            }
        }
    }
}
