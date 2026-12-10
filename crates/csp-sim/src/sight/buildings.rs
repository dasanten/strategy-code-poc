//! The buildings by square of the map, kept between ticks: every side looks only at those near its
//! observers.

use super::*;

/// Where each building stands, by square (`buildingsBySquare`): its place in `world.buildings`.
type BySquare = HashMap<i32, Vec<usize>>;

thread_local! {
    /// The buildings by square, with what they were read from.
    static BY_SQUARE: RefCell<Option<(LookupStamp, Rc<BySquare>)>> = const { RefCell::new(None) };
}

/// The buildings by square (`buildingsBySquare`), so every side looks only at those near its
/// observers; read again only when the list of buildings changes. A footprint is far smaller than
/// a square, so its corner's square will do.
pub(super) fn buildings_by_square(world: &WorldState, size: i32) -> Rc<BySquare> {
    let stamp = lookup_stamp(world, size);
    BY_SQUARE.with(|kept| {
        let mut kept = kept.borrow_mut();
        if let Some((_, by_square)) = kept.as_ref().filter(|(s, _)| *s == stamp) {
            return by_square.clone();
        }
        let squares = Squares::of(size);
        let mut out = BySquare::new();
        for (i, b) in world.buildings.iter().enumerate() {
            out.entry(squares.key(b.x, b.y)).or_default().push(i);
        }
        let out = Rc::new(out);
        *kept = Some((stamp, out.clone()));
        out
    })
}

/// Where in `world.buildings` the buildings stand in the squares of `spots` and those next to them,
/// in the world's order: every building up to a square's side from one of them, and more.
pub fn buildings_around(
    world: &WorldState,
    spots: impl Iterator<Item = (f64, f64)>,
    size: i32,
) -> Vec<usize> {
    let by_square = buildings_by_square(world, size);
    let squares = Squares::of(size);
    let mut near: HashSet<i32> = HashSet::new();
    for key in spots.map(|(x, y)| squares.key(x, y)).collect::<HashSet<i32>>() {
        let (row, column) = (key / squares.across, key % squares.across);
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (y, x) = (row + dy, column + dx);
                near.insert(
                    y.rem_euclid(squares.across) * squares.across + x.rem_euclid(squares.across),
                );
            }
        }
    }
    let mut out: Vec<usize> =
        near.iter().flat_map(|k| by_square.get(k).into_iter().flatten().copied()).collect();
    out.sort_unstable();
    out
}
