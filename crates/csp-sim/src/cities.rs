//! Cities as places (`CONTEXT.md`: City building, Outpost storage, Town hall).

use crate::world_index::city_index;
use std::collections::HashSet;

use csp_shared::world::{BuildingKind, City, WorldState};

use crate::names::unique_name;
use crate::random::hash_str;

use crate::queries::city_area::{is_city_building, Settled};

/// Brings every building's city up to date with where the buildings stand
/// (`updateCityMembership`): each finished city building belongs to the city whose chain it is
/// part of, or to none. A farm or stable keeps the city it was laid out for while that city
/// exists. A storage a city takes in is that city's; one cut off from its city stays its realm's,
/// as an outpost storage. `size` is the map's.
pub fn update_city_membership(world: &mut WorldState, size: i32) {
    // Only what is chained to a building that came, went or changed is settled again.
    let changes = SETTLED.with(|s| s.borrow().changes(world, size));
    let mut moved = false;
    for (i, city) in changes {
        let city = city.map(|c| &world.cities[c].id);
        let b = &mut world.buildings[i as usize];
        if b.kind == BuildingKind::Storage {
            let last = b.city_id.as_ref().and_then(|id| world.cities.iter().find(|c| c.id == *id));
            if city.is_some() {
                b.realm_id = None;
            } else if let Some(realm) = last.and_then(|c| c.realm_id.clone()) {
                b.realm_id = Some(realm);
            }
        }
        if b.city_id.as_ref() != city {
            b.city_id = city.cloned();
            moved = true;
        }
    }
    let ids: HashSet<&str> = world.cities.iter().map(|c| c.id.as_str()).collect();
    for b in &mut world.buildings {
        if b.city_id.as_ref().is_some_and(|c| !ids.contains(c.as_str())) && !is_city_building(b) {
            b.city_id = None;
            moved = true;
        }
    }
    if moved {
        crate::world_index::forget_building_lookups();
    }
    #[cfg(debug_assertions)]
    {
        let members = crate::queries::city_area::city_membership(world, size);
        let wrong = world
            .buildings
            .iter()
            .find(|b| is_city_building(b) && b.city_id.as_ref() != members.get(&b.id));
        assert!(wrong.is_none(), "not in the city it stands in: {wrong:?}");
    }
    SETTLED.with(|s| *s.borrow_mut() = Settled::of(world, size));
}

/// Works out ahead which building is in which city, so that the first change of a building settles
/// only what it touches instead of the whole world. Changes nothing in the world. Asked for on the
/// thread that steps it.
pub fn settle_ahead(world: &WorldState, size: i32) {
    let right = |&(i, city): &(u32, Option<usize>)| {
        let b = &world.buildings[i as usize];
        b.city_id.as_ref() == city.map(|c| &world.cities[c].id)
            && (city.is_none() || b.kind != BuildingKind::Storage || b.realm_id.is_none())
    };
    // One that is not where it belongs is put there by the next change, as without this.
    if SETTLED.with(|s| s.borrow().changes(world, size)).iter().all(right) {
        SETTLED.with(|s| *s.borrow_mut() = Settled::of(world, size));
    }
}

thread_local! {
    /// What stood when every building was last put in its city. Any world may be asked about next:
    /// whatever differs from this is settled again.
    static SETTLED: std::cell::RefCell<Settled> = std::cell::RefCell::default();
}

/// City names (`CITY_NAMES`). Only flavour, like resident names.
pub const CITY_NAMES: [&str; 20] = [
    "Ashford",
    "Brackenholt",
    "Coldwater",
    "Dunmere",
    "Eastwick",
    "Fallowby",
    "Greyhaven",
    "Hartwell",
    "Ironside",
    "Juniper",
    "Kettleby",
    "Larkspur",
    "Millbrook",
    "Northam",
    "Oakhurst",
    "Pinecrest",
    "Quarrytown",
    "Redbank",
    "Stonebridge",
    "Thornbury",
];

/// The name the game gives a new city (`givenCityName`): `drawn`, or the next one of
/// `CITY_NAMES` no city has, or with a numeral once the list runs dry; marked as the game's.
pub fn given_city_name(world: &WorldState, drawn: &str) -> String {
    let taken: HashSet<String> = world.cities.iter().map(|c| c.name.clone()).collect();
    unique_name(drawn, &taken, &CITY_NAMES)
}

pub use crate::city_layout::pick_layout;

/// Founds a city around the town hall at `hall` just finished (`foundCity`), belonging to
/// `realm_id`. Its name is drawn from its id; one of no realm gets a layout. Returns the city's
/// index.
pub fn found_city(world: &mut WorldState, hall: usize, realm_id: Option<&str>) -> usize {
    let id = format!("city{}", world.next_id);
    world.next_id += 1;
    let drawn = CITY_NAMES[hash_str(&format!("{}:{id}", world.seed)) as usize % CITY_NAMES.len()];
    let name = given_city_name(world, drawn);
    let layout = realm_id.is_none().then(|| pick_layout(world.seed, &id));
    let temperament =
        realm_id.is_none().then(|| crate::temperament::pick_temperament(world.seed, &id));
    world.cities.push(City {
        id: id.clone(),
        name,
        game_name: Some(true),
        realm_id: realm_id.map(str::to_string),
        town_hall_id: world.buildings[hall].id.clone(),
        trade_org: None,
        workplace_ids: None,
        scouted: None,
        former_player: None,
        occupation: None,
        outsiders: None,
        alarmed_attackers: None,
        outweighed: None,
        threats: None,
        danger_places: None,
        layout,
        stance: None,
        retaliating: None,
        temperament,
    });
    world.buildings[hall].city_id = Some(id);
    crate::world_index::forget_building_lookups();
    world.cities.len() - 1
}

/// Dissolves a city whose town hall is gone (`dissolveCity`): its buildings and residents stay
/// (its storages as outpost storages of its realm), its residents are homeless and their pairs
/// end; horses and carriages of an NPC city belong to nobody.
pub fn dissolve_city(world: &mut WorldState, city_id: &str) {
    let Some(ci) = city_index(world, city_id) else { return };
    let city = world.cities.remove(ci);
    // Its plan goes with it: nobody runs it any more (`city-plans-sound`).
    world.city_plans.shift_remove(city_id);
    for b in &mut world.buildings {
        if b.city_id.as_deref() == Some(city_id)
            && b.kind == BuildingKind::Storage
            && b.site.is_none()
        {
            if let Some(realm) = &city.realm_id {
                b.realm_id = Some(realm.clone());
            }
        }
    }
    for r in &mut world.residents {
        if r.city_id.as_deref() == Some(city_id) {
            r.city_id = None;
            crate::world_index::residents_moved();
            r.pair = None;
        }
    }
    for h in &mut world.horses {
        if h.city_id.as_deref() == Some(city_id) {
            h.city_id = None;
        }
    }
    for k in &mut world.carriages {
        if k.city_id.as_deref() == Some(city_id) {
            k.city_id = None;
        }
    }
}

#[cfg(test)]
mod tests;
