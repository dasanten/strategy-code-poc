//! What is awake (ADR 0049, `docs/context/resting-cities.md`): the one index of the residents,
//! horses, buildings, piles and cities the tick plays. A step that goes through all of a kind to
//! do something with each goes through this index, so that what rests costs it nothing:
//!
//! ```ignore
//! for r in awake::residents(world) { .. }              // instead of &world.residents
//! for i in awake::resident_indices(world) {            // instead of 0..world.residents.len()
//!     let r = &mut world.residents[i];                 // (and of &mut world.residents)
//! }
//! ```
//!
//! Both go in the world's order. A position stays true while the step neither removes nor inserts
//! in the list, as with `0..len`, and what the step adds is not gone through, as with `0..len`.
//!
//! What must also see what rests (whoever stands on a tile, sees a thief, belongs to a realm)
//! reads the world's list itself and says why in a comment starting `// all:`, on the line or up
//! to a few lines above it, or right above its function for the whole function. Looking one up by
//! its id needs no reason. `tests/awake.rs` fails on a scan that does neither, and lists the files
//! that read the world whole (`docs/architecture/sim.md`: What is awake).
//!
//! Everything is awake until cities rest (T134.4); then every position is the same as before the
//! index and nothing is kept.

use std::cell::RefCell;
use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

use csp_shared::world::{Building, City, Horse, Pile, Resident, WorldState};

/// The ids of what rests.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Resting {
    pub residents: HashSet<String>,
    pub horses: HashSet<String>,
    pub buildings: HashSet<String>,
    pub piles: HashSet<String>,
    pub cities: HashSet<String>,
}

/// What rests in this world, if anything does, and a number that changes when that changes.
/// Nothing rests yet: only a test says otherwise ([`rest`]).
fn resting(_world: &WorldState) -> Option<(u64, Rc<Resting>)> {
    RESTING.with(|r| r.borrow().clone())
}

/// Says what rests, for a test that a step leaves it out.
#[cfg(test)]
pub(crate) fn rest(resting: Resting) {
    RESTING.with(|r| {
        let mut r = r.borrow_mut();
        let change = r.as_ref().map_or(1, |(n, _)| n + 1);
        *r = Some((change, Rc::new(resting)));
    });
}

/// Positions in one of the world's lists, in its order: all of them, or the awake ones.
#[derive(Debug, Clone)]
pub struct Positions(At);

#[derive(Debug, Clone)]
enum At {
    All(Range<usize>),
    Awake(Rc<[u32]>, Range<usize>),
}

impl Iterator for Positions {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        match &mut self.0 {
            At::All(r) => r.next(),
            At::Awake(at, r) => r.next().map(|n| at[n] as usize),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match &self.0 {
            At::All(r) | At::Awake(_, r) => r.size_hint(),
        }
    }
}

impl DoubleEndedIterator for Positions {
    fn next_back(&mut self) -> Option<usize> {
        match &mut self.0 {
            At::All(r) => r.next_back(),
            At::Awake(at, r) => r.next_back().map(|n| at[n] as usize),
        }
    }
}

impl ExactSizeIterator for Positions {}

/// What the kept positions of a list were read from: the list (where it is and how long), the
/// next id (what is added takes a new one, what is removed shortens the list) and what rests.
type Stamp = (usize, usize, u64, u64);

/// The awake positions of one of the world's lists, kept until the list or what rests changes.
type Kept = RefCell<Option<(Stamp, Rc<[u32]>)>>;

thread_local! {
    static RESTING: RefCell<Option<(u64, Rc<Resting>)>> = const { RefCell::new(None) };
    static RESIDENTS: Kept = const { RefCell::new(None) };
    static HORSES: Kept = const { RefCell::new(None) };
    static BUILDINGS: Kept = const { RefCell::new(None) };
    static PILES: Kept = const { RefCell::new(None) };
    static CITIES: Kept = const { RefCell::new(None) };
}

/// The awake positions of `list`: every one while nothing rests, without reading the list.
fn positions<T>(
    world: &WorldState,
    list: &[T],
    kept: &'static std::thread::LocalKey<Kept>,
    id_of: impl Fn(&T) -> &str,
    ids: impl Fn(&Resting) -> &HashSet<String>,
) -> Positions {
    let Some((change, resting)) = resting(world) else { return Positions(At::All(0..list.len())) };
    let stamp = (list.as_ptr() as usize, list.len(), world.next_id, change);
    let awake = |x: &T| !ids(&resting).contains(id_of(x));
    let at = kept.with(|k| {
        let mut k = k.borrow_mut();
        match &*k {
            Some((s, at)) if *s == stamp => at.clone(),
            _ => {
                let at: Rc<[u32]> = list
                    .iter()
                    .enumerate()
                    .filter(|(_, x)| awake(x))
                    .map(|(i, _)| i as u32)
                    .collect();
                *k = Some((stamp, at.clone()));
                at
            }
        }
    });
    debug_assert!(
        at.iter().map(|&i| i as usize).eq((0..list.len()).filter(|&i| awake(&list[i]))),
        "a list of the world changed under the index of what is awake"
    );
    let all = 0..at.len();
    Positions(At::Awake(at, all))
}

macro_rules! awake {
    ($all:ident, $at:ident, $indices:ident, $item:ty, $kept:ident, $what:literal) => {
        #[doc = concat!("Where the awake ", $what, " stand in the world's list, in its order.")]
        pub fn $indices(world: &WorldState) -> Positions {
            positions(world, &world.$all, &$kept, |x| &x.id, |r| &r.$all)
        }

        #[doc = concat!("The awake ", $what, ", in the world's order.")]
        pub fn $all(world: &WorldState) -> impl DoubleEndedIterator<Item = &$item> + Clone {
            $indices(world).map(|i| &world.$all[i])
        }

        #[doc = concat!("The awake ", $what, " with where they stand in the world's list.")]
        pub fn $at(world: &WorldState) -> impl DoubleEndedIterator<Item = (usize, &$item)> + Clone {
            $indices(world).map(|i| (i, &world.$all[i]))
        }
    };
}

awake!(residents, residents_at, resident_indices, Resident, RESIDENTS, "residents");
awake!(horses, horses_at, horse_indices, Horse, HORSES, "horses");
awake!(buildings, buildings_at, building_indices, Building, BUILDINGS, "buildings");
awake!(piles, piles_at, pile_indices, Pile, PILES, "piles");
awake!(cities, cities_at, city_indices, City, CITIES, "cities");

/// The awake cities the game runs, by id, in the world's order.
pub fn npc_city_ids(world: &WorldState) -> Vec<String> {
    cities(world).filter(|c| c.realm_id.is_none()).map(|c| c.id.clone()).collect()
}

/// Whether the resident, horse, building, pile or city with this id rests.
pub fn rests(world: &WorldState, id: &str) -> bool {
    resting(world).is_some_and(|(_, r)| {
        [&r.residents, &r.horses, &r.buildings, &r.piles, &r.cities]
            .into_iter()
            .any(|ids| ids.contains(id))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::npc_test_world::{village, Runner};
    use csp_shared::time::TICKS_PER_GAME_DAY;

    fn ids<'a>(of: impl Iterator<Item = &'a String>) -> HashSet<String> {
        of.cloned().collect()
    }

    /// Everything of the world there is to rest.
    fn all_of(world: &WorldState) -> Resting {
        Resting {
            residents: ids(world.residents.iter().map(|x| &x.id)),
            horses: ids(world.horses.iter().map(|x| &x.id)),
            buildings: ids(world.buildings.iter().map(|x| &x.id)),
            piles: ids(world.piles.iter().map(|x| &x.id)),
            cities: ids(world.cities.iter().map(|x| &x.id)),
        }
    }

    #[test]
    fn everything_is_awake_until_something_rests() {
        let v = village(None);
        let world = &v.world;
        assert!(resident_indices(world).eq(0..world.residents.len()));
        assert!(building_indices(world).rev().eq((0..world.buildings.len()).rev()));
        assert_eq!(cities(world).count(), world.cities.len());
    }

    #[test]
    fn what_rests_is_left_out_in_the_worlds_order() {
        let mut v = village(None);
        let world = &mut v.world;
        let second = world.residents[1].id.clone();
        rest(Resting { residents: HashSet::from([second.clone()]), ..Resting::default() });
        let rested = |world: &WorldState| -> Vec<String> {
            residents(world).map(|r| r.id.clone()).collect()
        };
        let mut left: Vec<String> = world.residents.iter().map(|r| r.id.clone()).collect();
        left.remove(1);
        assert_eq!(rested(world), left);
        assert!(rests(world, &second) && !rests(world, &left[0]));
        // One gone from before them: the positions are read again.
        world.residents.remove(0);
        left.remove(0);
        assert_eq!(rested(world), left);
        assert!(residents_at(world).all(|(i, r)| world.residents[i].id == r.id));
    }

    /// No step plays what rests: a village that rests as a whole stays as it is, over the turn of
    /// a day too.
    #[test]
    fn a_tick_does_nothing_to_what_rests() {
        let mut v = village(None);
        let mut runner = Runner::new(&v.terrain);
        for _ in 0..50 {
            runner.step(&mut v.world, &v.terrain);
        }
        v.world.tick = (v.world.tick as f64 / TICKS_PER_GAME_DAY).ceil() as u64
            * TICKS_PER_GAME_DAY as u64
            - 20;
        let mut before = v.world.clone();
        // Awake, the same ticks do change it.
        let mut awake = v.world.clone();
        Runner::new(&v.terrain).step(&mut awake, &v.terrain);
        awake.tick = before.tick;
        assert_ne!(awake, before);
        rest(all_of(&v.world));
        for _ in 0..40 {
            runner.step(&mut v.world, &v.terrain);
        }
        before.tick = v.world.tick;
        assert_eq!(v.world, before);
    }
}
