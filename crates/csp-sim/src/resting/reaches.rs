//! The cities' reaches kept from tick to tick: working them out goes through every building, and
//! they change only when one is finished, torn down, ruined, rebuilt or changes city.

use std::cell::Cell;
use std::rc::Rc;

use csp_shared::world::WorldState;

use crate::queries::reach::Reaches;

thread_local! {
    static CHANGES: Cell<u64> = const { Cell::new(0) };
}

/// Says that a building changed in place what it is to a reach: it was finished, became a ruin,
/// was rebuilt, changed city or came onto a city's books. One added or removed shows by itself.
pub fn places_changed() {
    CHANGES.with(|n| n.set(n.get() + 1));
}

/// How often [`places_changed`] was called: whatever is kept of where the cities' finished buildings
/// stand goes by it.
pub fn places_changes() -> u64 {
    CHANGES.with(Cell::get)
}

/// What the reaches were read from: the buildings (where the list is and how long), the cities,
/// the map's size and the changes made in place.
type Stamp = (usize, usize, usize, i32, u64);

/// The reaches of the world's cities, worked out again only when a building changes them. Scratch:
/// never saved, the same from a loaded save.
#[derive(Debug, Default)]
pub struct KeptReaches {
    stamp: Option<Stamp>,
    reaches: Rc<Reaches>,
    /// What the reaches go by ([`print`]): a road or a site more changes none.
    print: u64,
}

impl KeptReaches {
    /// The reaches as the world is now, on a map `size` tiles across.
    pub fn get(&mut self, world: &WorldState, size: i32) -> Rc<Reaches> {
        // all: where the list is and how long, not what is in it.
        let list = &world.buildings;
        let changes = CHANGES.with(Cell::get);
        let stamp = (list.as_ptr() as usize, list.len(), world.cities.len(), size, changes);
        if self.stamp != Some(stamp) {
            self.stamp = Some(stamp);
            let print = print(world, size);
            match Rc::get_mut(&mut self.reaches).filter(|_| self.print == print) {
                Some(same) => same.renumber(world),
                None => self.reaches = Rc::new(Reaches::of(world, size)),
            }
            self.print = print;
        }
        #[cfg(debug_assertions)]
        assert_eq!(
            self.print,
            print(world, size),
            "a building changed in place what a city reaches: \
             call resting::reaches::places_changed() after changing it"
        );
        self.reaches.clone()
    }
}

/// Everything the reaches go by, as one number.
fn print(world: &WorldState, size: i32) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = rustc_hash::FxHasher::default();
    size.hash(&mut h);
    // all: what each city reaches, resting or not.
    for b in &world.buildings {
        if crate::queries::reach::has_surroundings(b) {
            let what = (b.kind, crate::queries::city_area::is_city_building(b));
            (&b.id, b.x as i32, b.y as i32, &b.city_id, what).hash(&mut h);
        }
    }
    // all: as above.
    for c in &world.cities {
        c.id.hash(&mut h);
        c.workplace_ids.hash(&mut h);
    }
    h.finish()
}
