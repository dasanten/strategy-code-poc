//! What others ask `Walking` about ways: one for a road crew (`way`), and whether a resident's own
//! walk found none (`no_way`).

use std::collections::{HashMap, HashSet};

use csp_shared::time::TICKS_PER_GAME_HOUR;
use csp_shared::world::Resident;

use csp_shared::terrain::{is_passable_terrain, TerrainMap};
use csp_shared::world::{RealmEventWhat, WorldState};

use super::{target_of, Walking};
use crate::events::record_event;
use crate::pathfinding::{PathOptions, PathResult, Point, WALKING_COSTS};
use crate::queries::npc_gates::{gates_shut, gates_shut_by, gates_shut_to};
use crate::running::moving;
use crate::storing::end_order;
use crate::walls::wall_side;
use crate::walls::walled_in;

/// Whether a tile is shut in by walls on `terrain` (`walled_in`).
fn walled_on<'a>(
    world: &'a WorldState,
    terrain: &'a TerrainMap,
) -> impl Fn((i32, i32)) -> bool + 'a {
    |to| walled_in(world, terrain.size, |t| is_passable_terrain(terrain.tiles[t]), to)
}

/// Why a resident can't walk to (x, y) on `terrain`, if an NPC city's gates shut to them there
/// (`gates_shut_to`; #1878).
pub(super) fn gates_shut_on(
    world: &WorldState,
    terrain: &TerrainMap,
    r: &Resident,
    to: (f64, f64),
) -> Option<String> {
    gates_shut_to(world, terrain.size, walled_on(world, terrain), r, (to.0 as i32, to.1 as i32))
}

/// Ends resident `i`'s moving order, which found no way to where it goes: if an NPC city's gates
/// shut to them there, saying so as the reason and in the realm log (`CONTEXT.md`: NPC city;
/// #1878).
pub(super) fn end_without_way(world: &mut WorldState, terrain: &TerrainMap, i: usize) {
    let r = &world.residents[i];
    let to = moving(r.order.as_ref()).and_then(|g| target_of(world, g.to));
    let to = to.map(|(x, y)| (x as i32, y as i32));
    let Some(city) =
        to.and_then(|to| gates_shut_by(world, terrain.size, walled_on(world, terrain), r, to))
    else {
        return end_order(world, i, Some("no way".into()));
    };
    let what = RealmEventWhat::GatesShut {
        resident_id: r.id.clone(),
        name: r.name.clone(),
        city_id: city.id.clone(),
        city: city.name.clone(),
    };
    let (owner, why) = (r.owner.clone(), gates_shut(&city.name));
    end_order(world, i, Some(why));
    record_event(world, owner.as_deref(), what);
}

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

/// Who was told there is no way, from where, to where and when (bug #1839). Each resident's own:
/// the pathfinder's memory of failed asks (`NoWays`) is wiped by any gate that opens anywhere, often
/// before a long search ends. Scratch memory, as the searches are: lost on a restart, they ask anew.
#[derive(Default)]
pub(super) struct NoWayTold {
    tick: u64,
    told: HashMap<String, Vec<Told>>,
}

struct Told {
    from: Point,
    to: Point,
    tick: u64,
}

impl NoWayTold {
    /// A tick's planning begins: what is older than a game hour no longer counts.
    pub(super) fn turn(&mut self, tick: u64) {
        if tick != self.tick {
            self.tick = tick;
            self.told.retain(|_, told| {
                told.retain(|t| tick.saturating_sub(t.tick) < TICKS_PER_GAME_HOUR as u64);
                !told.is_empty()
            });
        }
    }

    /// A resident asks for a way: what they were told of it before no longer counts.
    pub(super) fn asks(&mut self, id: &str, to: Point) {
        if let Some(told) = self.told.get_mut(id) {
            told.retain(|t| t.to != to);
        }
    }

    /// A walk of theirs on foot ended with no way.
    pub(super) fn add(&mut self, r: &Resident, to: Point) {
        let told = Told { from: (r.x as i32, r.y as i32), to, tick: self.tick };
        self.told.entry(r.id.clone()).or_default().push(told);
    }

    fn has(&self, id: &str, from: Point, to: Point) -> bool {
        self.told.get(id).is_some_and(|told| told.iter().any(|t| (t.from, t.to) == (from, to)))
    }

    /// As `has`, told in the last tick moved.
    fn has_just(&self, id: &str, from: Point, to: Point) -> bool {
        let just = |t: &Told| t.tick == self.tick && (t.from, t.to) == (from, to);
        self.told.get(id).is_some_and(|told| told.iter().any(just))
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

    /// Whether a resident's own last walk on foot from where they stand to `to` ended with no way,
    /// within the last game hour.
    pub fn no_way(&self, r: &Resident, to: Point) -> bool {
        r.riding.is_none() && self.told.has(&r.id, (r.x as i32, r.y as i32), to)
    }

    /// As `no_way`, told in the last tick. For what is looked at each tick: an answer kept longer is
    /// lost on a restart, and the world would go on otherwise than without one (#1856).
    pub fn just_no_way(&self, r: &Resident, to: Point) -> bool {
        r.riding.is_none() && self.told.has_just(&r.id, (r.x as i32, r.y as i32), to)
    }
}
