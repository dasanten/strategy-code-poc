//! The stretches of land (or water) a traveller can't leave: an ask between two of them has no way,
//! and needs no search.

use csp_shared::terrain::{is_passable_terrain, Terrain, TerrainMap};

use super::TerrainCosts;

/// A region label for land that falls into too many small regions to label each.
pub(super) const MANY: u16 = 0xffff;

/// Labels each tile with the stretch of land it lies in for a traveller with these costs: tiles
/// with the same label reach each other, walls and gates aside, tiles with different ones never.
/// 0 can't be entered. Where these costs let a road be crossed, any passable land counts as
/// entered, road or not yet: a road on Mountain joins a carriage's stretches, and roads come and
/// go (`CONTEXT.md`: Road). Diagonal steps don't join stretches, as they never cut a corner. The
/// terrain never changes, so the labels are worked out once per map and set of costs.
pub(super) fn regions_of(terrain: &TerrainMap, table: &TerrainCosts) -> Vec<u16> {
    let size = terrain.size as usize;
    let tiles = &terrain.tiles;
    let n = size * size;
    let road = table.get(Terrain::Road as u8) < f64::INFINITY;
    let passable = |t: usize| {
        let terrain = tiles[t];
        table.get(terrain) < f64::INFINITY || (road && is_passable_terrain(terrain))
    };
    let mut labels = vec![0u16; n];
    let mut stack: Vec<usize> = Vec::with_capacity(1024);
    let mut next: u16 = 1;
    for s in 0..n {
        if labels[s] != 0 || !passable(s) {
            continue;
        }
        let label = if next < MANY {
            next += 1;
            next - 1
        } else {
            MANY
        };
        labels[s] = label;
        stack.push(s);
        while let Some(t) = stack.pop() {
            let x = t % size;
            let row = t - x;
            let ns = [
                row + if x + 1 == size { 0 } else { x + 1 },
                row + if x == 0 { size - 1 } else { x - 1 },
                (t + size) % n,
                (t + n - size) % n,
            ];
            for nt in ns {
                if labels[nt] != 0 || !passable(nt) {
                    continue;
                }
                labels[nt] = label;
                stack.push(nt);
            }
        }
    }
    labels
}
