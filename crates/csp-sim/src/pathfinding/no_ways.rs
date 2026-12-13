//! The asks that ended with no way (#1839). A search is the same each time while the roads and walls
//! stand as they are, and one that finds nothing is the dearest there is: it goes on until every way
//! is past the detour limit. So an ask that found none is remembered until a road or wall changes,
//! and asked again it is answered at once. Scratch memory, as the searches are.

use rustc_hash::FxHashSet;

use super::{PathOptions, Point};
use csp_shared::world::UpSide;

/// How many asks are kept at most; past it they start over, so a world whose roads and walls never
/// change keeps no endless list.
const MOST: usize = 4096;

/// An ask by all its answer goes by, besides the roads and walls.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Ask {
    from: Point,
    to: Point,
    /// Which of the finder's cost tables it goes by.
    table: usize,
    realm_id: Option<String>,
    on_walls: bool,
    near: bool,
    up: Option<UpSide>,
}

impl Ask {
    /// The ask between two tiles of the map; none for one to an `area`, which is not remembered.
    pub(super) fn of(from: Point, to: Point, table: usize, options: &PathOptions) -> Option<Ask> {
        let PathOptions { realm_id, on_walls, near, area, up } = options;
        area.is_none().then(|| Ask {
            from,
            to,
            table,
            realm_id: realm_id.clone(),
            on_walls: *on_walls,
            near: *near,
            up: *up,
        })
    }
}

/// The asks that found no way since the roads or walls last changed.
#[derive(Default)]
pub(super) struct NoWays {
    asks: FxHashSet<Ask>,
    /// How often the roads or walls changed: a search begun before the last change says nothing of
    /// how they stand now.
    pub(super) changes: u64,
}

impl NoWays {
    /// The roads or walls changed: there may be a way now.
    pub(super) fn forget(&mut self) {
        self.asks.clear();
        self.changes += 1;
    }

    /// Whether this ask is known to have no way.
    pub(super) fn has(&self, ask: Option<&Ask>) -> bool {
        ask.is_some_and(|a| self.asks.contains(a))
    }

    /// An ask made at `changes` found no way.
    pub(super) fn add(&mut self, ask: Option<Ask>, changes: u64) {
        let Some(ask) = ask.filter(|_| changes == self.changes) else { return };
        if self.asks.len() >= MOST {
            self.asks.clear();
        }
        self.asks.insert(ask);
    }
}
