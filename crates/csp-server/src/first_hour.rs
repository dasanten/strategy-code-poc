//! The first-hour card (`CONTEXT.md`: First hour), kept per Player on their account row beside
//! the first-day card, not in the world. Each step is ticked once the world shows it done
//! (`csp_sim::queries::first_hour`), and stays ticked.

use csp_shared::world::WorldState;
use csp_sim::queries::first_hour as seen;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Where the client hides the card or opens it again (POST `{ hidden }`).
pub const FIRST_HOUR_PATH: &str = "/api/first-hour";

/// How often, in ticks, the server looks in the world for the steps still open.
pub const FIRST_HOUR_EVERY: u64 = 5;

/// The card's steps, in its order (`FIRST_HOUR_STEPS`): the Academy first, which a starting city
/// pays for at once (T135.12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum FirstHourStep {
    Academy,
    Research,
    FindStone,
    BuildAway,
    StorageAway,
    Pair,
    FoodSurplus,
    Script,
    Trade,
}

pub const FIRST_HOUR_STEPS: [FirstHourStep; 9] = [
    FirstHourStep::Academy,
    FirstHourStep::Research,
    FirstHourStep::FindStone,
    FirstHourStep::BuildAway,
    FirstHourStep::StorageAway,
    FirstHourStep::Pair,
    FirstHourStep::FoodSurplus,
    FirstHourStep::Script,
    FirstHourStep::Trade,
];

impl FirstHourStep {
    pub fn name(self) -> &'static str {
        match self {
            FirstHourStep::FindStone => "findStone",
            FirstHourStep::BuildAway => "buildAway",
            FirstHourStep::StorageAway => "storageAway",
            FirstHourStep::Academy => "academy",
            FirstHourStep::Research => "research",
            FirstHourStep::Pair => "pair",
            FirstHourStep::FoodSurplus => "foodSurplus",
            FirstHourStep::Script => "script",
            FirstHourStep::Trade => "trade",
        }
    }

    pub fn parse(name: &str) -> Option<FirstHourStep> {
        FIRST_HOUR_STEPS.into_iter().find(|s| s.name() == name)
    }

    /// Whether the world shows the step done now for the realm and its Player; `explored` tells
    /// whether the Player has explored a tile.
    pub fn seen(
        self,
        world: &WorldState,
        realm_id: &str,
        user_id: u64,
        explored: &dyn Fn(i32, i32) -> bool,
        size: i32,
    ) -> bool {
        match self {
            FirstHourStep::FindStone => seen::found_stone(world, explored),
            FirstHourStep::BuildAway => seen::away_workplace(world, realm_id, size),
            FirstHourStep::StorageAway => seen::storage_beside_far_workplace(world, realm_id, size),
            FirstHourStep::Academy => seen::has_academy(world, realm_id),
            FirstHourStep::Research => seen::began_research(world, realm_id),
            FirstHourStep::Pair => seen::has_pair(world, realm_id),
            FirstHourStep::FoodSurplus => seen::food_surplus(world, realm_id),
            // Only the script library tells (`scripts_to_look_up`, `wrote_one_of`).
            FirstHourStep::Script => false,
            FirstHourStep::Trade => seen::traded(world, user_id),
        }
    }
}

/// A Player's first-hour card: the steps ticked, in the card's order, and whether they hid it
/// for now (`FirstHour`). Unlike the first-day card it opens again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct FirstHour {
    pub done: Vec<FirstHourStep>,
    pub hidden: bool,
}

/// The steps not yet ticked on the card that the world shows done now, in the card's order.
pub fn newly_done(
    done: &[FirstHourStep],
    world: &WorldState,
    realm_id: &str,
    user_id: u64,
    explored: &dyn Fn(i32, i32) -> bool,
    size: i32,
) -> Vec<FirstHourStep> {
    FIRST_HOUR_STEPS
        .into_iter()
        .filter(|s| !done.contains(s) && s.seen(world, realm_id, user_id, explored, size))
        .collect()
}

/// A Player's first-hour card as kept.
pub fn read_first_hour(conn: &Connection, user_id: i64) -> rusqlite::Result<FirstHour> {
    let row: Option<(String, bool)> = conn
        .query_row(
            "SELECT first_hour_done, first_hour_hidden FROM users WHERE id = ?1",
            [user_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(match row {
        None => FirstHour { done: Vec::new(), hidden: true },
        Some((done, hidden)) => {
            FirstHour { done: done.split(',').filter_map(FirstHourStep::parse).collect(), hidden }
        }
    })
}

/// The library scripts the realm runs now, to look up for the Script step while it is open.
pub fn scripts_to_look_up(done: &[FirstHourStep], world: &WorldState, realm_id: &str) -> Vec<u64> {
    if done.contains(&FirstHourStep::Script) {
        return Vec::new();
    }
    seen::running_script_ids(world, realm_id)
}

/// Whether one of these scripts of the Player's library is one they wrote: their own, or their
/// version of a task's default once they edited it (`ScriptSummary`: `task`, `followsDefault`).
pub fn wrote_one_of(conn: &Connection, user_id: i64, ids: &[u64]) -> rusqlite::Result<bool> {
    let mut stmt = conn.prepare_cached(
        "SELECT EXISTS(SELECT 1 FROM scripts WHERE id = ?1 AND user_id = ?2 \
         AND (task IS NULL OR follows_default = 0))",
    )?;
    for id in ids {
        if stmt.query_row(params![*id as i64, user_id], |r| r.get::<_, bool>(0))? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Ticks `steps` on the Player's card, kept in the card's order. Answers the card when that
/// changed it, `None` when they were all ticked already.
pub fn mark_first_hour(
    conn: &Connection,
    user_id: i64,
    steps: &[FirstHourStep],
) -> rusqlite::Result<Option<FirstHour>> {
    let card = read_first_hour(conn, user_id)?;
    if steps.iter().all(|s| card.done.contains(s)) {
        return Ok(None);
    }
    let done: Vec<FirstHourStep> = FIRST_HOUR_STEPS
        .into_iter()
        .filter(|s| steps.contains(s) || card.done.contains(s))
        .collect();
    let names: Vec<&str> = done.iter().map(|s| s.name()).collect();
    conn.execute(
        "UPDATE users SET first_hour_done = ?1 WHERE id = ?2",
        params![names.join(","), user_id],
    )?;
    Ok(Some(FirstHour { done, hidden: card.hidden }))
}

/// The Player hid the card for now, or opened it again.
pub fn hide_first_hour(
    conn: &Connection,
    user_id: i64,
    hidden: bool,
) -> rusqlite::Result<FirstHour> {
    conn.execute(
        "UPDATE users SET first_hour_hidden = ?1 WHERE id = ?2",
        params![hidden, user_id],
    )?;
    read_first_hour(conn, user_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE users (id INTEGER PRIMARY KEY, first_hour_done TEXT DEFAULT '' NOT NULL,
             first_hour_hidden INTEGER DEFAULT 0 NOT NULL);
             INSERT INTO users (id) VALUES (1);",
        )
        .unwrap();
        conn
    }

    #[test]
    fn ticks_steps_in_the_cards_order_once() {
        let conn = db();
        let card = mark_first_hour(&conn, 1, &[FirstHourStep::Trade]).unwrap().unwrap();
        assert_eq!(card.done, [FirstHourStep::Trade]);
        let card = mark_first_hour(&conn, 1, &[FirstHourStep::Pair, FirstHourStep::Trade])
            .unwrap()
            .unwrap();
        assert_eq!(card.done, [FirstHourStep::Pair, FirstHourStep::Trade]);
        assert_eq!(mark_first_hour(&conn, 1, &[FirstHourStep::Pair]).unwrap(), None);
        assert_eq!(read_first_hour(&conn, 1).unwrap(), card);
    }

    #[test]
    fn hides_and_opens_again_keeping_what_is_ticked() {
        let conn = db();
        mark_first_hour(&conn, 1, &[FirstHourStep::FindStone]).unwrap();
        let hidden = hide_first_hour(&conn, 1, true).unwrap();
        assert!(hidden.hidden);
        assert_eq!(hidden.done, [FirstHourStep::FindStone]);
        assert!(!hide_first_hour(&conn, 1, false).unwrap().hidden);
    }

    #[test]
    fn a_script_counts_as_written_when_it_is_the_players_own_or_an_edited_default() {
        let conn = db();
        conn.execute_batch(
            "CREATE TABLE scripts (id INTEGER PRIMARY KEY, user_id INTEGER NOT NULL, task TEXT,
             follows_default INTEGER DEFAULT 0 NOT NULL);
             INSERT INTO scripts VALUES (1, 1, 'work', 1), (2, 1, 'build', 0), (3, 1, NULL, 0),
             (4, 2, NULL, 0);",
        )
        .unwrap();
        // Their version of the Work default, unedited; someone else's script.
        assert!(!wrote_one_of(&conn, 1, &[1, 4]).unwrap());
        // Their Build default once edited, and a script of their own.
        assert!(wrote_one_of(&conn, 1, &[1, 2]).unwrap());
        assert!(wrote_one_of(&conn, 1, &[3]).unwrap());
    }

    #[test]
    fn an_unknown_player_has_a_hidden_empty_card() {
        assert_eq!(read_first_hour(&db(), 9).unwrap(), FirstHour { done: vec![], hidden: true });
    }
}
