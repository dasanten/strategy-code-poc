//! Lookups the server builds once a tick instead of scanning the world's lists inside per-resident
//! and per-action loops (Epic 49). Scratch memory like the pathfinder's: never saved, never world
//! state (ADR 0006). Each lookup gives the same answer as the scan it replaces.
//!
//! The index holds no reference to the world (ADR 0030: no entity holds a reference to another),
//! only positions in its lists, so the tick can keep it while it changes the world: every lookup
//! takes the world, and an id lookup checks the id at the position it remembers, scanning when the
//! list has changed under it. What it was built from is its [`Revision`]; the tick builds a new
//! index when that changes ([`world_index`]).
mod kept;

use std::cell::{OnceCell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use csp_shared::footprint::{covers, LARGEST_SIDE};
use csp_shared::terrain::wrap;
use csp_shared::world::{
    Building, BuildingKind, Carriage, City, Good, Horse, Resident, WorldState,
};
use rustc_hash::FxHasher;

use crate::queries::building::{road_tiles, SHARES_A_TILE};
use crate::queries::names::placed;

pub use kept::*;

/// What an index was built from (`revisionOf`): which world, the tick, the length of each list it reads, and
/// each alliance's leader and army and each contract's hirer, residents and start. The
/// TypeScript also notices a list replaced by one of the same length (by identity); a step that
/// filters a list here and pushes to it within the same tick builds the index again itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Revision(u64);

impl Revision {
    /// The world's revision now.
    pub fn of(world: &WorldState) -> Self {
        let mut h = DefaultHasher::new();
        world.which.number().hash(&mut h);
        world.tick.hash(&mut h);
        for n in [
            world.residents.len(),
            world.buildings.len(),
            world.carriages.len(),
            world.horses.len(),
            world.alliances.len(),
            world.contracts.len(),
        ] {
            n.hash(&mut h);
        }
        for a in &world.alliances {
            a.leader_id.hash(&mut h);
            for p in &a.army {
                p.id.hash(&mut h);
            }
            a.army.len().hash(&mut h);
        }
        for c in &world.contracts {
            c.started_at.map(f64::to_bits).hash(&mut h);
            c.hirer_id.hash(&mut h);
            c.resident_ids.hash(&mut h);
        }
        Revision(h.finish())
    }
}

/// The world's entities by id and by tile, who commands each resident and the finished roads,
/// as of when it was built (`WorldIndex`). Parts are built the first time they are asked for.
#[derive(Debug)]
pub struct WorldIndex {
    size: i32,
    revision: Revision,
    carriages: OnceCell<HashMap<String, usize>>,
    commanders: OnceCell<HashMap<String, String>>,
    roads: RefCell<Option<Rc<HashSet<usize>>>>,
}

/// Positions by id; the first with an id wins, as `find` would.
fn by_id<'a>(ids: impl Iterator<Item = &'a String>) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    for (i, id) in ids.enumerate() {
        out.entry(id.clone()).or_insert(i);
    }
    out
}

/// The item at the remembered position if it still has the id; else, the list having changed
/// under the index or the id being nobody's, the first with it.
fn lookup<'w, T>(
    list: &'w [T],
    positions: &HashMap<String, usize>,
    id: &str,
    id_of: impl Fn(&T) -> &str,
) -> Option<&'w T> {
    match positions.get(id).and_then(|&i| list.get(i)) {
        Some(x) if id_of(x) == id => Some(x),
        _ => list.iter().find(|x| id_of(x) == id),
    }
}

impl WorldIndex {
    /// An index of `world` on a map `size` tiles across, its parts built when first asked for.
    pub fn new(world: &WorldState, size: i32) -> Self {
        WorldIndex {
            size,
            revision: Revision::of(world),
            carriages: OnceCell::new(),
            commanders: OnceCell::new(),
            roads: RefCell::new(None),
        }
    }

    /// Whether the world is as the index was built from it (`sameRevision`).
    pub fn is_current(&self, world: &WorldState) -> bool {
        self.revision == Revision::of(world)
    }

    /// The map's size the index was built for.
    pub fn size(&self) -> i32 {
        self.size
    }

    /// The resident with this id (`residentById`): through the positions kept across ticks
    /// ([`resident_index`]), not a map of every id built again each tick (T89.6).
    pub fn resident_by_id<'w>(&self, world: &'w WorldState, id: &str) -> Option<&'w Resident> {
        resident_index(world, id).map(|i| &world.residents[i])
    }

    /// The building with this id (`buildingById`), as [`building_by_id`] finds it.
    pub fn building_by_id<'w>(&self, world: &'w WorldState, id: &str) -> Option<&'w Building> {
        building_by_id(world, id)
    }

    /// The carriage with this id (`carriageById`).
    pub fn carriage_by_id<'w>(&self, world: &'w WorldState, id: &str) -> Option<&'w Carriage> {
        let positions = self.carriages.get_or_init(|| by_id(world.carriages.iter().map(|k| &k.id)));
        lookup(&world.carriages, positions, id, |k| &k.id)
    }

    /// The horse with this id (`horseById`).
    pub fn horse_by_id<'w>(&self, world: &'w WorldState, id: &str) -> Option<&'w Horse> {
        horse_index(world, id).map(|i| &world.horses[i])
    }

    /// The building standing on (x, y), as `buildingAt` finds it: the first in the world's order
    /// whose footprint covers the tile, roads and carriage sites aside.
    pub fn building_at<'w>(&self, world: &'w WorldState, x: i32, y: i32) -> Option<&'w Building> {
        let on = building_indices_covering(world, x, y, self.size);
        on.into_iter().map(|i| &world.buildings[i]).find(|b| !SHARES_A_TILE.contains(&b.kind))
    }

    /// The realm whose orders the resident takes, as `commanderOf` answers it: the alliance
    /// leader's while handed over to its army, the hirer's while a started contract rents them
    /// out, their own realm's otherwise. The armies and contracts are gone through once; the
    /// owner is read live.
    pub fn commander_of(
        &self,
        world: &WorldState,
        id: &str,
        owner: Option<&str>,
    ) -> Option<String> {
        self.commander_ref(world, id, owner).map(str::to_string)
    }

    /// Where the residents stand whose orders one of `realms` takes over from their own: lent to an
    /// alliance's army or rented out.
    pub fn commanded_by(&self, world: &WorldState, realms: &[String]) -> Vec<usize> {
        let lent = self.commanders(world).iter().filter(|(_, by)| realms.contains(by));
        lent.filter_map(|(id, _)| resident_index(world, id)).collect()
    }

    /// [`Self::commander_of`] without copying the id, for a check made of every resident.
    pub fn commander_ref<'a>(
        &'a self,
        world: &WorldState,
        id: &str,
        owner: Option<&'a str>,
    ) -> Option<&'a str> {
        self.commanders(world).get(id).map(String::as_str).or(owner)
    }

    /// Who commands those lent to an army or rented out, by their id.
    fn commanders(&self, world: &WorldState) -> &HashMap<String, String> {
        self.commanders.get_or_init(|| {
            // An alliance army before a contract, and the first of each, as `commanderOf` finds
            // them.
            let mut commanders = HashMap::new();
            for a in &world.alliances {
                for p in &a.army {
                    commanders.entry(p.id.clone()).or_insert_with(|| a.leader_id.clone());
                }
            }
            for c in &world.contracts {
                if c.started_at.is_some() {
                    for id in &c.resident_ids {
                        commanders.entry(id.clone()).or_insert_with(|| c.hirer_id.clone());
                    }
                }
            }
            commanders
        })
    }

    /// The tiles with a finished road, as `roadTiles` gives them. Road sites finish only as the
    /// world resolves building, after everyone has walked, and the tick turns right after:
    /// within one tick the roads asked for before then stay true.
    pub fn roads(&self, world: &WorldState) -> Rc<HashSet<usize>> {
        self.roads.borrow_mut().get_or_insert_with(|| Rc::new(road_tiles(world, self.size))).clone()
    }
}

/// Where each id was last found in one of the world's lists. Scratch like the index above: it
/// holds positions, never the world, and every answer is checked against the list it is asked
/// about, so a list that changed under it, or another world on the same thread, only costs a scan.
#[derive(Default)]
struct Positions {
    /// The place in the list by the hash of the id.
    at: rustc_hash::FxHashMap<u64, u32>,
    /// The list every place was last read from, if it was.
    whole: Option<ListStamp>,
    /// How many ids had to be scanned for since.
    scanned: u32,
}

/// After this many scans the whole list is read, so that a step asking for many it never asked for
/// before scans for few of them.
const SCANS_MOST: u32 = 8;

/// How far around a remembered place, and from the end of the list, an id is looked for.
const NEAR: usize = 64;

thread_local! {
    static BUILDING_POSITIONS: RefCell<Positions> = RefCell::default();
    static RESIDENT_POSITIONS: RefCell<Positions> = RefCell::default();
    static PILE_POSITIONS: RefCell<Positions> = RefCell::default();
    static CITY_POSITIONS: RefCell<Positions> = RefCell::default();
    static NODE_POSITIONS: RefCell<Positions> = RefCell::default();
    static HORSE_POSITIONS: RefCell<Positions> = RefCell::default();
}

/// The position of the item with this id, as `list.iter().position(|x| x.id == id)` finds it
/// (T89.6): the remembered position if the item there still has the id, else near it or among the
/// newest, else the scan, which is then remembered. Ids are unique in each list (they come from
/// `nextId`), so the item at a remembered position with the id is the first with it.
fn position_by_id<T>(
    positions: &'static std::thread::LocalKey<RefCell<Positions>>,
    world: &WorldState,
    list: &[T],
    id: &str,
    id_of: impl Fn(&T) -> &str,
) -> Option<usize> {
    let hash_of = |id: &str| {
        let mut h = FxHasher::default();
        id.hash(&mut h);
        h.finish()
    };
    let key = hash_of(id);
    let is = |i: usize| id_of(&list[i]) == id;
    positions.with(|p| {
        let mut p = p.borrow_mut();
        if let Some(&i) = p.at.get(&key) {
            let i = i as usize;
            if i < list.len() && is(i) {
                return Some(i);
            }
            // What was removed before it moved it down a few places: look there before everywhere.
            if let Some(j) = (i.saturating_sub(NEAR)..i.min(list.len())).rev().find(|&j| is(j)) {
                p.at.insert(key, j as u32);
                return Some(j);
            }
        }
        if let Some(j) = (list.len().saturating_sub(NEAR)..list.len()).rev().find(|&j| is(j)) {
            p.at.insert(key, j as u32);
            return Some(j);
        }
        let stamp = list_stamp(world, list, |x, h| id_of(x).hash(h));
        if p.whole != Some(stamp) && p.scanned < SCANS_MOST {
            p.scanned += 1;
            let i = list.iter().position(|x| id_of(x) == id)?;
            p.at.insert(key, i as u32);
            return Some(i);
        }
        // One remembered after the whole list was read and not there any more: the list changed in
        // place, which nothing is meant to do.
        if p.whole != Some(stamp) || p.at.contains_key(&key) {
            p.at.clear();
            p.at.extend(list.iter().enumerate().rev().map(|(i, x)| (hash_of(id_of(x)), i as u32)));
            p.whole = Some(stamp);
            p.scanned = 0;
        }
        let found = p.at.get(&key).map(|&i| i as usize).filter(|&i| i < list.len() && is(i));
        debug_assert!(
            found == list.iter().position(|x| id_of(x) == id),
            "{id} took another's place in its list, which only has items removed and added"
        );
        found
    })
}

/// Where the building with this id is in `world.buildings`, as scanning for it would find it,
/// without comparing every building's id each time.
pub fn building_index(world: &WorldState, id: &str) -> Option<usize> {
    position_by_id(&BUILDING_POSITIONS, world, &world.buildings, id, |b| &b.id)
}

/// The building with this id, as `world.buildings.iter().find(|b| b.id == id)` finds it.
pub fn building_by_id<'w>(world: &'w WorldState, id: &str) -> Option<&'w Building> {
    building_index(world, id).map(|i| &world.buildings[i])
}

/// Where the resident with this id is in `world.residents`, as scanning for them would find it.
pub fn resident_index(world: &WorldState, id: &str) -> Option<usize> {
    position_by_id(&RESIDENT_POSITIONS, world, &world.residents, id, |r| &r.id)
}

/// Where the city with this id is in `world.cities`.
pub fn city_index(world: &WorldState, id: &str) -> Option<usize> {
    position_by_id(&CITY_POSITIONS, world, &world.cities, id, |c| &c.id)
}

/// Where the pile with this id is in `world.piles`.
pub fn pile_index(world: &WorldState, id: &str) -> Option<usize> {
    position_by_id(&PILE_POSITIONS, world, &world.piles, id, |p| &p.id)
}

/// Where the node with this id is in `world.nodes`.
pub fn node_index(world: &WorldState, id: &str) -> Option<usize> {
    position_by_id(&NODE_POSITIONS, world, &world.nodes, id, |n| &n.id)
}

/// Where the horse with this id is in `world.horses`.
pub fn horse_index(world: &WorldState, id: &str) -> Option<usize> {
    position_by_id(&HORSE_POSITIONS, world, &world.horses, id, |h| &h.id)
}

/// The resident with this id, as `world.residents.iter().find(|r| r.id == id)` finds them.
pub fn resident_by_id<'w>(world: &'w WorldState, id: &str) -> Option<&'w Resident> {
    resident_index(world, id).map(|i| &world.residents[i])
}

/// The city with this id.
pub fn city_by_id<'w>(world: &'w WorldState, id: &str) -> Option<&'w csp_shared::world::City> {
    city_index(world, id).map(|i| &world.cities[i])
}

/// The pile with this id.
pub fn pile_by_id<'w>(world: &'w WorldState, id: &str) -> Option<&'w csp_shared::world::Pile> {
    pile_index(world, id).map(|i| &world.piles[i])
}

/// The node with this id.
pub fn node_by_id<'w>(
    world: &'w WorldState,
    id: &str,
) -> Option<&'w csp_shared::world::ResourceNode> {
    node_index(world, id).map(|i| &world.nodes[i])
}

/// The horse with this id.
pub fn horse_by_id<'w>(world: &'w WorldState, id: &str) -> Option<&'w csp_shared::world::Horse> {
    horse_index(world, id).map(|i| &world.horses[i])
}

/// The city with this id, to change.
pub fn city_mut<'w>(
    world: &'w mut WorldState,
    id: &str,
) -> Option<&'w mut csp_shared::world::City> {
    city_index(world, id).map(|i| &mut world.cities[i])
}

/// The pile with this id, to change.
pub fn pile_mut<'w>(
    world: &'w mut WorldState,
    id: &str,
) -> Option<&'w mut csp_shared::world::Pile> {
    pile_index(world, id).map(|i| &mut world.piles[i])
}

/// The node with this id, to change.
pub fn node_mut<'w>(
    world: &'w mut WorldState,
    id: &str,
) -> Option<&'w mut csp_shared::world::ResourceNode> {
    node_index(world, id).map(|i| &mut world.nodes[i])
}

/// The horse with this id, to change.
pub fn horse_mut<'w>(
    world: &'w mut WorldState,
    id: &str,
) -> Option<&'w mut csp_shared::world::Horse> {
    horse_index(world, id).map(|i| &mut world.horses[i])
}

/// The building with this id, to change.
pub fn building_mut<'w>(
    world: &'w mut WorldState,
    id: &str,
) -> Option<&'w mut csp_shared::world::Building> {
    building_index(world, id).map(|i| &mut world.buildings[i])
}

/// The resident with this id, to change.
pub fn resident_mut<'w>(
    world: &'w mut WorldState,
    id: &str,
) -> Option<&'w mut csp_shared::world::Resident> {
    resident_index(world, id).map(|i| &mut world.residents[i])
}

/// The world's index, built again only when its revision has changed since it was last built
/// (`worldIndex`), so nobody has to remember to throw it away. `slot` is the tick's scratch.
pub fn world_index<'s>(
    slot: &'s mut Option<WorldIndex>,
    world: &WorldState,
    size: i32,
) -> &'s WorldIndex {
    let stale = slot.as_ref().is_none_or(|i| i.size != size || !i.is_current(world));
    if stale {
        *slot = Some(WorldIndex::new(world, size));
    }
    slot.as_ref().expect("just built")
}
