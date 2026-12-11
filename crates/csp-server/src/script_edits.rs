//! An edited script wakes the cities it runs in (`CONTEXT.md`: Waking): the library is written to
//! on the HTTP side, so the game is told here of every write that went through.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;
use csp_shared::world::WorldState;
use csp_sim::resting::changes::{script_edited, Edited};
use csp_sim::tick::Scratch;
use rusqlite::Connection;

use crate::app::{with_game, GameHandle};
use crate::scripts::{runnable_script, sync_default_scripts, Defaults};

/// The script whose active version a library write may change, by the path written to: not for a
/// new name, nor for an old version thrown away, which nobody runs.
fn script_changed(path: &str) -> Option<u64> {
    let below = path.strip_prefix("/api/scripts/")?;
    let (id, what) = below.split_once('/').unwrap_or((below, ""));
    matches!(what, "" | "versions" | "active" | "reset").then(|| id.parse().ok())?
}

/// The database the library is in.
type Library = Arc<Mutex<Connection>>;

/// The script as it is now, with whose default for what task it is.
fn edited(conn: &Connection, id: u64) -> rusqlite::Result<Edited> {
    let script = runnable_script(conn, id as i64)?;
    let default_of = script.and_then(|s| Some((s.user_id as u64, s.task?)));
    Ok(Edited { script_id: id, default_of })
}

/// After a write to a script that went through, wakes the cities it runs in, so the next tick runs
/// them by its new version. For the routes of all the library's writes.
pub async fn wake_where_it_runs(
    State((game, db)): State<(Option<Arc<dyn GameHandle>>, Library)>,
    req: Request,
    next: Next,
) -> Response {
    let script = script_changed(req.uri().path());
    let answer = next.run(req).await;
    if let (Some(game), Some(id), true) = (game, script, answer.status().is_success()) {
        let read = tokio::task::spawn_blocking(move || {
            edited(&db.lock().unwrap_or_else(|e| e.into_inner()), id)
        });
        // Not read, it is still the script that was written to.
        let edited = match read.await {
            Ok(Ok(edited)) => edited,
            Ok(Err(_)) | Err(_) => Edited { script_id: id, default_of: None },
        };
        with_game(game.as_ref(), move |g| script_edited(g.world, g.scratch, edited)).await;
    }
    answer
}

/// [`sync_default_scripts`] as the server starts, which wakes the cities where a default that
/// changed runs.
pub fn sync_defaults_and_wake(
    conn: &Connection,
    defaults: &Defaults,
    world: &mut WorldState,
) -> rusqlite::Result<()> {
    let before = active_versions(conn)?;
    sync_default_scripts(conn, defaults)?;
    for (id, version) in active_versions(conn)? {
        if before.get(&id) != Some(&version) {
            script_edited(world, &mut Scratch::default(), edited(conn, id)?);
        }
    }
    Ok(())
}

fn active_versions(conn: &Connection) -> rusqlite::Result<BTreeMap<u64, Option<i64>>> {
    conn.prepare("SELECT id, active_version FROM scripts")?
        .query_map([], |r| Ok((r.get::<_, i64>(0)? as u64, r.get(1)?)))?
        .collect()
}

#[cfg(test)]
mod tests {
    use super::script_changed;

    #[test]
    fn finds_the_script_a_write_changes() {
        for path in ["12", "12/versions", "12/active", "12/reset"] {
            assert_eq!(script_changed(&format!("/api/scripts/{path}")), Some(12), "{path}");
        }
        for path in ["/12/name", "/12/versions/3", "/12/delete-older", "", "/x"] {
            assert_eq!(script_changed(&format!("/api/scripts{path}")), None, "{path}");
        }
    }
}
