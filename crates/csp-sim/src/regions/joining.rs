//! Keeping the mainland joined for a carriage (`CONTEXT.md`: The land), the generator's last step:
//! [`join_for_carriages`] cuts ways of Hills to the land a carriage can't reach, inside its own
//! region, and says which land it could not join; [`join_or_refuse`] makes no map then.

use std::collections::{BTreeSet, HashMap, VecDeque};

use csp_shared::terrain::{Terrain, TerrainMap};

use super::{drivable, refuse_narrow_ways, Layout, NONE};
use crate::terrain_gen::neighbours;

/// Smaller groups of tiles a carriage can't leave are made Mountain rather than joined.
const POCKET_FILL: usize = 256;

/// Tiles a search for a way out of a pocket looks at, at most.
const POCKET_SEARCH: usize = 4_000_000;

/// Mainland no carriage can be given a way to: how many tiles, its first tile and its regions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CutOff {
    pub tiles: usize,
    pub x: i32,
    pub y: i32,
    pub regions: BTreeSet<u8>,
}

/// `join_for_carriages` on the map of `layout`; panics, naming the land, where some stays cut off:
/// a world is never made with mainland no carriage reaches (#1845), nor with a way narrower than a
/// way must be (`refuse_narrow_ways`).
pub(crate) fn join_or_refuse(layout: &Layout, map: &mut TerrainMap, cells: &[u8]) {
    let cut_off = join_for_carriages(map, cells);
    let places: Vec<String> = cut_off
        .iter()
        .map(|c| format!("{} tiles at ({}, {}) in regions {:?}", c.tiles, c.x, c.y, c.regions))
        .collect();
    assert!(
        places.is_empty(),
        "seed {} at {} tiles makes no world: a carriage can't reach all of the mainland. Sea, \
         Lake or a border between regions shuts off {}, with no way out inside their own regions. \
         Try another seed or size",
        layout.seed,
        map.size,
        places.join("; ")
    );
    refuse_narrow_ways(map, layout, cells);
}

/// Which Mountain a way out may be cut through.
#[derive(Clone, Copy, PartialEq)]
enum Through {
    /// None beside another region: borders keep their whole range.
    Inland,
    /// Also that beside another region, where the tiles across the border are no land a carriage
    /// drives on: the way runs along the border and opens none across it.
    AlongBorders,
}

/// Keeps the mainland joined for a carriage (`CONTEXT.md`: The land): each group of tiles a
/// carriage can't drive out of (shut in by Mountain, Lake or a border) gets a way of Hills cut
/// through the Mountain to the largest group, inside its own region and so that no new way across a
/// border opens: never on a tile beside another region, unless there is no other way out
/// ([`Through::AlongBorders`]). A small group none can reach, apart from a gap in a border, becomes
/// Mountain. Returns the groups left without a way, the largest first: none on a sound map.
#[must_use]
pub(crate) fn join_for_carriages(map: &mut TerrainMap, cells: &[u8]) -> Vec<CutOff> {
    let size = map.size;
    let n = map.tiles.len();
    let on = |tiles: &[u8], t: usize| cells[t] != NONE && drivable(tiles[t]);
    let mut label = vec![u32::MAX; n];
    let mut sizes: Vec<usize> = Vec::new();
    let mut stack = Vec::new();
    for start in 0..n {
        if label[start] != u32::MAX || !on(&map.tiles, start) {
            continue;
        }
        let g = sizes.len() as u32;
        label[start] = g;
        stack.push(start);
        let mut count = 0;
        while let Some(t) = stack.pop() {
            count += 1;
            for nb in neighbours(size, t) {
                if label[nb] == u32::MAX && on(&map.tiles, nb) {
                    label[nb] = g;
                    stack.push(nb);
                }
            }
        }
        sizes.push(count);
    }
    let Some(main) = (0..sizes.len()).max_by(|&a, &b| sizes[a].cmp(&sizes[b]).then(b.cmp(&a)))
    else {
        return Vec::new();
    };
    let main = main as u32;
    // Each group's tiles, in tile order.
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); sizes.len()];
    for (t, &g) in label.iter().enumerate() {
        if g != u32::MAX && g != main {
            members[g as usize].push(t);
        }
    }
    let beside_other =
        |t: usize| neighbours(size, t).iter().any(|&nb| cells[nb] != NONE && cells[nb] != cells[t]);
    let mut pending: Vec<usize> = (0..sizes.len()).filter(|&g| g as u32 != main).collect();
    pending.sort_by(|&a, &b| sizes[b].cmp(&sizes[a]).then(a.cmp(&b)));
    // A group whose only way out leads through another not yet joined is tried again once that
    // one is; ways along a border are cut only for groups with no other.
    let mut through = Through::Inland;
    loop {
        let mut failed = Vec::new();
        let mut joined = false;
        for g in std::mem::take(&mut pending) {
            let group = &members[g];
            // A bigger group's way out runs through it: joined already, and filling it would shut that.
            if group.iter().any(|&t| label[t] == main) {
                group.iter().for_each(|&t| label[t] = main);
                joined = true;
                continue;
            }
            let at_a_gap = group.iter().any(|&t| beside_other(t));
            if group.len() < POCKET_FILL && !at_a_gap {
                for &t in group {
                    map.tiles[t] = Terrain::Mountain as u8;
                    label[t] = u32::MAX;
                }
                continue;
            }
            let Some(path) = way_out(map, cells, &label, main, group, through) else {
                failed.push(g);
                continue;
            };
            for t in path {
                if map.tiles[t] == Terrain::Mountain as u8 {
                    map.tiles[t] = Terrain::Hills as u8;
                }
                label[t] = main;
            }
            group.iter().for_each(|&t| label[t] = main);
            joined = true;
        }
        through = match (joined, through) {
            (true, _) => Through::Inland,
            (false, Through::Inland) => Through::AlongBorders,
            (false, Through::AlongBorders) => {
                let cut_off = |g: usize| {
                    let (first, group) = (members[g][0] as i32, &members[g]);
                    let regions = group.iter().map(|&t| cells[t]).collect();
                    CutOff { tiles: group.len(), x: first % size, y: first / size, regions }
                };
                return failed.into_iter().map(cut_off).collect();
            }
        };
        if failed.is_empty() {
            return Vec::new();
        }
        pending = failed;
    }
}

/// The way out of `group` to the largest group (`main`): outwards through Mountain and other
/// groups, each step within its tile's region and onto no Mountain but what `through` allows, as
/// the tiles from the group's edge to the first tile of `main`; none within `POCKET_SEARCH` tiles.
fn way_out(
    map: &TerrainMap,
    cells: &[u8],
    label: &[u32],
    main: u32,
    group: &[usize],
    through: Through,
) -> Option<Vec<usize>> {
    let may_cut = |t: usize| {
        let mut across = neighbours(map.size, t)
            .into_iter()
            .filter(|&n| cells[n] != NONE && cells[n] != cells[t]);
        match through {
            Through::Inland => across.next().is_none(),
            Through::AlongBorders => across.all(|n| !drivable(map.tiles[n])),
        }
    };
    let mut parent: HashMap<usize, usize> = group.iter().map(|&t| (t, usize::MAX)).collect();
    let mut queue: VecDeque<usize> = group.iter().copied().collect();
    while let Some(t) = queue.pop_front() {
        if parent.len() > POCKET_SEARCH {
            return None;
        }
        for nb in neighbours(map.size, t) {
            if parent.contains_key(&nb) || cells[nb] != cells[t] {
                continue;
            }
            let tile = map.tiles[nb];
            if !(drivable(tile) || (tile == Terrain::Mountain as u8 && may_cut(nb))) {
                continue;
            }
            parent.insert(nb, t);
            if label[nb] == main {
                let mut path = Vec::new();
                let mut at = t;
                while at != usize::MAX {
                    path.push(at);
                    at = parent[&at];
                }
                return Some(path);
            }
            queue.push_back(nb);
        }
    }
    None
}

#[cfg(test)]
#[path = "joining_tests.rs"]
mod tests;
