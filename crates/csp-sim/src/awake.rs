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
//! What rests is what the resting cities list (`WorldState::city_rests`, `src/resting.rs`). While
//! none rests every position is awake and nothing is kept.

use crate::list_follower::ListFollower;
use crate::world_index::{building_index, list_stamp, resident_index, ListStamp};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::hash::Hash;
use std::ops::Range;
use std::rc::Rc;

use rustc_hash::FxHashMap;

use csp_shared::world::{Building, City, CityRest, Horse, Pile, Resident, WorldState};

/// The ids of what rests, each with the number of the resting city that lists it.
type Ids = FxHashMap<String, u32>;

/// The ids of what rests.
#[derive(Debug, Clone, Default)]
pub struct Resting {
    pub residents: Ids,
    pub horses: Ids,
    pub buildings: Ids,
    pub piles: Ids,
    pub cities: Ids,
    /// Those at home in a resting city. Carriages have no index: they move only with who drives
    /// them.
    pub carriages: Ids,
    /// Since when each of these cities rests.
    since: FxHashMap<u32, u64>,
    /// The number the next city to go to rest gets.
    next: u32,
}

/// The residents and buildings that went to rest or woke from one reading to the next.
#[derive(Debug, Default)]
struct Stirred {
    residents: Vec<String>,
    buildings: Vec<String>,
}

impl Resting {
    /// Brings it to what the resting cities of the world list now: only the cities that went to
    /// rest or woke since are read.
    fn bring_to(&mut self, world: &WorldState) -> Stirred {
        let now = |id: &str| match world.city_rests.get(id) {
            Some(CityRest::Resting(r)) => Some(r.since),
            Some(CityRest::Measuring(_) | CityRest::Measured(_)) | None => None,
        };
        let mut stirred = Stirred::default();
        let mut woke: Vec<u32> = Vec::new();
        self.cities.retain(|id, n| {
            let rests = now(id) == self.since.get(n).copied();
            if !rests {
                woke.push(*n);
            }
            rests
        });
        if !woke.is_empty() {
            self.since.retain(|n, _| !woke.contains(n));
            let leave = |ids: &mut Ids, left: Option<&mut Vec<String>>| {
                let gone = ids.extract_if(|_, n| woke.contains(n)).map(|(id, _)| id);
                match left {
                    Some(left) => left.extend(gone),
                    None => gone.for_each(drop),
                }
            };
            leave(&mut self.residents, Some(&mut stirred.residents));
            leave(&mut self.buildings, Some(&mut stirred.buildings));
            leave(&mut self.horses, None);
            leave(&mut self.piles, None);
            leave(&mut self.carriages, None);
        }
        for (id, rest) in &world.city_rests {
            let CityRest::Resting(r) = rest else { continue };
            if self.cities.contains_key(id) {
                continue;
            }
            let n = self.next;
            self.next += 1;
            self.since.insert(n, r.since);
            self.cities.insert(id.clone(), n);
            self.residents.extend(r.day.stood.keys().map(|id| (id.clone(), n)));
            self.buildings.extend(r.buildings.iter().map(|id| (id.clone(), n)));
            self.piles.extend(r.piles.iter().map(|id| (id.clone(), n)));
            self.horses.extend(r.horses.iter().map(|id| (id.clone(), n)));
            self.carriages.extend(r.carriages.iter().map(|id| (id.clone(), n)));
            stirred.residents.extend(r.day.stood.keys().cloned());
            stirred.buildings.extend(r.buildings.iter().cloned());
        }
        stirred
    }

    /// Whether it lists the same ids as another, for the debug check.
    #[cfg(debug_assertions)]
    fn lists_as(&self, other: &Resting) -> bool {
        let same = |a: &Ids, b: &Ids| a.len() == b.len() && a.keys().all(|id| b.contains_key(id));
        same(&self.residents, &other.residents)
            && same(&self.buildings, &other.buildings)
            && same(&self.horses, &other.horses)
            && same(&self.piles, &other.piles)
            && same(&self.carriages, &other.carriages)
            && same(&self.cities, &other.cities)
    }
}

/// What the kept [`Resting`] was read from: which world and how often a city went to rest or woke in
/// it.
type Read = (u64, u64);

/// What rests as last read.
struct KeptResting {
    read: Read,
    /// Another number each time it is read.
    change: u64,
    resting: Rc<Resting>,
    /// What stirred at each of the last readings, the latest at `change`.
    stirred: VecDeque<Stirred>,
}

/// How many readings back the positions of what is awake can still be brought up to date from what
/// stirred since.
const READINGS_KEPT: usize = 8;

/// What rests in this world, if anything does, and a number that changes when that changes.
fn resting(world: &WorldState) -> Option<(u64, Rc<Resting>)> {
    if world.rest_changes == 0 || world.city_rests.is_empty() {
        return None;
    }
    let read = (world.which.number(), world.rest_changes);
    let (change, resting) = RESTING.with(|kept| {
        let mut kept = kept.borrow_mut();
        // A change or a few from the same world: only what stirred is read.
        let near = |k: &KeptResting| k.read.0 == read.0 && k.read.1 <= read.1;
        match kept.as_mut().filter(|k| near(k)) {
            Some(k) if k.read == read => {}
            Some(k) => {
                let stirred = Rc::make_mut(&mut k.resting).bring_to(world);
                k.read = read;
                k.change += 1;
                k.stirred.push_back(stirred);
                if k.stirred.len() > READINGS_KEPT {
                    k.stirred.pop_front();
                }
            }
            None => {
                let mut resting = Resting::default();
                resting.bring_to(world);
                let change = kept.as_ref().map_or(1, |k| k.change + 1);
                let stirred = VecDeque::new();
                *kept = Some(KeptResting { read, change, resting: Rc::new(resting), stirred });
            }
        }
        let kept = kept.as_ref().expect("just read");
        (kept.change, kept.resting.clone())
    });
    #[cfg(debug_assertions)]
    {
        let mut all = Resting::default();
        all.bring_to(world);
        assert!(resting.lists_as(&all), "what a resting city lists changed while it rests");
    }
    (!resting.cities.is_empty()).then_some((change, resting))
}

/// What stirred since the reading `change`, oldest first, by which of its lists `of` picks; none
/// when that is too long ago.
fn stirred_since(change: u64, of: fn(&Stirred) -> &Vec<String>) -> Option<Vec<String>> {
    RESTING.with(|kept| {
        let kept = kept.borrow();
        let kept = kept.as_ref()?;
        let readings = kept.change.checked_sub(change)? as usize;
        let from = kept.stirred.len().checked_sub(readings)?;
        Some(kept.stirred.iter().skip(from).flat_map(|s| of(s).iter().cloned()).collect())
    })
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
        .inspect(|_| {
            #[cfg(test)]
            VISITED.with(|n| n.set(n.get() + 1));
        })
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

/// What the kept positions of a list were read from: the list and what rests.
type Stamp = (ListStamp, u64);

/// The awake positions of one of the world's lists, kept until the list or what rests changes.
type Kept = RefCell<Option<(Stamp, Rc<[u32]>, ListFollower)>>;

thread_local! {
    static RESTING: RefCell<Option<KeptResting>> = const { RefCell::new(None) };
    static RESIDENTS: Kept = const { RefCell::new(None) };
    static HORSES: Kept = const { RefCell::new(None) };
    static BUILDINGS: Kept = const { RefCell::new(None) };
    static PILES: Kept = const { RefCell::new(None) };
    static CITIES: Kept = const { RefCell::new(None) };
}

#[cfg(test)]
thread_local! {
    /// How many entries of the world's lists the index handed out, for the tests that count what
    /// a tick goes through.
    pub static VISITED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How one of the lists is brought up to date: which of it stirred, and where one stands by its id.
type ById = (fn(&Stirred) -> &Vec<String>, fn(&WorldState, &str) -> Option<usize>);

/// The awake positions of `list`: every one while nothing rests, without reading the list.
fn positions<T>(
    world: &WorldState,
    list: &[T],
    kept: &'static std::thread::LocalKey<Kept>,
    id_of: impl Fn(&T) -> &str,
    ids: impl Fn(&Resting) -> &Ids,
    by_id: Option<ById>,
) -> Positions {
    let Some((change, resting)) = resting(world) else { return Positions(At::All(0..list.len())) };
    let stamp = (list_stamp(world, list, |x, h| id_of(x).hash(h)), change);
    let awake = |x: &T| !ids(&resting).contains_key(id_of(x));
    let at = kept.with(|k| {
        let mut k = k.borrow_mut();
        match &*k {
            Some((s, at, _)) if *s == stamp => at.clone(),
            _ => {
                // Few came or went and only some cities stirred: those of theirs move in or out.
                let same_world = k.as_mut().filter(|((was, _), ..)| was.same_world(&stamp.0));
                let brought = same_world.and_then(|((was, change), at, follower)| {
                    let mut at = at.clone();
                    if *was != stamp.0 {
                        let changes = follower.changes(list, |x, h| id_of(x).hash(h))?;
                        let stayed = at.iter().filter_map(|&i| changes.now(i as usize));
                        let new = (changes.new_from..list.len()).filter(|&i| awake(&list[i]));
                        at = stayed.chain(new).map(|i| i as u32).collect();
                    }
                    if *change == stamp.1 {
                        return Some(at);
                    }
                    let (of, find) = by_id?;
                    let ids = stirred_since(*change, of)?;
                    let mut stirred: Vec<u32> =
                        ids.iter().filter_map(|id| find(world, id)).map(|i| i as u32).collect();
                    stirred.sort_unstable();
                    stirred.dedup();
                    let mut now: Vec<u32> =
                        at.iter().copied().filter(|i| stirred.binary_search(i).is_err()).collect();
                    now.extend(stirred.iter().filter(|&&i| awake(&list[i as usize])));
                    now.sort_unstable();
                    Some(now.into())
                });
                if let Some(at) = brought {
                    let kept = k.as_mut().expect("it was brought up to date");
                    (kept.0, kept.1) = (stamp, at.clone());
                    return at;
                }
                let all = list.iter().enumerate().filter(|(_, x)| awake(x));
                let at: Rc<[u32]> = all.map(|(i, _)| i as u32).collect();
                *k = Some((stamp, at.clone(), ListFollower::of(list, |x, h| id_of(x).hash(h))));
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
    ($all:ident, $at:ident, $indices:ident, $item:ty, $kept:ident, $what:literal, $by_id:expr) => {
        #[doc = concat!("Where the awake ", $what, " stand in the world's list, in its order.")]
        pub fn $indices(world: &WorldState) -> Positions {
            positions(world, &world.$all, &$kept, |x| &x.id, |r| &r.$all, $by_id)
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

awake!(
    residents,
    residents_at,
    resident_indices,
    Resident,
    RESIDENTS,
    "residents",
    Some((|s| &s.residents, resident_index))
);
awake!(horses, horses_at, horse_indices, Horse, HORSES, "horses", None);
awake!(
    buildings,
    buildings_at,
    building_indices,
    Building,
    BUILDINGS,
    "buildings",
    Some((|s| &s.buildings, building_index))
);
awake!(piles, piles_at, pile_indices, Pile, PILES, "piles", None);
awake!(cities, cities_at, city_indices, City, CITIES, "cities", None);

/// The awake cities the game runs, by id, in the world's order.
pub fn npc_city_ids(world: &WorldState) -> Vec<String> {
    cities(world).filter(|c| c.realm_id.is_none()).map(|c| c.id.clone()).collect()
}

/// Every city the game runs, by id, in the world's order, the resting ones too: whoever of theirs
/// is out in the land is awake and led on tick by tick, while those at home rest and nothing is
/// planned (`CONTEXT.md`: Resting city).
pub fn led_city_ids(world: &WorldState) -> Vec<String> {
    // all: their people out in the land.
    world.cities.iter().filter(|c| c.realm_id.is_none()).map(|c| c.id.clone()).collect()
}

/// Whether the resident, horse, building, pile, carriage or city with this id rests.
pub fn rests(world: &WorldState, id: &str) -> bool {
    resting(world).is_some_and(|(_, r)| {
        [&r.residents, &r.horses, &r.buildings, &r.piles, &r.carriages, &r.cities]
            .into_iter()
            .any(|ids| ids.contains_key(id))
    })
}

/// Whether the resident, building or pile with this id rests and is still in the world: the city of
/// one that is gone wakes only at the end of the tick.
pub fn rests_and_is_there(world: &WorldState, id: &str) -> bool {
    resting(world).is_some_and(|(_, r)| {
        (r.residents.contains_key(id) && resident_index(world, id).is_some())
            || (r.buildings.contains_key(id) && building_index(world, id).is_some())
            || (r.piles.contains_key(id) && crate::world_index::pile_index(world, id).is_some())
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::npc_test_world::{village, Runner};
    use csp_shared::time::TICKS_PER_GAME_DAY;
    use csp_shared::world::Good;

    /// The world's first city rests with these residents and all the world's buildings, horses and
    /// piles, on a day that adds nothing.
    fn rest(world: &mut WorldState, residents: &[String]) {
        let city = world.cities[0].id.clone();
        rest_city(world, &city, residents);
        let Some(CityRest::Resting(rest)) = world.city_rests.get_mut(&city) else { return };
        rest.buildings = world.buildings.iter().map(|b| b.id.clone()).collect();
        rest.piles = world.piles.iter().map(|p| p.id.clone()).collect();
        rest.horses = world.horses.iter().map(|h| h.id.clone()).collect();
    }

    /// The city rests with these residents and its buildings, on a day that adds nothing.
    pub(crate) fn rest_city(world: &mut WorldState, city: &str, residents: &[String]) {
        let at = |id: &String| {
            let r = world.residents.iter().find(|r| r.id == *id).expect("a resident");
            (id.clone(), csp_shared::world::Tile { x: r.x, y: r.y })
        };
        let rest = csp_shared::world::Resting {
            since: world.tick,
            days: 0,
            until: u64::MAX,
            day: csp_shared::world::MeasuredDay {
                jobs: Default::default(),
                until: 0,
                from: 0,
                to: TICKS_PER_GAME_DAY as u64,
                adds: Default::default(),
                least: Default::default(),
                food_peak: 0.0,
                standing: 0,
                sites: 0,
                stood: residents.iter().map(at).collect(),
            },
            buildings: crate::world_index::city_buildings(world, city)
                .map(|b| b.id.clone())
                .collect(),
            piles: Vec::new(),
            horses: Vec::new(),
            carriages: Vec::new(),
        };
        world.city_rests.insert(city.to_string(), CityRest::Resting(rest));
        world.rest_changes += 1;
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
        rest(world, std::slice::from_ref(&second));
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

    /// Another world in the place of the last one, with as many rests and wakings behind it, is asked
    /// what rests in it.
    #[test]
    fn another_worlds_rest_is_not_taken_for_this_ones() {
        let mut last = village(None).world;
        let mut other = last.clone();
        let ids: Vec<String> = last.residents.iter().map(|r| r.id.clone()).collect();
        rest(&mut last, &ids[1..2]);
        assert!(rests(&last, &ids[1]) && residents(&last).count() == ids.len() - 1);
        other.cities = std::mem::take(&mut last.cities);
        other.residents = std::mem::take(&mut last.residents);
        drop(last);
        rest(&mut other, &ids[2..4]);
        assert!(!rests(&other, &ids[1]) && rests(&other, &ids[2]));
        assert!(residents(&other)
            .map(|r| &r.id)
            .eq(ids.iter().filter(|id| !ids[2..4].contains(id))));
    }

    /// No step plays what rests: a village that rests as a whole stays as it is, over the turn of
    /// a day too, but for what goes on by the day: its buildings decay and its Food spoils.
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
        let all: Vec<String> = v.world.residents.iter().map(|r| r.id.clone()).collect();
        rest(&mut v.world, &all);
        for _ in 0..40 {
            runner.step(&mut v.world, &v.terrain);
        }
        before.tick = v.world.tick;
        (before.city_rests, before.rest_changes) =
            (v.world.city_rests.clone(), v.world.rest_changes);
        let food = |b: &Building| b.stock.as_ref().and_then(|s| s.get(&Good::Food)).copied();
        for (b, now) in before.buildings.iter_mut().zip(&v.world.buildings) {
            assert!(b.decay.unwrap_or(0.0) <= now.decay.unwrap_or(0.0));
            assert!(food(b) >= food(now), "nothing is eaten or made, only spoiled");
            b.decay = now.decay;
            if let (Some(stock), Some(left)) = (&mut b.stock, food(now)) {
                stock.insert(Good::Food, left);
            }
        }
        assert_eq!(v.world, before);
    }
}
