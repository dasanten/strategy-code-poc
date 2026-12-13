//! The ground as the game lays out buildings on it (`CONTEXT.md`: Where buildings go, Footprint):
//! which tiles footprints and resource nodes already cover, so the world generator and NPC cities
//! can try many spots quickly. `buildProblem` stays the rule; this is the same check, kept fast.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::rc::Rc;

use csp_shared::footprint::{footprint_tiles, Placed};
use csp_shared::terrain::{is_passable_terrain, terrain_at, touches_water, Terrain, TerrainMap};
use csp_shared::world::{Building, BuildingKind, ResourceNode, WorldState};

use rustc_hash::{FxHashMap, FxHasher};

use crate::list_follower::ListFollower;
pub use crate::queries::building::node_workplace;
use crate::queries::building::{OFF_NODES, ON_NODE, ON_PLAINS};
use crate::queries::names::{kind_name, placed};
use crate::world_index::{lookup_stamp, LookupStamp};

/// The tiles footprints cover, roads aside, and by how many.
type Covered = FxHashMap<(i32, i32), u32>;

/// What covers the land, kept between the ticks.
struct Built {
    stamp: LookupStamp,
    list: ListFollower,
    /// The footprint of each building of the list, none for a road.
    each: Vec<Option<Placed<'static>>>,
    tiles: Rc<Covered>,
}

thread_local! {
    static BUILT: RefCell<Option<Built>> = const { RefCell::new(None) };
}

/// Puts a building's footprint down, or takes it up.
fn cover(tiles: &mut Covered, b: Option<Placed>, size: i32, down: bool) {
    for t in b.into_iter().flat_map(|b| footprint_tiles(b, size)) {
        let n = tiles.entry(t).or_default();
        *n = if down { *n + 1 } else { n.saturating_sub(1) };
        if *n == 0 {
            tiles.remove(&t);
        }
    }
}

impl Built {
    // all: a city builds around what stands, whoever's it is.
    fn of(world: &WorldState, size: i32, stamp: LookupStamp) -> Self {
        let each: Vec<_> = world.buildings.iter().map(shape).collect();
        let mut tiles = Covered::default();
        each.iter().for_each(|&b| cover(&mut tiles, b, size, true));
        let list = ListFollower::of(&world.buildings, key);
        Built { stamp, list, each, tiles: Rc::new(tiles) }
    }

    /// Takes over the buildings that came and went; false if there are too many.
    fn follow(&mut self, world: &WorldState, size: i32) -> bool {
        let Some(changes) = self.list.changes(&world.buildings, key) else { return false };
        let tiles = Rc::make_mut(&mut self.tiles);
        for &gone in changes.gone.iter().rev() {
            cover(tiles, self.each.remove(gone), size, false);
        }
        for b in &world.buildings[changes.new_from..] {
            cover(tiles, shape(b), size, true);
            self.each.push(shape(b));
        }
        true
    }
}

fn shape(b: &Building) -> Option<Placed<'static>> {
    (b.kind != BuildingKind::Road).then(|| placed(b))
}

fn key(b: &Building, h: &mut FxHasher) {
    (&b.id, b.kind, b.x as i32, b.y as i32).hash(h);
}

/// Every tile a footprint covers, roads aside, read again only as far as the buildings changed.
fn built_on(world: &WorldState, size: i32) -> Rc<Covered> {
    let stamp = lookup_stamp(world, size);
    BUILT.with(|kept| {
        let mut kept = kept.borrow_mut();
        // The world, its size and the changes made in place are as they were: only the list is
        // another.
        let same = |b: &Built| {
            b.stamp.0.same_world(&stamp.0) && (b.stamp.1, b.stamp.2) == (stamp.1, stamp.2)
        };
        let followed = kept.take().filter(same).and_then(|mut b| {
            let right = b.stamp == stamp || b.follow(world, size);
            right.then_some(b)
        });
        let mut built = followed.unwrap_or_else(|| Built::of(world, size, stamp));
        built.stamp = stamp;
        debug_assert!(
            built.tiles == Built::of(world, size, stamp).tiles,
            "the tiles built on followed the buildings wrong"
        );
        let tiles = built.tiles.clone();
        *kept = Some(built);
        tiles
    })
}

/// The ground as the game lays out buildings on it (`Ground`).
pub struct Ground<'t> {
    /// What the world's buildings cover, and what is covered or kept free besides.
    built: Rc<Covered>,
    taken: HashSet<(i32, i32)>,
    nodes: HashMap<(i32, i32), ResourceNode>,
    pub terrain: &'t TerrainMap,
}

impl<'t> Ground<'t> {
    /// The ground of `world` on `terrain`, with `more` tiles kept free: where residents, horses or
    /// piles stand.
    pub fn new(
        world: &WorldState,
        terrain: &'t TerrainMap,
        more: impl IntoIterator<Item = (i32, i32)>,
    ) -> Self {
        let nodes = world.nodes.iter().map(|n| ((n.x as i32, n.y as i32), n.clone())).collect();
        let built = built_on(world, terrain.size);
        Ground { built, taken: more.into_iter().collect(), nodes, terrain }
    }

    /// Whether no footprint covers the tile.
    pub fn free(&self, x: i32, y: i32) -> bool {
        !self.built.contains_key(&(x, y)) && !self.taken.contains(&(x, y))
    }

    /// The resource node on the tile, if there is one.
    pub fn node_at(&self, x: i32, y: i32) -> Option<&ResourceNode> {
        self.nodes.get(&(x, y))
    }

    /// Whether a building of `kind` fits with the north-west tile of its footprint on (x, y), by
    /// the rules `buildProblem` checks (the house's city area aside), and every tile passes `also`.
    pub fn fits(
        &self,
        kind: BuildingKind,
        x: i32,
        y: i32,
        also: Option<&dyn Fn(i32, i32) -> bool>,
    ) -> bool {
        let tiles = footprint_tiles(Placed { kind: kind_name(kind), x, y }, self.terrain.size);
        let mut nodes = 0;
        let shore = kind != BuildingKind::Haven
            || touches_water(&tiles, self.terrain.size, |tx, ty| terrain_at(self.terrain, tx, ty));
        if !shore {
            return false;
        }
        for (tx, ty) in tiles {
            if !self.free(tx, ty) {
                return false;
            }
            let t = terrain_at(self.terrain, tx, ty);
            if !is_passable_terrain(t) {
                return false;
            }
            if ON_PLAINS.contains(&kind) && t != Terrain::Plains as u8 {
                return false;
            }
            if OFF_NODES.contains(&kind) && t == Terrain::Mountain as u8 {
                return false;
            }
            if let Some(node) = self.nodes.get(&(tx, ty)) {
                if node_workplace(node.kind) != kind {
                    return false;
                }
                nodes += 1;
            }
            if let Some(also) = also {
                if !also(tx, ty) {
                    return false;
                }
            }
        }
        // Only a node's workplace covers a node, and one of them.
        !ON_NODE.contains(&kind) || nodes == 1
    }

    /// Marks a footprint as covered.
    pub fn take(&mut self, kind: BuildingKind, x: i32, y: i32) {
        let tiles = footprint_tiles(Placed { kind: kind_name(kind), x, y }, self.terrain.size);
        self.taken.extend(tiles);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use csp_shared::world::ResourceKind;

    #[test]
    fn workplaces_go_on_their_nodes() {
        assert_eq!(node_workplace(ResourceKind::GoldOre), BuildingKind::Mine);
        assert_eq!(ON_NODE, [BuildingKind::Mine, BuildingKind::Quarry, BuildingKind::LumberCamp]);
    }
}
