//! When the [`WallMap`] has to be brought up to date: a key and a hash of what it is built from.

use std::hash::{Hash, Hasher};

use super::*;

/// A key that changes whenever what a `WallMap` is built from changes (`wallsKey`).
pub fn walls_key(world: &WorldState) -> String {
    let mut parts: Vec<String> = Vec::new();
    for b in world.buildings.iter().filter(|b| is_wall_or_gate(b)) {
        let closed = if is_closed(b) { "!" } else { "" };
        parts.push(format!(
            "{}@{},{}:{}{closed}",
            b.id,
            b.x,
            b.y,
            b.city_id.as_deref().unwrap_or("")
        ));
    }
    for c in &world.cities {
        parts.push(format!("{}={}", c.id, c.realm_id.as_deref().unwrap_or("")));
    }
    for a in &world.alliances {
        let members: Vec<&str> = a.members.iter().map(|m| m.realm_id.as_str()).collect();
        parts.push(format!("{}+{}", a.id, members.join(",")));
    }
    for (city_id, sides) in shut_out(world) {
        parts.push(format!("{city_id}-{}", sides.join(",")));
    }
    parts.join(";")
}

thread_local! {
    /// The hash of the standing walls, gates and towers, with what it was read from.
    static STANDING: std::cell::Cell<Option<((crate::world_index::LookupStamp, u64), u64)>> =
        const { std::cell::Cell::new(None) };
}

/// A hash of where the finished walls, gates and towers stand and whose they are, read again only
/// when a building was added, removed, finished or fell.
fn standing_walls(world: &WorldState) -> u64 {
    let read = || {
        let mut h = rustc_hash::FxHasher::default();
        let walls = [BuildingKind::Wall, BuildingKind::Gate, BuildingKind::Tower];
        for (_, b) in crate::world_index::buildings_of_kinds(world, &walls) {
            if is_wall_or_gate(b) {
                (&b.id, b.x.to_bits(), b.y.to_bits(), &b.city_id).hash(&mut h);
            }
        }
        h.finish()
    };
    let stamp =
        (crate::world_index::lookup_stamp(world, 0), crate::resting::reaches::places_changes());
    let kept = STANDING.with(std::cell::Cell::get).filter(|(s, _)| *s == stamp);
    let hash = kept.map_or_else(read, |(_, hash)| hash);
    debug_assert!(
        hash == read(),
        "a wall was finished, fell or changed city in place: \
         call resting::reaches::places_changed() after changing it"
    );
    STANDING.with(|kept| kept.set(Some((stamp, hash))));
    hash
}

/// What `walls_key` is built from, hashed in place: the same parts, kind by kind, without
/// building a string for each wall. `Walking` checks it every tick to know when to build its
/// `WallMap` again, so it has to be cheap near a city with many walls. Two different inputs
/// giving the same 64-bit hash is the only way it differs from comparing `walls_key`s. It hashes
/// with `FxHash`, several times cheaper than the standard SipHash (T89.6).
pub fn walls_fingerprint(world: &WorldState) -> u64 {
    let mut h = rustc_hash::FxHasher::default();
    standing_walls(world).hash(&mut h);
    // Gates open and close without changing what stands.
    for (i, b) in crate::world_index::buildings_of_kinds(world, &[BuildingKind::Gate]) {
        if b.closed == Some(true) && is_wall_or_gate(b) {
            i.hash(&mut h);
        }
    }
    for c in &world.cities {
        1u8.hash(&mut h);
        c.id.hash(&mut h);
        c.realm_id.hash(&mut h);
    }
    for a in &world.alliances {
        2u8.hash(&mut h);
        a.id.hash(&mut h);
        for m in &a.members {
            m.realm_id.hash(&mut h);
        }
    }
    for (city_id, sides) in shut_out(world) {
        3u8.hash(&mut h);
        city_id.hash(&mut h);
        sides.hash(&mut h);
    }
    h.finish()
}
