//! Outsiders in a City area (`CONTEXT.md`: Alarm, outsider; ADR 0028). Who is inside is plain data
//! on the city (`City::outsiders`), brought up to date once a tick: one who wasn't on it last tick
//! just came in, which raises the alarm once, and one who left drops off it, so coming back raises
//! it again. Each resident looks only at the areas near them (ADR 0016), which the reaches kept
//! between ticks tell (`resting::reaches`).

use crate::world_index::{buildings_of_city, city_index, resident_by_id, resident_index};
use std::collections::{HashMap, HashSet};

use csp_shared::balance::CITY_AREA_MARGIN;
use csp_shared::footprint::near_footprint;
use csp_shared::world::{City, Resident, WorldState};

use crate::alarms::raise_outsider;
use crate::awake;
use crate::caravans::caravan_crew;
use crate::queries::alliance::{allied, commander_of};
use crate::queries::city_area::is_city_building;
use crate::queries::names::placed;
use crate::queries::residents::is_armed;
use crate::sight::InvariantViolation;

/// The margin round a city building that its area reaches, in tiles.
const MARGIN: i32 = CITY_AREA_MARGIN as i32;

/// Whether the city keeps track of outsiders: trading posts and the HQ keep their own rules
/// (`watches`).
fn watches(city: &City) -> bool {
    city.trade_org.is_none()
}

/// The side a resident is on: their realm, else their NPC city (`r.owner ?? r.cityId`).
fn side_of(r: &Resident) -> Option<&str> {
    r.owner.as_deref().or(r.city_id.as_deref())
}

/// The side a city is on: its realm, else itself (`city.realmId ?? city.id`).
fn city_side(city: &City) -> &str {
    city.realm_id.as_deref().unwrap_or(&city.id)
}

/// Whether `r` counts as an outsider for `city`, wherever they stand (`outsiderTo`, `CONTEXT.md`:
/// Alarm): of another realm, or of another NPC city, and not allied; someone hired by the city's
/// realm or an ally of it is on its side. Crews of caravans and wandering traders are left out by
/// the caller.
fn outsider_to(world: &WorldState, city: &City, r: &Resident) -> bool {
    let Some(theirs) = side_of(r) else { return false };
    let side = city_side(city);
    if allied(world, side, theirs) {
        return false;
    }
    match commander_of(world, &r.id, r.owner.as_deref()) {
        None => true,
        Some(by) => by == theirs || !allied(world, side, &by),
    }
}

/// The buildings that make up a city's area.
fn area_of(world: &WorldState, city: &City) -> Vec<usize> {
    let all = buildings_of_city(world, &city.id).filter(|(_, b)| is_city_building(b));
    all.map(|(i, _)| i).collect()
}

/// Whether `r` stands within the area of one of `buildings`.
fn in_area(world: &WorldState, buildings: &[usize], r: &Resident, size: i32) -> bool {
    buildings.iter().any(|&b| {
        near_footprint(placed(&world.buildings[b]), (r.x as i32, r.y as i32), MARGIN, size)
    })
}

/// The outsiders standing in each watching city's area, by city index, each list in the order of
/// `world.residents` (`outsidersByCity`).
fn outsiders_by_city(world: &WorldState, size: i32) -> HashMap<usize, Vec<String>> {
    let reaches = crate::resting::reaches::kept(world, size);
    // Where each city with an area is in the world, and whose side it is on.
    let cities: Vec<Option<(usize, &str)>> = reaches
        .cities()
        .iter()
        .map(|id| city_index(world, id).map(|ci| (ci, city_side(&world.cities[ci]))))
        .collect();
    let mut inside: HashMap<usize, Vec<String>> = HashMap::new();
    let mut crew: Option<HashSet<String>> = None;
    for r in awake::residents(world) {
        let theirs = side_of(r);
        // Nearly everyone stands at home, and is done with here.
        let strange = |c: usize| cities[c].is_some_and(|(_, side)| Some(side) != theirs);
        for c in reaches.areas_at(r.x as i32, r.y as i32, strange) {
            let Some((ci, _)) = cities[c] else { continue };
            let city = &world.cities[ci];
            if !watches(city) || !outsider_to(world, city, r) {
                continue;
            }
            if crew.get_or_insert_with(|| caravan_crew(world)).contains(&r.id) {
                continue;
            }
            inside.entry(ci).or_default().push(r.id.clone());
        }
    }
    inside
}

/// Brings every city's `outsiders` up to date, and raises the alarm for each one who just came in
/// (`stepOutsiders`, `raise_outsider`). The armed go first: one alarm doesn't interrupt another,
/// so someone armed among those coming in together isn't missed for an unarmed one, who is only
/// logged.
pub fn step_outsiders(world: &mut WorldState, size: i32) {
    step_outsiders_of_resting(world, size);
    let mut inside = outsiders_by_city(world, size);
    for (ci, at_rest) in listed_at_rest(world, size) {
        let list = inside.entry(ci).or_default();
        list.extend(at_rest);
        list.sort_by_cached_key(|id| resident_index(world, id));
    }
    for ci in awake::city_indices(world) {
        let now = inside.remove(&ci);
        let city = &mut world.cities[ci];
        if now.is_none() && city.outsiders.is_none() {
            continue;
        }
        let before = std::mem::replace(&mut city.outsiders, now.clone());
        let Some(now) = now else { continue };
        let known: HashSet<String> = before.unwrap_or_default().into_iter().collect();
        let came: Vec<String> = now.into_iter().filter(|id| !known.contains(id)).collect();
        let city_id = world.cities[ci].id.clone();
        for armed in [true, false] {
            for id in &came {
                let is = resident_by_id(world, id).is_some_and(is_armed);
                if is == armed {
                    raise_outsider(world, &city_id, id, size);
                }
            }
        }
    }
}

/// Takes off a resting city's list who is no outsider in its area any more. Where two cities' areas
/// overlap, one standing there may be in the other's reach, and so leave the first at rest.
fn step_outsiders_of_resting(world: &mut WorldState, size: i32) {
    // all: the few resting cities that keep a list.
    let kept = |c: &City| c.outsiders.is_some() && awake::rests(world, &c.id);
    let resting: Vec<usize> =
        world.cities.iter().enumerate().filter(|(_, c)| kept(c)).map(|(ci, _)| ci).collect();
    if resting.is_empty() {
        return;
    }
    let crew = caravan_crew(world);
    for ci in resting {
        let left = still_listed(world, &world.cities[ci], &crew, |_| true, size);
        world.cities[ci].outsiders = (!left.is_empty()).then_some(left);
    }
}

/// Those on the lists of the cities awake whose own city rests, by city index: where two areas
/// overlap, one at home in the other city may stand in this one's. They have not left it, nor come
/// in again when their city wakes, though nobody goes through them meanwhile.
fn listed_at_rest(world: &WorldState, size: i32) -> Vec<(usize, Vec<String>)> {
    let rests = |id: &String| awake::rests(world, id);
    let listing = awake::cities_at(world)
        .filter(|(_, c)| c.outsiders.iter().flatten().any(rests))
        .collect::<Vec<_>>();
    if listing.is_empty() {
        return Vec::new();
    }
    let crew = caravan_crew(world);
    let listed =
        listing.into_iter().map(|(ci, c)| (ci, still_listed(world, c, &crew, rests, size)));
    listed.filter(|(_, ids)| !ids.is_empty()).collect()
}

/// Who of those on the city's list that `which` picks is still an outsider in its area.
fn still_listed(
    world: &WorldState,
    city: &City,
    crew: &HashSet<String>,
    which: impl Fn(&String) -> bool,
    size: i32,
) -> Vec<String> {
    let area = area_of(world, city);
    let still = |id: &&String| {
        which(id)
            && resident_by_id(world, id).is_some_and(|r| {
                outsider_to(world, city, r)
                    && !crew.contains(&r.id)
                    && in_area(world, &area, r, size)
            })
    };
    city.outsiders.iter().flatten().filter(still).cloned().collect()
}

/// Those standing in each city's area right now, as if they had always been there
/// (`noteOutsidersInside`): for a world from before cities kept track, so nobody rings for having
/// come in before there were alarms.
pub fn note_outsiders_inside(world: &mut WorldState, size: i32) {
    for (ci, list) in outsiders_by_city(world, size) {
        world.cities[ci].outsiders = Some(list);
    }
}

/// Invariant `outsiders-sound` (`outsidersSound`, ADR 0004; `CONTEXT.md`: Alarm): a city's
/// outsiders are there as of the tick that just ended: each one once, alive, of no side of the
/// city's and standing in its area. A list is never left empty, and trading posts and the HQ keep
/// none.
pub fn outsiders_sound(world: &WorldState, size: i32) -> Vec<InvariantViolation> {
    let crew = caravan_crew(world);
    let mut out = Vec::new();
    for city in &world.cities {
        let Some(list) = &city.outsiders else { continue };
        let mut problem = |message: String, ids: &[&str]| {
            let mut entity_ids = vec![city.id.clone()];
            entity_ids.extend(ids.iter().map(|id| id.to_string()));
            out.push(InvariantViolation {
                invariant: "outsiders-sound".into(),
                message: format!("{} {message}", city.id),
                entity_ids,
            });
        };
        if list.is_empty() {
            problem("keeps an empty list of outsiders".into(), &[]);
        }
        if !watches(city) {
            problem("keeps outsiders, but keeps its own rules".into(), &[]);
        }
        if list.iter().collect::<HashSet<_>>().len() != list.len() {
            problem("lists an outsider twice".into(), &[]);
        }
        let area = area_of(world, city);
        for id in list {
            match resident_by_id(world, id) {
                None => problem(format!("lists {id}, who is gone"), &[id]),
                Some(r) if !outsider_to(world, city, r) || crew.contains(id) => {
                    problem(format!("lists {id}, who is no outsider"), &[id]);
                }
                Some(r) if !in_area(world, &area, r, size) => {
                    problem(format!("lists {id}, who stands outside its area"), &[id]);
                }
                Some(_) => {}
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
