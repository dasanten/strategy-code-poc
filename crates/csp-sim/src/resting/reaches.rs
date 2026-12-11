//! The cities' reaches kept from tick to tick: working them out goes through every building, and
//! they change only when one is finished, torn down, ruined, rebuilt or changes city.

use std::cell::{Cell, RefCell};
use std::hash::Hash;
use std::rc::Rc;

use csp_shared::world::WorldState;

use crate::queries::reach::Reaches;
use crate::world_index::{list_stamp, lookup_stamp, ListStamp, LookupStamp};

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

/// What the reaches were read from: the buildings and the changes made to them in place, the map's
/// size and the cities.
type Stamp = (LookupStamp, u64, ListStamp);

thread_local! {
    static KEPT: RefCell<Option<(Stamp, Rc<Reaches>)>> = const { RefCell::new(None) };
}

/// The reaches of the world's cities as it is now, on a map `size` tiles across; only what came,
/// went or changed since the last time is worked out. Scratch: never saved, the same from a loaded
/// save.
pub fn kept(world: &WorldState, size: i32) -> Rc<Reaches> {
    // all: which cities there are.
    let cities = list_stamp(world, &world.cities, |c, h| c.id.hash(h));
    let stamp = (lookup_stamp(world, size), places_changes(), cities);
    let reaches = KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        let was = kept.take();
        let same_map =
            was.filter(|((list, _, _), _)| list.2 == size && list.0.same_world(&stamp.0 .0));
        let mut reaches = same_map.unwrap_or_else(|| (stamp, Rc::new(Reaches::of(world, size))));
        if reaches.0 != stamp {
            if !Rc::make_mut(&mut reaches.1).follow(world) {
                reaches.1 = Rc::new(Reaches::of(world, size));
            }
            #[cfg(debug_assertions)]
            assert!(reaches.1.right(world), "the reaches followed the buildings wrong");
            reaches.0 = stamp;
        }
        let out = reaches.1.clone();
        *kept = Some(reaches);
        out
    });
    #[cfg(debug_assertions)]
    assert!(
        reaches.is_current(world),
        "a building changed in place what a city reaches:          call resting::reaches::places_changed() after changing it"
    );
    reaches
}
