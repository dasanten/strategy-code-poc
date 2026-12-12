//! Travellers and the cities they come to (`CONTEXT.md`: Traveller, Waking): whoever comes within
//! `REST_WAKE_MARGIN` tiles of a resting city's reach wakes it in the fine step they come, before
//! they can see or touch anything in it ([`met`]), and so does a blow at anyone or anything of it
//! ([`struck`]). What its visitors hold is noted tick by tick ([`Visits::touched`]), so that a
//! city nobody brought or took anything goes back to rest on the same measured day. Its own people
//! who set out and come home are followed in `goings`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use csp_shared::world::{CityRest, Good, Resident, ResidentOrder, Stock, WorldState};

use super::goings::Goings;
use super::home::{errand_of, in_own_reach, on_business, AtHome};
use super::{wake, Why, DAY};
use crate::awake;
use crate::combat::StrikeAction;
use crate::queries::names::held;
use crate::queries::reach::Reaches;
use crate::running::RunningOrder;
use crate::tick::Scratch;
use crate::walking::StepAction;
use crate::world_index::{building_by_id, horse_index, resident_by_id};

/// What somebody or something a traveller has with them holds, and how full they are.
#[derive(Debug, Clone, PartialEq)]
struct Holds {
    goods: Stock,
    hunger: Option<f64>,
    /// In the reach of the city, not only near it.
    inside: bool,
    /// In the reach of another city: what they take, bring or eat there is that city's, as a
    /// scout's Food for the way from their own storage.
    elsewhere: bool,
    /// Their Food spoils at the end of a day, as a resident's or a carriage's.
    spoils: bool,
}

/// The visitors of a city by id: people, their carriages and vessels, and the horses near.
type Party = HashMap<String, Holds>;

/// Who moved in the fine step under way, and who was near the cities kept awake by a visit as the
/// last tick ended. Scratch: never saved.
#[derive(Debug, Default)]
pub struct Visits {
    moved: Vec<String>,
    /// The horses and carriages that went along with them.
    taken: Vec<String>,
    parties: BTreeMap<String, Party>,
    /// The people of the cities whose day is measured or kept.
    pub goings: Goings,
}

impl Visits {
    /// Notes the steps of a fine step, for [`met`]: nobody else can have come anywhere.
    pub fn note(&mut self, world: &WorldState, steps: &[StepAction]) {
        if world.city_rests.is_empty() {
            return;
        }
        for s in steps {
            self.moved.push(s.resident_id.clone());
            self.taken.extend(s.carriage_id.iter().chain(&s.horse_id).cloned());
        }
    }

    /// The cities kept awake on a measured day that a visitor gave something to or took something
    /// from since the last tick, died in or came to other than over the land. What they ate of
    /// their own is none of the city's.
    pub fn touched(&mut self, world: &WorldState, reaches: &Reaches) -> Vec<String> {
        let now = parties(world, reaches);
        let before = std::mem::replace(&mut self.parties, now);
        let touched = |(id, now): (&String, &Party)| {
            let before = before.get(id)?;
            changed_hands(world, before, now).then(|| id.clone())
        };
        self.parties.iter().filter_map(touched).collect()
    }
}

/// Whether the visitors gave or took anything between two ticks. What they hand each other
/// doesn't count, nor who only came near or left.
fn changed_hands(world: &WorldState, before: &Party, now: &Party) -> bool {
    if now.iter().any(|(id, h)| h.inside && !before.contains_key(id)) {
        return true;
    }
    let is_there = |id: &String| {
        // all: one of a few, looked up by its id.
        resident_by_id(world, id).is_some()
            || world.carriages.iter().any(|k| k.id == *id)
            || world.vessels.iter().any(|v| v.id == *id)
            || horse_index(world, id).is_some()
    };
    let mut more: HashMap<Good, f64> = HashMap::new();
    for (id, was) in before {
        let Some(is) = now.get(id) else {
            if was.inside && !is_there(id) {
                return true;
            }
            continue;
        };
        if was.elsewhere || is.elsewhere {
            continue;
        }
        for (good, n) in &is.goods {
            *more.entry(*good).or_default() += n;
        }
        // What went bad on them as the day ended is none of the city's (`spoilage`).
        if was.spoils && world.tick > 0 && world.tick.is_multiple_of(DAY) {
            let food = held(&was.goods, Good::Food);
            let spoilt = crate::spoilage::spoils(world.seed, world.tick - 1, id, food);
            *more.entry(Good::Food).or_default() += spoilt;
        }
        for (good, n) in &was.goods {
            *more.entry(*good).or_default() -= n;
        }
        if is.hunger > was.hunger {
            *more.entry(Good::Food).or_default() += 1.0;
        }
    }
    more.values().any(|n| n.abs() > 1e-9)
}

/// Those near each city that is awake on a measured day, but for its own home routine.
fn parties(world: &WorldState, reaches: &Reaches) -> BTreeMap<String, Party> {
    let visited = world.city_rests.iter().filter_map(|(id, rest)| match rest {
        CityRest::Measured(_) => Some((id.clone(), Party::new())),
        CityRest::Measuring(_) | CityRest::Resting(_) => None,
    });
    let mut out: BTreeMap<String, Party> = visited.collect();
    if out.is_empty() {
        return out;
    }
    let business = on_business(world, reaches);
    // `at`: the city whose reach they are in.
    let mut put = |city: &str, id: &str, goods: Stock, (hunger, spoils), at: Option<&str>| {
        if let Some(party) = out.get_mut(city) {
            let (inside, elsewhere) = (at == Some(city), at.is_some_and(|at| at != city));
            party.insert(id.to_string(), Holds { goods, hunger, inside, elsewhere, spoils });
        }
    };
    let home = AtHome::new(world, reaches);
    for r in awake::residents(world) {
        let near = reaches.cities_near(r.x as i32, r.y as i32);
        if near.is_empty() || (!business.contains(&r.id) && home.city(r).is_some()) {
            continue;
        }
        let inside = reaches.city_at(r.x as i32, r.y as i32);
        // Whoever was sent out is no visitor of their own city (`goings`).
        let own = r.city_id.as_deref();
        for city in near.into_iter().filter(|c| own != Some(*c)) {
            put(city, &r.id, r.carried.clone(), (Some(r.hunger), true), inside);
        }
    }
    // The city's own carriages stay out of it, but for those that go from city to city.
    let caravans = world.caravans.iter().map(|c| c.carriage_id.as_str());
    let traders = world.traders.iter().map(|t| t.carriage_id.as_str());
    let on_the_road: HashSet<&str> = caravans.chain(traders).collect();
    for k in &world.carriages {
        let own = k.city_id.as_deref().filter(|_| !on_the_road.contains(k.id.as_str()));
        let inside = reaches.city_at(k.x as i32, k.y as i32);
        for city in reaches.cities_near(k.x as i32, k.y as i32) {
            if own != Some(city) {
                put(city, &k.id, k.load.clone(), (None, true), inside);
            }
        }
    }
    // A vessel or horse comes no further than near.
    let near_only =
        |city, x: f64, y: f64| reaches.city_at(x as i32, y as i32).filter(|c| *c != city);
    for v in world.vessels.iter().filter(|v| v.rower_id.is_some() || !v.crew_ids.is_empty()) {
        for city in reaches.cities_near(v.x as i32, v.y as i32) {
            put(city, &v.id, v.load.clone(), (None, false), near_only(city, v.x, v.y));
        }
    }
    for h in awake::horses(world) {
        for city in reaches.cities_near(h.x as i32, h.y as i32) {
            if h.city_id.as_deref() != Some(city) {
                put(city, &h.id, Stock::new(), (Some(h.hunger), false), near_only(city, h.x, h.y));
            }
        }
    }
    out
}

/// Whom somebody comes to.
pub struct Comes<'w> {
    reaches: &'w Reaches,
    home: AtHome<'w>,
}

impl<'w> Comes<'w> {
    pub fn new(world: &'w WorldState, reaches: &'w Reaches) -> Self {
        Comes { reaches, home: AtHome::new(world, reaches) }
    }

    /// The cities a resident comes to as a traveller: those whose reach they are in or near. Their
    /// own only once they are in its reach, and then only that. None for who is on the land between
    /// their city and a workplace and was not sent out.
    pub fn to(&self, r: &Resident) -> Vec<&'w str> {
        let own = r.city_id.as_deref();
        if let Some(home) = own.and(self.reaches.city_at(r.x as i32, r.y as i32)) {
            if Some(home) == own {
                return vec![home];
            }
        }
        let mut near = self.reaches.cities_near(r.x as i32, r.y as i32);
        near.retain(|c| own != Some(c));
        // Asked last, as it takes the longest.
        if !near.is_empty() && self.home.city(r).is_some() {
            near.clear();
        }
        near
    }
}

/// Whether any city rests.
fn any_rests(world: &WorldState) -> bool {
    world.city_rests.values().any(|r| matches!(r, CityRest::Resting(_)))
}

/// Wakes the resting cities that whoever moved in this fine step came to, before they strike, and
/// one whose horse or carriage they took along.
pub fn met(world: &mut WorldState, scratch: &mut Scratch, size: i32) {
    let moved = std::mem::take(&mut scratch.rest.visits.moved);
    let taken = std::mem::take(&mut scratch.rest.visits.taken);
    if moved.is_empty() || !any_rests(world) {
        return;
    }
    let reaches = super::reaches::kept(world, size);
    let mut woken: BTreeSet<&str> = BTreeSet::new();
    let comes = Comes::new(world, &reaches);
    for r in moved.iter().filter_map(|id| resident_by_id(world, id)) {
        woken.extend(comes.to(r));
    }
    let woken: Vec<String> = woken.into_iter().map(str::to_string).collect();
    let robbed: Vec<String> = resting(world)
        .filter(|(_, r)| taken.iter().any(|t| r.carriages.contains(t) || r.horses.contains(t)))
        .map(|(id, _)| id.clone())
        .collect();
    for (ids, why) in [(robbed, Why::Changed), (woken, Why::Traveller)] {
        for id in ids {
            if super::days::rest_of(world, &id).is_some() {
                wake(world, scratch, &id, why);
            }
        }
    }
}

fn resting(world: &WorldState) -> impl Iterator<Item = (&String, &csp_shared::world::Resting)> {
    world.city_rests.iter().filter_map(|(id, rest)| match rest {
        CityRest::Resting(r) => Some((id, r)),
        CityRest::Measuring(_) | CityRest::Measured(_) => None,
    })
}

/// The city of a resident or building.
fn city_of<'w>(world: &'w WorldState, id: &str) -> Option<&'w str> {
    let city = match resident_by_id(world, id) {
        Some(r) => &r.city_id,
        None => &building_by_id(world, id)?.city_id,
    };
    city.as_deref()
}

/// Ends the measured day of whoever is struck, before the blows fall: on the way to a workplace
/// somebody at rest may stand further from everything than anyone near wakes them. Not of one out in
/// the land, who is none of the routine, until they go Down or die (`goings`, `home`).
pub fn struck(world: &mut WorldState, scratch: &mut Scratch, strikes: &[StrikeAction], size: i32) {
    if world.city_rests.is_empty() {
        return;
    }
    let mut cities: BTreeSet<String> = BTreeSet::new();
    for id in strikes.iter().map(|s| &s.target_id) {
        let Some(city) = city_of(world, id) else { continue };
        if matches!(world.city_rests.get(city), None | Some(CityRest::Measuring(_))) {
            continue;
        }
        let far = resident_by_id(world, id).is_some_and(|r| {
            let reaches = super::reaches::kept(world, size);
            !in_own_reach(&reaches, r, (r.x, r.y)) && AtHome::new(world, &reaches).city(r).is_none()
        });
        if !far {
            cities.insert(city.to_string());
        }
    }
    for id in cities {
        wake(world, scratch, &id, Why::Changed);
    }
}

/// The cities whose walls someone batters, throws at or climbs now.
pub fn besieged(world: &WorldState) -> HashSet<&str> {
    let at_a_wall = |r: &Resident| match &r.order {
        // A blow is told of as it falls (`struck`).
        None | Some(ResidentOrder::Attack(_)) => None,
        Some(o) => o.ties().strikes.and_then(|wall| city_of(world, wall)),
    };
    awake::residents(world).filter_map(at_a_wall).collect()
}

/// The cities someone who is no resident at home there is in or near, so that they stay awake, and
/// who it is, for a run that reports it: a stranger, or one of its own sent out who has not left yet.
pub fn visited(world: &WorldState, reaches: &Reaches) -> HashMap<String, &'static str> {
    let comes = Comes::new(world, reaches);
    let mut out = HashMap::new();
    for r in awake::residents(world) {
        let here = reaches.city_at(r.x as i32, r.y as i32);
        if here.is_none() || r.city_id.as_deref() != here {
            out.extend(comes.to(r).into_iter().map(|c| (c.to_string(), "somebody near")));
        } else if let Some(city) = here.filter(|_| comes.home.city(r).is_none()) {
            out.entry(city.to_string()).or_insert_with(|| errand_of(world, r));
        }
    }
    out
}

#[cfg(test)]
mod tests;
