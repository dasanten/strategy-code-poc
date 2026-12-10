//! The Region map every client shares, kept at the latest working-out of territory.

use std::collections::BTreeSet;

use csp_shared::world::WorldState;
use csp_sim::queries::region_map::RegionIndex;
use csp_sim::queries::territory::Territory;

/// One working-out of territory by chunk, and the chunks that changed since the one before it
/// (the territory's tick it changed from): worked out once for every client (ADR 0034).
pub(super) struct RegionCache {
    pub(super) index: RegionIndex,
    pub(super) changed: Option<(u64, BTreeSet<i32>)>,
}

impl RegionCache {
    /// Keeps the cache at `territory`'s working-out.
    pub(super) fn update(
        cache: &mut Option<RegionCache>,
        world: &WorldState,
        territory: &Territory,
        size: i32,
    ) {
        if cache.as_ref().is_some_and(|c| c.index.tick == territory.tick) {
            return;
        }
        if let Some(c) = cache {
            let from = c.index.tick;
            if let Some(chunks) = c.index.bring_to(world, territory) {
                c.changed = Some((from, chunks));
                return;
            }
        }
        let index = RegionIndex::new(world, territory, size);
        let changed = cache.take().map(|before| {
            let chunks = index.changed_since(&before.index);
            (before.index.tick, chunks)
        });
        *cache = Some(RegionCache { index, changed });
    }
}
