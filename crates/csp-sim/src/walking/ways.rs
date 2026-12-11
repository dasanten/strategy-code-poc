//! What others ask `Walking` about ways: one for a road crew (`way`), and whether a resident's own
//! walk found none (`no_way`).

use std::collections::HashSet;

use csp_shared::world::Resident;

use super::Walking;
use crate::pathfinding::{PathOptions, PathResult, Point, WALKING_COSTS};
use crate::walls::wall_side;

/// How a resident's own moving orders ask for a way: on foot (`walking`) also over their walls and
/// from up on a wall walk (`CONTEXT.md`: Wall walk); with `near`, only into contact with the goal.
pub(super) fn options_of(r: &Resident, walking: bool, near: bool) -> PathOptions {
    PathOptions {
        realm_id: wall_side(r).map(str::to_string),
        on_walls: walking,
        near,
        area: None,
        up: r.up.filter(|_| walking),
    }
}

impl Walking {
    /// The way someone of `side` would walk between two tiles, through their own gates and not
    /// over walls (`way`); with `area`, only as far as the first of its tiles. Ask again until it
    /// is settled; a settled answer is handed out once.
    pub fn way(
        &mut self,
        key: &str,
        from: Point,
        to: Point,
        side: Option<&str>,
        area: Option<HashSet<usize>>,
    ) -> PathResult {
        let id = format!("way:{key}");
        if let Some(result) = self.finder.result(&id) {
            return result;
        }
        let options = PathOptions {
            realm_id: side.map(str::to_string),
            on_walls: false,
            near: false,
            area,
            up: None,
        };
        self.finder.request(&id, from, to, &WALKING_COSTS, options);
        // One known to have no way is settled at once.
        self.finder.result(&id).unwrap_or(PathResult::Searching)
    }

    /// Whether a walk from where a resident stands to `to` was asked for and found no way, as the
    /// roads and walls stand now. False for one nobody asked for yet.
    pub fn no_way(&self, r: &Resident, to: Point) -> bool {
        let from = (r.x as i32, r.y as i32);
        r.riding.is_none()
            && self.finder.found_none(from, to, &WALKING_COSTS, &options_of(r, true, false))
    }
}
