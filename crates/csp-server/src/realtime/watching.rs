//! What a Player's tabs watch: the scripts whose Script tab is open, and the city whose city view
//! a tab is in (`CONTEXT.md`: Watching).

use std::collections::{BTreeSet, HashMap};

use csp_shared::world::WorldState;
use csp_sim::queries::reach::watch_problem;
use csp_sim::sight::{entities_in_sight, entities_revealed};
use csp_sim::world_index::world_index;
use serde_json::{json, Value};

use super::{
    json_of, script_log_for, script_memory_for, script_run_for, Client, Hub, Realtime, Seen,
    Session, Watched, SCRIPT_WATCH_MAX,
};
use crate::app::GameView;

/// Whether a city is among what a socket is sent.
fn sees(in_sight: &[Seen], city_id: &str) -> bool {
    in_sight.iter().any(|e| matches!(e, Seen::City(c) if c.city.id == city_id))
}

/// The `watching` message (`ServerMessage::Watching`) for the city watched now, or none.
fn watching_message(city_id: Option<&str>) -> String {
    json!({ "type": "watching", "cityId": city_id }).to_string()
}

/// The `watching` message that a city is not watched, or no longer, and why.
fn ended_message(city_id: &str, reason: &str) -> String {
    json!({ "type": "watching", "cityId": null, "ended": city_id, "reason": reason }).to_string()
}

/// Told to a tab whose Player began to watch another city in another one.
const WATCHES_ANOTHER: &str = "you entered another city in another tab";

impl Realtime {
    /// Watches the scripts of the residents and armies a socket names, up to `SCRIPT_WATCH_MAX`.
    pub(super) fn watch_scripts(&self, g: &GameView<'_>, socket: u64, msg: &Value) {
        let Some(ids) = msg.get("ids").and_then(Value::as_array) else { return };
        let ids: Vec<String> = ids
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .take(SCRIPT_WATCH_MAX)
            .collect();
        let mut hub = self.hub();
        let Hub { sessions, clients, .. } = &mut *hub;
        let (Some(client), Some(session)) = (clients.get_mut(&socket), sessions.get(&socket))
        else {
            return;
        };
        // Newly watched ones go out now; those still watched only when they change.
        let mut before: HashMap<String, Watched> = client.watching.drain(..).collect();
        client.watching = ids
            .into_iter()
            .map(|id| {
                let w = before.remove(&id).unwrap_or_default();
                (id, w)
            })
            .collect();
        send_script_memory(g.world, session, client);
        send_script_logs(g.world, session, client);
    }

    /// Watches a city for the socket's Player, or none (`CONTEXT.md`: Watching), and answers with
    /// what they watch now. A Player watches one city at a time: their other tabs in another
    /// city's view are told they no longer watch it.
    pub(super) fn watch_city(&self, g: &mut GameView<'_>, socket: u64, city_id: Option<&str>) {
        let world = &*g.world;
        let index = world_index(&mut g.scratch.index, world, g.terrain.size);
        let mut hub = self.hub();
        let Hub { sessions, clients, .. } = &mut *hub;
        let Some(client) = clients.get_mut(&socket) else { return };
        let problem = city_id.and_then(|city| {
            let seen = || {
                let in_sight = if client.revealed {
                    entities_revealed(world, index, &client.realm_id)
                } else {
                    entities_in_sight(world, index, Some(&client.realm_id), None)
                };
                sees(&in_sight, city)
            };
            watch_problem(world, &client.realm_id, city, seen).map(|reason| (city, reason))
        });
        let watched = city_id.filter(|_| problem.is_none());
        client.watched_city = watched.map(str::to_owned);
        let user_id = client.user_id;
        if let Some(s) = sessions.get(&socket) {
            s.send(match problem {
                Some((city, reason)) => ended_message(city, reason),
                None => watching_message(watched),
            });
        }
        let Some(watched) = watched else { return };
        for (other, client) in clients.iter_mut() {
            if client.user_id != user_id {
                continue;
            }
            if let Some(city) = client.watched_city.take_if(|c| c != watched) {
                if let Some(s) = sessions.get(other) {
                    s.send(ended_message(&city, WATCHES_ANOTHER));
                }
            }
        }
    }

    /// The cities Players watch now (`CONTEXT.md`: Watching), each once.
    pub fn watched_cities(&self) -> BTreeSet<String> {
        self.hub().clients.values().filter_map(|c| c.watched_city.clone()).collect()
    }
}

/// Ends the watching of a city that has left the Player's sight, or is gone.
pub(super) fn end_watching(
    world: &WorldState,
    session: &Session,
    client: &mut Client,
    in_sight: &[Seen],
) {
    let Some(city) = client.watched_city.as_deref() else { return };
    let problem = watch_problem(world, &client.realm_id, city, || sees(in_sight, city));
    if let Some(reason) = problem {
        session.send(ended_message(city, reason));
        client.watched_city = None;
    }
}

/// Sends the client the memory of each script it watches, and how it last ran, where they
/// changed since they were last sent.
pub(super) fn send_script_memory(world: &WorldState, session: &Session, client: &mut Client) {
    for (id, last) in &mut client.watching {
        let memory = script_memory_for(world, &client.realm_id, id);
        let memory_json = json_of(&memory);
        if memory_json != last.memory {
            last.memory = memory_json;
            session.send(json!({ "type": "scriptMemory", "id": id, "memory": memory }).to_string());
        }
        let run = script_run_for(world, &client.realm_id, id);
        let run_json = json_of(&run);
        if run_json != last.run {
            last.run = run_json;
            session.send(json!({ "type": "scriptRun", "id": id, "run": run }).to_string());
        }
    }
}

/// Sends the client the script log of each resident it watches that changed since last sent.
pub(super) fn send_script_logs(world: &WorldState, session: &Session, client: &mut Client) {
    for (id, last) in &mut client.watching {
        let lines = script_log_for(world, &client.realm_id, id);
        let json = json_of(&lines);
        if json == last.log {
            continue;
        }
        last.log = json;
        session.send(json!({ "type": "scriptLog", "id": id, "lines": lines }).to_string());
    }
}
