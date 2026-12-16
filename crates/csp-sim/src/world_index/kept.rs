//! The lookups kept between ticks: the buildings by city, tile and kind, the sites, the nodes by
//! good and the residents by city and realm, each read again only when its list changes.

use super::*;
use csp_shared::balance::MAP_SIZE;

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
// `found_city`), its kind (a storage become a warehouse) and, in tests, a building moved in place or
// swapped for another with no new id. Whoever does any of it calls [`forget_building_lookups`]. Debug builds compare every answer with
// the scan it replaces and panic on a difference, so a test that needs the call says so.

/// What a building lookup was read from: the list of buildings ([`ListStamp`]), how often the
/// lookups were forgotten, and the map's size.
pub type LookupStamp = (ListStamp, u64, i32);

/// Which list this is, as far as one that only has items taken out and new ones put at its end can
/// tell: which world's, where it is, how long, and its first and last item. One added takes a new id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListStamp {
    world: u64,
    at: usize,
    len: usize,
    ends: u64,
}

impl ListStamp {
    /// Whether both are of the same world. What was kept of another is read anew, never followed: in
    /// between it may differ where nobody looks.
    pub fn same_world(&self, other: &ListStamp) -> bool {
        self.world == other.world
    }
}

/// The stamp of one of the world's lists; `hash` feeds in what tells its items apart.
pub fn list_stamp<T>(
    world: &WorldState,
    list: &[T],
    hash: impl Fn(&T, &mut FxHasher),
) -> ListStamp {
    let mut h = FxHasher::default();
    for x in list.first().into_iter().chain(list.last()) {
        hash(x, &mut h);
    }
    ListStamp {
        world: world.which.number(),
        at: list.as_ptr() as usize,
        len: list.len(),
        ends: h.finish(),
    }
}

/// What the lookups of the world's buildings go by: the same while none is added, removed or
/// changes city, place or kind ([`forget_building_lookups`]).
pub fn lookup_stamp(world: &WorldState, size: i32) -> LookupStamp {
    let list = list_stamp(world, &world.buildings, |b, h| {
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
    let stamp = list_stamp(world, &world.nodes, |n, h| n.id.hash(h));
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

/// The first of the world's nodes that stands on one of these tiles of the full-size map, without
/// going through them all.
pub fn node_on<'w>(
    world: &'w WorldState,
    tiles: &[(i32, i32)],
) -> Option<&'w csp_shared::world::ResourceNode> {
    type ByTile = (Option<ListStamp>, rustc_hash::FxHashMap<(i32, i32), u32>);
    thread_local! {
        static NODES: RefCell<ByTile> = RefCell::default();
    }
    let on = |n: &csp_shared::world::ResourceNode| {
        (wrap(n.x as i32, MAP_SIZE), wrap(n.y as i32, MAP_SIZE))
    };
    let stamp = list_stamp(world, &world.nodes, |n, h| n.id.hash(h));
    NODES.with(|l| {
        let mut l = l.borrow_mut();
        if l.0 != Some(stamp) {
            l.1.clear();
            for (i, n) in world.nodes.iter().enumerate() {
                l.1.entry(on(n)).or_insert(i as u32);
            }
            l.0 = Some(stamp);
        }
        let first = tiles.iter().filter_map(|t| l.1.get(t).copied()).min();
        debug_assert_eq!(
            first.map(|i| i as usize),
            world.nodes.iter().position(|n| tiles.contains(&on(n))),
            "a node was moved in place, which nothing does"
        );
        first.map(|i| &world.nodes[i as usize])
    })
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
    let stamp = (list_stamp(world, &world.residents, |r, h| r.id.hash(h)), residents_moves());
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
