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
    mark_first_hour, newly_done, read_first_hour, FirstHour, FirstHourStep, FIRST_HOUR_EVERY,
    FIRST_HOUR_STEPS,
};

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
/// every [`FIRST_HOUR_EVERY`] ticks; each one seen stays ticked on the socket.
pub(super) fn look_for_first_hour(
    client: &mut Client,
    world: &WorldState,
    explored: &ExploredTerrain,
    size: i32,
) -> Option<(i64, Vec<FirstHourStep>)> {
    if client.first_hour_done.len() >= FIRST_HOUR_STEPS.len() || world.tick % FIRST_HOUR_EVERY != 0
    {
        return None;
    }
    let user_id = client.user_id as u64;
    let seen = |x: i32, y: i32| explored.is_explored(user_id, x, y);
    let new = newly_done(&client.first_hour_done, world, &client.realm_id, user_id, &seen, size);
    if new.is_empty() {
        return None;
    }
    client.first_hour_done.extend(new.iter().copied());
    Some((client.user_id, new))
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

    /// Ticks first-hour steps the world showed done on the Player's card, and tells every tab of
    /// theirs when that changed it.
    pub(super) fn tick_first_hour_for(&self, user_id: i64, steps: &[FirstHourStep]) {
        let Ok(Some(card)) = mark_first_hour(&self.db(), user_id, steps) else { return };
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
