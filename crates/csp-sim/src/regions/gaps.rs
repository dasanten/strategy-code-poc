//! The gaps the generator leaves in the borders between regions (`CONTEXT.md`: Region): the
//! stretches of a border, and where on one a pass or a land bridge is opened, as wide as a way
//! must be ([`open_gap`]). A map with a narrower way is never made ([`refuse_narrow_ways`]).

use std::collections::{BTreeSet, HashSet};

use csp_shared::terrain::TerrainMap;

use super::{find_ways, pass_width, span, Layout};
use crate::terrain_gen::neighbours;

/// The border tiles to open on `stretch` for a gap wanted at share `at` along it
/// ([`gap_middle`]), so that a carriage crosses on at least `pass_width` tiles: opened wider, up to
/// twice as wide, where the border bends so that it crosses on fewer. None where the stretch is too
/// short even so.
pub(super) fn open_gap(
    size: i32,
    cells: &[u8],
    stretch: &Stretch,
    at: f64,
    clear: f64,
    radius: f64,
    other: impl Fn(usize) -> bool,
) -> Option<BTreeSet<usize>> {
    let (middle, mut r) = gap_middle(size, stretch, at, clear, radius, other);
    let (mx, my) = (middle as i32 % size, middle as i32 / size);
    loop {
        let within = |t: &usize| {
            let (x, y) = (*t as i32 % size, *t as i32 / size);
            f64::from(x - mx).hypot(f64::from(y - my)) <= r
        };
        let gap: BTreeSet<usize> = stretch.along.iter().copied().filter(within).collect();
        let crossing: Vec<usize> = gap
            .iter()
            .copied()
            .filter(|&t| {
                neighbours(size, t).iter().any(|nb| cells[*nb] != cells[t] && gap.contains(nb))
            })
            .collect();
        if !crossing.is_empty() && span(size, &crossing) >= pass_width(size) as u32 {
            return Some(gap);
        }
        r += 0.5;
        if r > 2.0 * radius {
            return None;
        }
    }
}

/// Panics, naming the way, where one on the map of `layout` is narrower than `pass_width`: a world
/// is never made with one (#1851).
pub(super) fn refuse_narrow_ways(map: &TerrainMap, layout: &Layout, cells: &[u8]) {
    let narrowest = pass_width(map.size) as u32;
    let ways = find_ways(map, layout, cells, layout.sites.len());
    if let Some(way) = ways.iter().find(|w| w.width < narrowest) {
        panic!(
            "seed {} at {} tiles makes no world: the way at ({}, {}) between regions {:?} is {} \
             tiles wide, not {narrowest}. Try another seed or size",
            layout.seed, map.size, way.x, way.y, way.between, way.width
        );
    }
}

/// A stretch of a border: tiles of it (both sides) that touch, straight or diagonally.
pub(super) struct Stretch {
    /// From one end to the other: in the order a search from the farthest tile reaches them.
    pub(super) along: Vec<usize>,
    /// The same tiles in tile order, to look one up.
    sorted: Vec<usize>,
}

impl Stretch {
    pub(super) fn len(&self) -> usize {
        self.along.len()
    }
}

/// The tiles of `all` reached from `start` (8 neighbours), in the order reached.
fn reached_from(size: i32, all: &HashSet<usize>, start: usize) -> Vec<usize> {
    let mut seen = HashSet::from([start]);
    let mut group = vec![start];
    let mut i = 0;
    while i < group.len() {
        let (x, y) = (group[i] as i32 % size, group[i] as i32 / size);
        i += 1;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let nb = csp_shared::terrain::tile_index(size, x + dx, y + dy);
                if all.contains(&nb) && seen.insert(nb) {
                    group.push(nb);
                }
            }
        }
    }
    group
}

/// The stretches of a border (its tiles, both sides), each from one end to the other.
pub(super) fn stretches_of(size: i32, border: &[usize]) -> Vec<Stretch> {
    let all: HashSet<usize> = border.iter().copied().collect();
    let mut seen: HashSet<usize> = HashSet::new();
    let mut out = Vec::new();
    for &start in border {
        if seen.contains(&start) {
            continue;
        }
        let first = reached_from(size, &all, start);
        seen.extend(first.iter().copied());
        let end = *first.last().expect("the start");
        let along = reached_from(size, &all, end);
        let mut sorted = along.clone();
        sorted.sort_unstable();
        out.push(Stretch { along, sorted });
    }
    out
}

/// The middle tile of a gap in `stretch`: the one at share `at` along it, or the nearest share to
/// it whose gap (`radius` tiles round it) lies whole on the stretch and has no tile of another
/// border (`other`) within `clear` tiles, so the gap leads into no other range; failing that, the
/// best spot, its gap opened wider until it is whole. Gives the middle and the gap's radius.
fn gap_middle(
    size: i32,
    stretch: &Stretch,
    at: f64,
    clear: f64,
    radius: f64,
    other: impl Fn(usize) -> bool,
) -> (usize, f64) {
    let len = stretch.len();
    let pick =
        |share: f64| stretch.along[((share.clamp(0.0, 1.0) * len as f64) as usize).min(len - 1)];
    // Tiles of the stretch within `r` of tile `t`.
    let along = |t: usize, r: f64| {
        let (x, y) = (t as i32 % size, t as i32 / size);
        let g = r.floor() as i32;
        (-g..=g)
            .flat_map(|dy| (-g..=g).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| f64::from(dx).hypot(f64::from(dy)) <= r)
            .filter(|&(dx, dy)| {
                let nb = csp_shared::terrain::tile_index(size, x + dx, y + dy);
                stretch.sorted.binary_search(&nb).is_ok()
            })
            .count()
    };
    let is_clear = |t: usize| {
        let (x, y) = (t as i32 % size, t as i32 / size);
        let c = clear.ceil() as i32;
        !(-c..=c).any(|dy| {
            (-c..=c).any(|dx| {
                f64::from(dx).hypot(f64::from(dy)) <= clear
                    && other(csp_shared::terrain::tile_index(size, x + dx, y + dy))
            })
        })
    };
    // Both sides of a straight border, `2 * radius` tiles along.
    let whole = (4.0 * radius - 2.0) as usize;
    let mut best: Option<((bool, usize), usize)> = None;
    for k in 0..=40 {
        let off = f64::from(k) * 0.025;
        for share in [at - off, at + off] {
            let t = pick(share);
            let key = (is_clear(t), along(t, radius).min(whole));
            if key == (true, whole) {
                return (t, radius);
            }
            if best.is_none_or(|(b, _)| key > b) {
                best = Some((key, t));
            }
        }
    }
    // No spot fits a whole gap: the best one, opened wider until it does, up to twice as wide.
    let (_, t) = best.expect("a stretch has tiles");
    let mut r = radius;
    while along(t, r) < whole && r < 2.0 * radius {
        r += 0.5;
    }
    (t, r)
}

#[cfg(test)]
#[path = "gaps_tests.rs"]
mod tests;
