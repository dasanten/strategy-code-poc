//! Which world a value is, for whatever is remembered of one beside it.

use std::sync::atomic::{AtomicU64, Ordering};

/// The number of one [`super::WorldState`] value among all this process made: a world created,
/// loaded or cloned gets the next one, and keeps it while it is changed or moved. What is kept of a
/// world beside it goes by this, as two worlds can look alike and one can take another's place in
/// memory. It says nothing about the world itself: never saved, and worlds are equal without it.
#[derive(Debug)]
pub struct WhichWorld(u64);

impl WhichWorld {
    pub fn number(&self) -> u64 {
        self.0
    }
}

impl Default for WhichWorld {
    fn default() -> Self {
        static MADE: AtomicU64 = AtomicU64::new(1);
        WhichWorld(MADE.fetch_add(1, Ordering::Relaxed))
    }
}

/// A clone is another world from then on.
impl Clone for WhichWorld {
    fn clone(&self) -> Self {
        WhichWorld::default()
    }
}

impl PartialEq for WhichWorld {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::world::WorldState;

    #[test]
    fn a_world_keeps_its_number_until_it_is_cloned_or_loaded() {
        let world = WorldState::default();
        let number = world.which.number();
        let clone = world.clone();
        let saved = serde_json::to_string(&world).expect("a save");
        let loaded: WorldState = serde_json::from_str(&saved).expect("the same world");
        assert!(!saved.contains("which"));
        assert!(clone == world && loaded == world);
        let mut numbers = vec![number, clone.which.number(), loaded.which.number()];
        numbers.dedup();
        assert_eq!(numbers.len(), 3);
        let moved = Box::new(world);
        assert_eq!(moved.which.number(), number);
    }
}
