//! Who stands near a place, while nobody moves.
//!
//! The NPC steps ask for each city awake who stands in its area, at its gates or in sight of it.
//! Until what [`hold`] returns is dropped, where everyone stands is noted once by square, and
//! [`near`] hands out those around a place instead of everybody. Only a step in which nobody walks
//! may hold it; whoever boards or gets off by an order given in it says so ([`moved`]). A debug build
//! checks that nobody else did.

use std::cell::RefCell;

use csp_shared::balance::CITY_AREA_MARGIN;
use csp_shared::footprint::LARGEST_SIDE;
use csp_shared::terrain::{wrap, wrap_delta};
use csp_shared::world::WorldState;

use crate::queries::city_area::is_city_building;
use crate::world_index::{buildings_of_city, list_stamp, ListStamp};

/// Tiles along a side of a square.
const SQUARE: i32 = 32;

/// Everyone by the square they stand in.
struct Crowd {
    list: ListStamp,
    across: i32,
    /// Where each square's people begin in `people`, one more than there are squares.
    starts: Vec<u32>,
    /// Where they are in `world.residents`, square by square, in its order.
    people: Vec<u32>,
}

impl Crowd {
    // all: where each one stands.
    fn of(world: &WorldState, size: i32) -> Self {
        let across = 1.max(size / SQUARE);
        let squares: Vec<usize> = world
            .residents
            .iter()
            .map(|r| square(r.y as i32, size, across) * across + square(r.x as i32, size, across))
            .map(|k| k as usize)
            .collect();
        let mut starts = vec![0u32; (across * across + 1) as usize];
        for &k in &squares {
            starts[k + 1] += 1;
        }
        for k in 1..starts.len() {
            starts[k] += starts[k - 1];
        }
        let mut next = starts.clone();
        let mut people = vec![0u32; squares.len()];
        for (i, &k) in squares.iter().enumerate() {
            people[next[k] as usize] = i as u32;
            next[k] += 1;
        }
        Crowd { list: stamp(world), across, starts, people }
    }
}

fn square(v: i32, size: i32, across: i32) -> i32 {
    (across - 1).min(wrap(v, size) / SQUARE)
}

// all: which list it is, not who is in it.
fn stamp(world: &WorldState) -> ListStamp {
    use std::hash::Hash;
    list_stamp(world, &world.residents, |r, h| r.id.hash(h))
}

thread_local! {
    /// The map's size while nobody moves, and where everyone stands once somebody asked.
    static HELD: RefCell<Option<(i32, Option<Crowd>)>> = const { RefCell::new(None) };
}

/// Nobody moves while this is there.
#[must_use]
pub struct Held(());

impl Drop for Held {
    fn drop(&mut self) {
        HELD.with(|h| *h.borrow_mut() = None);
    }
}

/// Nobody moves on a map `size` tiles across until what it returns is dropped: where everyone
/// stands is read the first time somebody asks, and again when some came or died.
pub fn hold(size: i32) -> Held {
    HELD.with(|h| *h.borrow_mut() = Some((size, None)));
    Held(())
}

/// Somebody stands elsewhere by an order just given (they boarded, took the oars or got off): where
/// everyone stands is read again when somebody next asks.
pub fn moved() {
    HELD.with(|h| {
        if let Some((_, kept)) = &mut *h.borrow_mut() {
            *kept = None;
        }
    });
}

/// Where in `world.residents`, in its order, everyone is who stands at most `tiles` from (x, y) in
/// both directions, and some who stand further. None while nothing is held.
pub fn held_near(
    world: &WorldState,
    (x, y): (i32, i32),
    tiles: i32,
    size: i32,
) -> Option<Vec<usize>> {
    HELD.with(|h| {
        let mut h = h.borrow_mut();
        let (_, kept) = h.as_mut().filter(|(held, _)| *held == size)?;
        let crowd = match kept.take().filter(|c| c.list == stamp(world)) {
            Some(crowd) => kept.insert(crowd),
            None => kept.insert(Crowd::of(world, size)),
        };
        #[cfg(debug_assertions)]
        {
            let now = Crowd::of(world, size);
            assert!(
                now.starts == crowd.starts && now.people == crowd.people,
                "somebody moved while crowd::hold said nobody does"
            );
        }
        let (n, across) = (2 * tiles / SQUARE + 2, crowd.across);
        if n >= across {
            return None;
        }
        let spread = |v: i32| {
            // The last square is the wider one where the map is no multiple of a square.
            let mut squares: Vec<i32> = (0..=2 * tiles)
                .step_by(SQUARE as usize)
                .chain([2 * tiles])
                .map(|d| square(v - tiles + d, size, across))
                .collect();
            squares.dedup();
            squares
        };
        let mut out: Vec<usize> = Vec::new();
        let columns = spread(x);
        for row in spread(y) {
            for column in &columns {
                let k = (row * across + column) as usize;
                let (from, to) = (crowd.starts[k] as usize, crowd.starts[k + 1] as usize);
                out.extend(crowd.people[from..to].iter().map(|&i| i as usize));
            }
        }
        out.sort_unstable();
        out.dedup();
        Some(out)
    })
}

/// As [`held_near`], everybody while nothing is held.
// all: whoever asks goes through them as it would through the world's list.
pub fn near(world: &WorldState, at: (i32, i32), tiles: i32, size: i32) -> Vec<usize> {
    held_near(world, at, tiles, size).unwrap_or_else(|| (0..world.residents.len()).collect())
}

/// Everyone who may stand in the city's area or at most `tiles` from it, as [`near`].
pub fn in_area(world: &WorldState, city_id: &str, tiles: i32, size: i32) -> Vec<usize> {
    let mut buildings = buildings_of_city(world, city_id).filter(|(_, b)| is_city_building(b));
    let Some((_, first)) = buildings.next() else { return Vec::new() };
    let (x, y) = (first.x as i32, first.y as i32);
    let away = |b: &csp_shared::world::Building| {
        wrap_delta(x, b.x as i32, size).abs().max(wrap_delta(y, b.y as i32, size).abs())
    };
    let furthest = buildings.map(|(_, b)| away(b)).max().unwrap_or(0);
    near(world, (x, y), furthest + LARGEST_SIDE + CITY_AREA_MARGIN as i32 + tiles, size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::world_with_city;

    #[test]
    fn everyone_near_is_among_those_handed_out() {
        let (mut world, terrain) = world_with_city();
        let size = terrain.size;
        let one = world.residents[0].clone();
        for n in 0..400 {
            let mut r = one.clone();
            r.id = format!("crowd{n}");
            (r.x, r.y) = (f64::from(n * 37 % size), f64::from(n * 101 % size));
            world.residents.push(r);
        }
        let held = hold(size);
        let mut fewer = 0;
        for (at, tiles) in [((0, 0), 5), ((size - 1, 3), 20), ((size / 2, size / 3), 33)] {
            let found = near(&world, at, tiles, size);
            assert!(found.is_sorted());
            fewer += usize::from(found.len() < world.residents.len());
            for (i, r) in world.residents.iter().enumerate() {
                let gap = |a: i32, b: f64| wrap_delta(a, b as i32, size).abs();
                let close = gap(at.0, r.x) <= tiles && gap(at.1, r.y) <= tiles;
                assert!(!close || found.contains(&i), "{} at {} {}", r.id, r.x, r.y);
            }
        }
        assert_eq!(fewer, 3);
        drop(held);
        assert_eq!(near(&world, (0, 0), 1, size).len(), world.residents.len());
    }
}
