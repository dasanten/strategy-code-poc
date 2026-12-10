//! Lookups the server builds once a tick instead of scanning the world's lists inside per-resident
//! and per-action loops (Epic 49). Scratch memory like the pathfinder's: never saved, never world
//! state (ADR 0006). Each lookup gives the same answer as the scan it replaces.
//!
//! The index holds no reference to the world (ADR 0030: no entity holds a reference to another),
//! only positions in its lists, so the tick can keep it while it changes the world: every lookup
//! takes the world, and an id lookup checks the id at the position it remembers, scanning when the
//! list has changed under it. What it was built from is its [`Revision`]; the tick builds a new
//! index when that changes ([`world_index`]).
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

/// What an index was built from (`revisionOf`): the tick, the length of each list it reads, and
/// each alliance's leader and army and each contract's hirer, residents and start. The
/// TypeScript also notices a list replaced by one of the same length (by identity); a step that
/// filters a list here and pushes to it within the same tick builds the index again itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Revision(u64);

impl Revision {
    /// The world's revision now.
    pub fn of(world: &WorldState) -> Self {
        let mut h = DefaultHasher::new();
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
        let stamp = list_stamp(list, |x, h| id_of(x).hash(h));
        if p.whole != Some(stamp) && p.scanned < SCANS_MOST {
            p.scanned += 1;
            let i = list.iter().position(|x| id_of(x) == id)?;
            p.at.insert(key, i as u32);
            return Some(i);
        }
        if p.whole != Some(stamp) {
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
    position_by_id(&BUILDING_POSITIONS, &world.buildings, id, |b| &b.id)
}

/// The building with this id, as `world.buildings.iter().find(|b| b.id == id)` finds it.
pub fn building_by_id<'w>(world: &'w WorldState, id: &str) -> Option<&'w Building> {
    building_index(world, id).map(|i| &world.buildings[i])
}

/// Where the resident with this id is in `world.residents`, as scanning for them would find it.
pub fn resident_index(world: &WorldState, id: &str) -> Option<usize> {
    position_by_id(&RESIDENT_POSITIONS, &world.residents, id, |r| &r.id)
}

/// Where the city with this id is in `world.cities`.
pub fn city_index(world: &WorldState, id: &str) -> Option<usize> {
    position_by_id(&CITY_POSITIONS, &world.cities, id, |c| &c.id)
}

/// Where the pile with this id is in `world.piles`.
pub fn pile_index(world: &WorldState, id: &str) -> Option<usize> {
    position_by_id(&PILE_POSITIONS, &world.piles, id, |p| &p.id)
}

/// Where the node with this id is in `world.nodes`.
pub fn node_index(world: &WorldState, id: &str) -> Option<usize> {
    position_by_id(&NODE_POSITIONS, &world.nodes, id, |n| &n.id)
}

/// Where the horse with this id is in `world.horses`.
pub fn horse_index(world: &WorldState, id: &str) -> Option<usize> {
    position_by_id(&HORSE_POSITIONS, &world.horses, id, |h| &h.id)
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

// ---------------------------------------------------------------------------------------------
// Buildings by city and by tile.
//
// Most of a grown world's buildings are roads of no city, and a tick asks for a city's buildings,
// or for what stands on a tile, thousands of times: scanning `world.buildings` for each answer
// was most of a tick. These lookups read the list in one pass and keep where things stand while
// the list stays the same (`ListStamp`), from tick to tick: a building added goes to its end
// with a new id, and one removed shortens it. A building's site and ruin are read from the world
// each time, never from here.
//
// Three changes show in none of that: a building's `city_id` set in place (`update_city_membership`,
// `found_city`), its kind (a storage become a warehouse) and, in tests, a building moved in place or swapped for another with no new id.
// Whoever does either calls [`forget_building_lookups`]. Debug builds compare every answer with
// the scan it replaces and panic on a difference, so a test that needs the call says so.

/// What a building lookup was read from: the list of buildings ([`ListStamp`]), how often the
/// lookups were forgotten, and the map's size.
pub type LookupStamp = (ListStamp, u64, i32);

/// Which list this is, as far as one that only has items taken out and new ones put at its end can
/// tell: where it is, how long, and its first and last item. One added takes a new id.
pub type ListStamp = (usize, usize, u64);

/// The stamp of a list; `hash` feeds in what tells its items apart.
pub fn list_stamp<T>(list: &[T], hash: impl Fn(&T, &mut FxHasher)) -> ListStamp {
    let mut h = FxHasher::default();
    for x in list.first().into_iter().chain(list.last()) {
        hash(x, &mut h);
    }
    (list.as_ptr() as usize, list.len(), h.finish())
}

/// What the lookups of the world's buildings go by: the same while none is added, removed or
/// changes city, place or kind ([`forget_building_lookups`]).
pub fn lookup_stamp(world: &WorldState, size: i32) -> LookupStamp {
    let list = list_stamp(&world.buildings, |b, h| {
        (&b.id, b.x.to_bits(), b.y.to_bits()).hash(h);
    });
    (list, FORGOTTEN.with(std::cell::Cell::get), size)
}

/// Where each city's buildings stand in `world.buildings`.
#[derive(Default)]
struct BuildingsByCity {
    stamp: Option<LookupStamp>,
    of: rustc_hash::FxHashMap<Box<str>, Rc<[u32]>>,
}

/// No building: the end of a tile's chain in [`BuildingsByTile`].
const NO_BUILDING: u32 = u32::MAX;

/// Where the buildings stand in `world.buildings` by north-west tile, on a map of the stamp's
/// size.
#[derive(Default)]
struct BuildingsByTile {
    stamp: Option<LookupStamp>,
    /// The first building in the world's order whose north-west tile this is.
    first: rustc_hash::FxHashMap<(i32, i32), u32>,
    /// For the building at each position, the next one with the same north-west tile.
    next: Vec<u32>,
}

thread_local! {
    static BUILDINGS_BY_CITY: RefCell<BuildingsByCity> = RefCell::default();
    static BUILDINGS_BY_TILE: RefCell<BuildingsByTile> = RefCell::default();
    static BUILDINGS_BY_KIND: RefCell<BuildingsByKind> = RefCell::default();
    static FORGOTTEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Where the buildings of each kind stand in `world.buildings`.
#[derive(Default)]
struct BuildingsByKind {
    stamp: Option<LookupStamp>,
    of: rustc_hash::FxHashMap<BuildingKind, Rc<[u32]>>,
}

/// Forgets where the world's buildings stand, for a step that changes a building's `city_id`, kind or
/// place without adding or removing one (see above).
pub fn forget_building_lookups() {
    crate::resting::reaches::places_changed();
    FORGOTTEN.with(|n| n.set(n.get() + 1));
}

/// What to do about an answer that differs from the scan's, for the debug check's message.
#[cfg(debug_assertions)]
const STALE: &str = "changed in place since the building lookups were read: \
     call world_index::forget_building_lookups() after changing it";

/// The city's buildings with where they stand in `world.buildings`, sites and ruins included, in
/// the world's order: what `world.buildings.iter().enumerate().filter(|(_, b)| b.city_id == city_id)`
/// gives, without going through the buildings of every other city and of none.
pub fn buildings_of_city<'w, 'c>(
    world: &'w WorldState,
    city_id: &'c str,
) -> impl Iterator<Item = (usize, &'w Building)> + use<'w, 'c> {
    let stamp = lookup_stamp(world, 0);
    let positions: Rc<[u32]> = BUILDINGS_BY_CITY.with(|l| {
        let mut l = l.borrow_mut();
        if l.stamp != Some(stamp) {
            let mut of: rustc_hash::FxHashMap<&str, Vec<u32>> = Default::default();
            for (i, b) in world.buildings.iter().enumerate() {
                if let Some(id) = &b.city_id {
                    of.entry(id.as_str()).or_default().push(i as u32);
                }
            }
            l.of = of.into_iter().map(|(id, at)| (id.into(), at.into())).collect();
            l.stamp = Some(stamp);
        }
        l.of.get(city_id).cloned().unwrap_or_else(|| Rc::from(Vec::new()))
    });
    #[cfg(debug_assertions)]
    {
        let scan = world.buildings.iter().enumerate();
        let scan = scan.filter(|(_, b)| b.city_id.as_deref() == Some(city_id)).map(|(i, _)| i);
        assert!(
            positions.iter().map(|&i| i as usize).eq(scan),
            "the buildings of {city_id} {STALE}"
        );
    }
    (0..positions.len()).filter_map(move |n| {
        let i = positions[n] as usize;
        let b = world.buildings.get(i)?;
        (b.city_id.as_deref() == Some(city_id)).then_some((i, b))
    })
}

/// The city's buildings, as [`buildings_of_city`] gives them, without where they stand.
pub fn city_buildings<'w, 'c>(
    world: &'w WorldState,
    city_id: &'c str,
) -> impl Iterator<Item = &'w Building> + use<'w, 'c> {
    buildings_of_city(world, city_id).map(|(_, b)| b)
}

/// Where the buildings that are the city's or among its workplaces stand in `world.buildings`, in
/// the world's order.
pub fn buildings_and_workplaces(world: &WorldState, city: &City) -> Vec<usize> {
    let mut out: Vec<usize> = buildings_of_city(world, &city.id).map(|(i, _)| i).collect();
    out.extend(city.workplace_ids.iter().flatten().filter_map(|id| building_index(world, id)));
    out.sort_unstable();
    out.dedup();
    out
}

#[derive(Default)]
struct NodesByGood {
    stamp: Option<ListStamp>,
    of: rustc_hash::FxHashMap<Good, Rc<[u32]>>,
}

/// The resource nodes that yield `good`, in the world's order, without going through the others.
pub fn nodes_of_good(
    world: &WorldState,
    good: Good,
) -> impl Iterator<Item = &csp_shared::world::ResourceNode> {
    thread_local! {
        static NODES: RefCell<NodesByGood> = RefCell::default();
    }
    let yields = |n: &csp_shared::world::ResourceNode| crate::queries::building::node_good(n.kind);
    let stamp = list_stamp(&world.nodes, |n, h| n.id.hash(h));
    let at = NODES.with(|l| {
        let mut l = l.borrow_mut();
        if l.stamp != Some(stamp) {
            let mut of: rustc_hash::FxHashMap<Good, Vec<u32>> = Default::default();
            for (i, n) in world.nodes.iter().enumerate() {
                of.entry(yields(n)).or_default().push(i as u32);
            }
            l.of = of.into_iter().map(|(good, at)| (good, at.into())).collect();
            l.stamp = Some(stamp);
        }
        l.of.get(&good).cloned().unwrap_or_else(|| Rc::from(Vec::new()))
    });
    #[cfg(debug_assertions)]
    {
        let scan = world.nodes.iter().enumerate().filter(|(_, n)| yields(n) == good);
        assert!(
            at.iter().map(|&i| i as usize).eq(scan.map(|(i, _)| i)),
            "a node changed its kind in place, which nothing but a new world does"
        );
    }
    (0..at.len()).map(move |n| &world.nodes[at[n] as usize])
}

/// The buildings of one of `kinds` with where they stand in `world.buildings`, kind by kind, each in
/// the world's order, sites and ruins included: without going through all the others.
pub fn buildings_of_kinds<'w>(
    world: &'w WorldState,
    kinds: &[BuildingKind],
) -> impl Iterator<Item = (usize, &'w Building)> + use<'w> {
    let stamp = lookup_stamp(world, 0);
    let found: Vec<Rc<[u32]>> = BUILDINGS_BY_KIND.with(|l| {
        let mut l = l.borrow_mut();
        if l.stamp != Some(stamp) {
            let mut of: rustc_hash::FxHashMap<BuildingKind, Vec<u32>> = Default::default();
            for (i, b) in world.buildings.iter().enumerate() {
                of.entry(b.kind).or_default().push(i as u32);
            }
            l.of = of.into_iter().map(|(kind, at)| (kind, at.into())).collect();
            l.stamp = Some(stamp);
        }
        kinds.iter().filter_map(|k| l.of.get(k).cloned()).collect()
    });
    #[cfg(debug_assertions)]
    {
        let all = world.buildings.iter().filter(|b| kinds.contains(&b.kind)).count();
        let right = found
            .iter()
            .flat_map(|at| at.iter())
            .all(|&i| world.buildings.get(i as usize).is_some_and(|b| kinds.contains(&b.kind)));
        let n: usize = found.iter().map(|at| at.len()).sum();
        assert!(right && n == all, "the buildings of {kinds:?} {STALE}");
    }
    found.into_iter().flat_map(move |at| {
        (0..at.len()).map(move |n| (at[n] as usize, &world.buildings[at[n] as usize]))
    })
}

/// What [`sites`] was read from, and what it found.
type KeptSites = ((LookupStamp, u64), Rc<[u32]>);

thread_local! {
    static SITES: RefCell<Option<KeptSites>> = const { RefCell::new(None) };
}

/// The construction sites, in the world's order. One finished or begun in place (a ruin rebuilt)
/// tells so by `resting::reaches::places_changed`.
pub fn sites(world: &WorldState) -> impl Iterator<Item = &Building> + use<'_> {
    let stamp = (lookup_stamp(world, 0), crate::resting::reaches::places_changes());
    let read = || {
        let all = world.buildings.iter().enumerate();
        all.filter(|(_, b)| b.site.is_some()).map(|(i, _)| i as u32).collect::<Rc<[u32]>>()
    };
    let found = SITES.with(|kept| {
        let mut kept = kept.borrow_mut();
        match &*kept {
            Some((s, found)) if *s == stamp => found.clone(),
            Some(_) | None => {
                let found = read();
                *kept = Some((stamp, found.clone()));
                found
            }
        }
    });
    debug_assert!(
        found == read(),
        "a site was finished or begun in place: call resting::reaches::places_changed() after changing it"
    );
    (0..found.len()).map(move |n| &world.buildings[found[n] as usize])
}

// ---------------------------------------------------------------------------------------------
// Residents by their city and by their realm, kept as the buildings' lookups are: read again when
// the list changes, or when a resident changes city or realm in place and whoever does it calls
// [`residents_moved`].

/// Where the residents of each city and of each realm stand in `world.residents`.
#[derive(Default)]
struct ResidentsByOrg {
    stamp: Option<(ListStamp, u64)>,
    of: rustc_hash::FxHashMap<Box<str>, Rc<[u32]>>,
}

thread_local! {
    static RESIDENTS_BY_ORG: RefCell<ResidentsByOrg> = RefCell::default();
    static MOVED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Forgets whose the world's residents are, for a step that changes a resident's `city_id` or
/// `owner` in place.
pub fn residents_moved() {
    MOVED.with(|n| n.set(n.get() + 1));
}

/// How often [`residents_moved`] was called.
pub fn residents_moves() -> u64 {
    MOVED.with(std::cell::Cell::get)
}

/// Where the residents whose city or realm this is stand in `world.residents`, in the world's
/// order, without going through everyone else.
pub fn residents_of(world: &WorldState, org: &str) -> Rc<[u32]> {
    let stamp = (list_stamp(&world.residents, |r, h| r.id.hash(h)), residents_moves());
    let positions: Rc<[u32]> = RESIDENTS_BY_ORG.with(|l| {
        let mut l = l.borrow_mut();
        if l.stamp != Some(stamp) {
            let mut of: rustc_hash::FxHashMap<&str, Vec<u32>> = Default::default();
            for (i, r) in world.residents.iter().enumerate() {
                for id in r.city_id.iter().chain(&r.owner) {
                    of.entry(id.as_str()).or_default().push(i as u32);
                }
            }
            l.of = of.into_iter().map(|(id, at)| (id.into(), at.into())).collect();
            l.stamp = Some(stamp);
        }
        l.of.get(org).cloned().unwrap_or_else(|| Rc::from(Vec::new()))
    });
    #[cfg(debug_assertions)]
    {
        let scan = world.residents.iter().enumerate();
        let scan = scan
            .filter(|(_, r)| r.city_id.as_deref() == Some(org) || r.owner.as_deref() == Some(org))
            .map(|(i, _)| i);
        assert!(
            positions.iter().map(|&i| i as usize).eq(scan),
            "a resident's city or realm changed in place since the residents of {org} were read: \
             call world_index::residents_moved() after changing it"
        );
    }
    positions
}

/// Where the first of the city's buildings that `is` holds for stands in `world.buildings`.
pub fn building_of_city(
    world: &WorldState,
    city_id: &str,
    is: impl Fn(&Building) -> bool,
) -> Option<usize> {
    buildings_of_city(world, city_id).find(|(_, b)| is(b)).map(|(i, _)| i)
}

/// Where in `world.buildings` the buildings stand that `on` holds for, of those whose north-west
/// tile is one of `tiles` on a map `size` across, in the world's order.
fn building_indices_from(
    world: &WorldState,
    size: i32,
    tiles: impl Iterator<Item = (i32, i32)>,
    on: impl Fn(&Building) -> bool,
) -> Vec<usize> {
    let stamp = lookup_stamp(world, size);
    let mut found = BUILDINGS_BY_TILE.with(|l| {
        let mut l = l.borrow_mut();
        if l.stamp != Some(stamp) {
            let BuildingsByTile { first, next, .. } = &mut *l;
            first.clear();
            next.clear();
            next.resize(world.buildings.len(), NO_BUILDING);
            // Backwards, so each tile's chain starts at its first building.
            for (i, b) in world.buildings.iter().enumerate().rev() {
                let tile = (wrap(b.x as i32, size), wrap(b.y as i32, size));
                if let Some(after) = first.insert(tile, i as u32) {
                    next[i] = after;
                }
            }
            l.stamp = Some(stamp);
        }
        let mut found = Vec::new();
        for (x, y) in tiles {
            let tile = (wrap(x, size), wrap(y, size));
            let mut i = l.first.get(&tile).copied().unwrap_or(NO_BUILDING);
            while i != NO_BUILDING {
                if world.buildings.get(i as usize).is_some_and(&on) {
                    found.push(i as usize);
                }
                i = l.next.get(i as usize).copied().unwrap_or(NO_BUILDING);
            }
        }
        found
    });
    found.sort_unstable();
    found.dedup();
    found
}

/// Where in `world.buildings` the buildings stand whose north-west tile is (x, y) on a map `size`
/// across, sites and ruins included, in the world's order.
pub fn building_indices_on(world: &WorldState, x: i32, y: i32, size: i32) -> Vec<usize> {
    let on = |b: &Building| {
        wrap(b.x as i32, size) == wrap(x, size) && wrap(b.y as i32, size) == wrap(y, size)
    };
    let found = building_indices_from(world, size, std::iter::once((x, y)), on);
    #[cfg(debug_assertions)]
    {
        let scan = world.buildings.iter().enumerate().filter(|(_, b)| on(b)).map(|(i, _)| i);
        assert!(found.iter().copied().eq(scan), "a building on ({x}, {y}) {STALE}");
    }
    found
}

/// Where in `world.buildings` the buildings stand that `near` holds for, in the world's order:
/// `near` holds for none with its footprint more than `tiles` from (x, y).
pub fn building_indices_near(
    world: &WorldState,
    (x, y): (i32, i32),
    tiles: i32,
    size: i32,
    near: impl Fn(&Building) -> bool,
) -> Vec<usize> {
    let (from, to) = (1 - LARGEST_SIDE - tiles, tiles);
    let around = (from..=to).flat_map(|dy| (from..=to).map(move |dx| (x + dx, y + dy)));
    let found = building_indices_from(world, size, around, &near);
    #[cfg(debug_assertions)]
    {
        let scan = world.buildings.iter().enumerate().filter(|(_, b)| near(b)).map(|(i, _)| i);
        assert!(found.iter().copied().eq(scan), "a building near ({x}, {y}) {STALE}");
    }
    found
}

/// Where in `world.buildings` the buildings stand whose footprint covers (x, y), sites and ruins
/// included, in the world's order: what scanning with `covers` finds. A footprint runs east and
/// south from its north-west tile, so only the tiles up to the largest side north-west of (x, y)
/// can hold one.
pub fn building_indices_covering(world: &WorldState, x: i32, y: i32, size: i32) -> Vec<usize> {
    let on = |b: &Building| covers(placed(b), x, y, size);
    let tiles = (0..LARGEST_SIDE).flat_map(|dy| (0..LARGEST_SIDE).map(move |dx| (x - dx, y - dy)));
    let found = building_indices_from(world, size, tiles, on);
    #[cfg(debug_assertions)]
    {
        let scan = world.buildings.iter().enumerate().filter(|(_, b)| on(b)).map(|(i, _)| i);
        assert!(found.iter().copied().eq(scan), "a building over ({x}, {y}) {STALE}");
    }
    found
}
