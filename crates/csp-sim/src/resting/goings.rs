//! A city's own people who set out and come home while its day is measured or kept (`CONTEXT.md`:
//! Awake, Measured day). Neither ends the day: from then on it is one without or with them, as if they
//! had been gone, or at home, since it began ([`Goings::step`]). What they take from the city or
//! bring to it still ends it ([`Goings::traded`]), but for their Food for the way: the city's is put right for it.

use std::collections::{HashMap, HashSet};

use csp_shared::balance::{
    HORSE_FILL_PER_FOOD, HORSE_FOOD_PER_DAY, HUNGER_DAYS, MAX_HUNGER, OWN_FOOD,
};
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{
    BuildingCount, CityRest, Good, HorseCount, MeasuredDay, Measuring, Resident, Resting, Stock,
    Tile, WorldState,
};

use super::home::{in_own_reach, of_routine, AtHome};
use super::measure::{count_resident, wear_of};
use indexmap::IndexMap;

use crate::awake;
use crate::queries::names::held;
use crate::queries::reach::Reaches;
use crate::queries::residents::hunger_factor;
use crate::survival::FILL_PER_FOOD;
use crate::wear::lasts;
use crate::world_index::{horse_by_id, resident_by_id};

/// One of a city's people, horses or carriages at the end of a tick.
#[derive(Debug, Clone)]
struct Seen {
    city: String,
    /// Of the home routine, or resting with it. Otherwise it was sent out.
    home: bool,
    /// In the reach of the city itself.
    inside: bool,
    holds: Stock,
    hunger: f64,
}

/// Everyone and everything of the cities whose day is measured or kept, by id.
#[derive(Debug, Default)]
pub struct Goings {
    /// The cities looked at as the last tick ended.
    cities: HashSet<String>,
    people: IndexMap<String, Seen>,
    horses: IndexMap<String, Seen>,
    carriages: IndexMap<String, Seen>,
    /// The people of resting cities who are out in the land, with their city.
    away: HashMap<String, String>,
    /// Those that woke since: what of them was at home was all that rested.
    woken: HashSet<String>,
}

/// Everyone and everything of the cities whose day is measured or kept, as they are now.
pub fn look(world: &WorldState, reaches: &Reaches) -> Goings {
    let asked = world.city_rests.iter().filter(|(_, r)| !matches!(r, CityRest::Resting(_)));
    let mut out = Goings { cities: asked.map(|(id, _)| id.clone()).collect(), ..Goings::default() };
    if out.cities.len() < world.city_rests.len() {
        let rests = |r: &&Resident| r.city_id.as_deref().is_some_and(|c| awake::rests(world, c));
        let away = awake::residents(world).filter(rests);
        out.away = away.filter_map(|r| Some((r.id.clone(), r.city_id.clone()?))).collect();
    }
    if out.cities.is_empty() {
        return out;
    }
    let home = AtHome::new(world, reaches);
    let of = |city: &Option<String>| city.clone().filter(|c| out.cities.contains(c));
    for r in awake::residents(world) {
        let Some(city) = of(&r.city_id) else { continue };
        let (home, inside) = (home.city(r).is_some(), in_own_reach(reaches, r, (r.x, r.y)));
        let seen = Seen { city, home, inside, holds: r.carried.clone(), hunger: r.hunger };
        out.people.insert(r.id.clone(), seen);
    }
    let taken = home.taken_along();
    let place = |id: &str, city: &str, (x, y): (f64, f64)| {
        let home = !taken.contains(id) && reaches.city_of(Some(city), x, y) == Some(city);
        (home, reaches.city_at(x as i32, y as i32) == Some(city))
    };
    for h in awake::horses(world) {
        let Some(city) = of(&h.city_id) else { continue };
        let (home, inside) = place(&h.id, &city, (h.x, h.y));
        let seen = Seen { city, home, inside, holds: Stock::new(), hunger: h.hunger };
        out.horses.insert(h.id.clone(), seen);
    }
    for k in &world.carriages {
        let Some(city) = of(&k.city_id) else { continue };
        let (home, inside) = place(&k.id, &city, (k.x, k.y));
        let seen = Seen { city, home, inside, holds: k.load.clone(), hunger: 0.0 };
        out.carriages.insert(k.id.clone(), seen);
    }
    out
}

/// Whether somebody who sets out or comes home has more on them than their own, what they use and their
/// Food: they take it from the city or bring it.
fn has_goods(holds: &Stock) -> bool {
    holds.iter().any(|(g, n)| *g != Good::Food && *n > 0.0 && lasts(*g).is_none())
}

/// What the people a city sent out and its carriages hold more of than at the last look.
#[derive(Debug, Default)]
struct Moved {
    /// But for Food, all of them together.
    goods: HashMap<Good, f64>,
    /// Food on the carriages, and in the people's hands with what they ate.
    loaded: f64,
    in_hands: f64,
    /// That of those who were and are on their way: who sets out or comes home goes by all they have
    /// (`leaves`, `comes`).
    on_the_way: f64,
}

impl Moved {
    /// Whether the city lost or got anything but the Food for their way.
    fn trades(&self) -> bool {
        let some = |n: f64| n.abs() > 1e-9;
        self.goods.values().any(|n| some(*n))
            || (some(self.loaded) && some(self.loaded + self.in_hands))
    }

    /// The Food those on their way took from the city since.
    fn for_the_way(&self) -> f64 {
        if self.loaded == 0.0 {
            self.on_the_way
        } else {
            0.0
        }
    }
}

impl Goings {
    /// What rested with a city that wakes: whatever else is at home at the next look came home.
    pub fn woke(&mut self, city: &str, rest: &Resting) {
        self.woken.insert(city.to_string());
        let seen = || Seen {
            city: city.to_string(),
            home: true,
            inside: true,
            holds: Stock::new(),
            hunger: 0.0,
        };
        self.horses.extend(rest.horses.iter().map(|id| (id.clone(), seen())));
        self.carriages.extend(rest.carriages.iter().map(|id| (id.clone(), seen())));
    }

    /// The cities at rest that lost one of their people since the last look: they died out in the land,
    /// or belong to another city now.
    pub fn lost(&self, world: &WorldState) -> Vec<String> {
        let of_measured = self.people.iter().map(|(id, seen)| (id, &seen.city));
        let gone = |(id, city): &(&String, &String)| {
            awake::rests(world, city)
                && resident_by_id(world, id).is_none_or(|r| r.city_id.as_ref() != Some(*city))
        };
        self.away.iter().chain(of_measured).filter(gone).map(|(_, city)| city.clone()).collect()
    }

    /// Whether a horse or carriage of `city` was at home. None for one nobody knew of.
    fn was_home(&self, all: &IndexMap<String, Seen>, id: &str, city: &str) -> Option<bool> {
        match all.get(id).filter(|was| was.city == city) {
            Some(was) => Some(was.home),
            None => self.woken.contains(city).then_some(false),
        }
    }

    /// What ended the day of a city between the last look and `now`, if anything: its people changed
    /// other than by setting out or coming home, or its own took something from it or brought it
    /// something.
    pub fn ended(&self, world: &WorldState, now: &Goings) -> Vec<(String, &'static str)> {
        let mut out = Vec::new();
        // Each by city in one go: there may be thousands of them.
        let moved = self.moved(now);
        let joined = self.joined(now);
        let carried = self.carried(world, now);
        for (city, rest) in &world.city_rests {
            if !now.cities.contains(city) {
                continue;
            }
            let of = |id: &String| now.people.get(id).is_some_and(|p| p.city == *city);
            let traded =
                moved.get(city.as_str()).is_some_and(|m| m.as_ref().is_none_or(Moved::trades));
            if !routine(rest).all(of)
                || (self.cities.contains(city) && joined.contains(city.as_str()))
            {
                out.push((city.clone(), "somebody was born, died or joined within the day"));
            } else if traded || carried.contains(city.as_str()) {
                out.push((city.clone(), "one of its own took or brought goods within the day"));
            }
        }
        out
    }

    /// The cities somebody was not one of at the last look is one of now.
    fn joined<'a>(&self, now: &'a Goings) -> HashSet<&'a str> {
        let comes =
            |(id, p): &(&String, &Seen)| self.people.get(*id).is_none_or(|was| was.city != p.city);
        now.people.iter().filter(comes).map(|(_, p)| p.city.as_str()).collect()
    }

    /// What the people each city sent out and its carriages took in its reach since the last look. None
    /// when one of them died in it: what they had lies there now. A city none of them moved in is not
    /// listed.
    fn moved<'a>(&'a self, now: &Goings) -> HashMap<&'a str, Option<Moved>> {
        let mut all: HashMap<&str, Option<Moved>> = HashMap::new();
        let people = self.people.iter().map(|(id, was)| (was, now.people.get(id), true));
        let carriages = self.carriages.iter().map(|(id, was)| (was, now.carriages.get(id), false));
        for (was, is, person) in people.chain(carriages) {
            let Some(out) = all.entry(was.city.as_str()).or_insert_with(|| Some(Moved::default()))
            else {
                continue;
            };
            let Some(is) = is else {
                if was.inside && !was.home {
                    all.insert(was.city.as_str(), None);
                }
                continue;
            };
            if (was.home && is.home) || !(was.inside || is.inside) {
                continue;
            }
            for (holds, sign) in [(&is.holds, 1.0), (&was.holds, -1.0)] {
                for (good, n) in holds.iter().filter(|(g, _)| **g != Good::Food) {
                    *out.goods.entry(*good).or_default() += sign * n;
                }
            }
            let mut food = held(&is.holds, Good::Food) - held(&was.holds, Good::Food);
            if !person {
                out.loaded += food;
                continue;
            }
            if is.hunger > was.hunger {
                food += 1.0;
            }
            out.in_hands += food;
            if !was.home && !is.home {
                out.on_the_way += food;
            }
        }
        all
    }

    /// The cities one of whose own sets out with what they took while at home, or comes home with a
    /// load.
    fn carried<'a>(&self, world: &WorldState, now: &'a Goings) -> HashSet<&'a str> {
        let carried = |(id, is): &(&String, &Seen)| {
            let rest = world.city_rests.get(&is.city);
            rest.is_some_and(|rest| is.home != of_routine(rest, id)) && has_goods(&is.holds)
        };
        let driven = |(id, is): &(&String, &Seen)| {
            self.was_home(&self.carriages, id, &is.city).is_some_and(|was| was != is.home)
                && (has_goods(&is.holds) || held(&is.holds, Good::Food) > OWN_FOOD)
        };
        let people = now.people.iter().filter(carried);
        people.chain(now.carriages.iter().filter(driven)).map(|(_, is)| is.city.as_str()).collect()
    }

    /// Has the day of each city go on without whom it sent out and with whoever came home since the
    /// last look.
    pub fn step(&mut self, world: &mut WorldState, now: Goings) {
        let mut rests = std::mem::take(&mut world.city_rests);
        let moved = self.moved(&now);
        for (city, rest) in &mut rests {
            let CityRest::Measuring(m) = rest else { continue };
            let moved = moved.get(city.as_str()).and_then(Option::as_ref);
            let took = moved.map_or(0.0, Moved::for_the_way);
            if took != 0.0 {
                more(m, Good::Food, -took);
            }
        }
        for (id, is) in &now.people {
            let Some(rest) = rests.get_mut(&is.city) else { continue };
            if of_routine(rest, id) == is.home {
                continue;
            }
            let Some(r) = resident_by_id(world, id) else { continue };
            match (rest, is.home) {
                (CityRest::Measuring(m), true) => comes(world, m, r),
                (CityRest::Measuring(m), false) => leaves(world, m, r),
                (CityRest::Measured(day), home) => day_with(world, day, r, home),
                (CityRest::Resting(_), _) => (),
            }
        }
        for (id, is) in &now.horses {
            let Some(rest) = rests.get_mut(&is.city) else { continue };
            // One nobody knew of is a foal or was bought: the city's horses changed (`otherwise`).
            let was = self.was_home(&self.horses, id, &is.city);
            match rest {
                CityRest::Measuring(m) => horse_of(world, m, id, is, was.is_some()),
                CityRest::Measured(day) if was.is_some_and(|was| was != is.home) => {
                    eats_less(day, if is.home { -HORSE_FOOD_PER_DAY } else { HORSE_FOOD_PER_DAY });
                    if !is.home {
                        day.adds.horses.shift_remove(id);
                    }
                }
                CityRest::Measured(_) | CityRest::Resting(_) => (),
            }
        }
        for (id, is) in &now.carriages {
            let Some(CityRest::Measuring(m)) = rests.get_mut(&is.city) else { continue };
            let known = self.was_home(&self.carriages, id, &is.city).is_some();
            if !is.home {
                m.start.carriages.shift_remove(id);
                m.start.wear.shift_remove(id);
            } else if known && !m.start.carriages.contains_key(id) {
                m.start.carriages.insert(id.clone(), is.holds.clone());
                m.start.wear.extend(wear_of(world, id));
            }
        }
        world.city_rests = rests;
        *self = now;
    }
}

/// The ids of the home routine a city is measured by.
fn routine(rest: &CityRest) -> impl Iterator<Item = &String> {
    let (measuring, measured) = match rest {
        CityRest::Measuring(m) => (Some(m.start.residents.keys()), None),
        CityRest::Measured(day) => (None, Some(day.stood.keys())),
        CityRest::Resting(_) => (None, None),
    };
    measuring.into_iter().flatten().chain(measured.into_iter().flatten())
}

/// What a hunger meter runs down by in a game day.
const HUNGER_A_DAY: f64 = MAX_HUNGER / HUNGER_DAYS;

/// What the hunger meter of `r` runs down by in a game day at home.
fn runs_down(world: &WorldState, r: &Resident) -> f64 {
    HUNGER_A_DAY * hunger_factor(r, world.tick as f64)
}

/// The share of the day being measured that is over.
fn gone_by(world: &WorldState, since: u64) -> f64 {
    (world.tick - since) as f64 / TICKS_PER_GAME_DAY
}

/// A horse at home or ridden away while the day is measured, as `comes` and `leaves` have a resident.
fn horse_of(world: &WorldState, m: &mut Measuring, id: &str, is: &Seen, known: bool) {
    let ran_down = gone_by(world, m.since) * HUNGER_A_DAY;
    if !is.home {
        if let Some(was) = m.start.horses.shift_remove(id) {
            let ate = (is.hunger - was.hunger + ran_down).max(0.0) / HORSE_FILL_PER_FOOD;
            more(m, Good::Food, -ate);
        }
    } else if known && !m.start.horses.contains_key(id) {
        let Some(h) = horse_by_id(world, id) else { return };
        let count = HorseCount { hunger: h.hunger + ran_down, health: h.health };
        m.start.horses.insert(id.to_string(), count);
    }
}

/// `r` came home: the day goes on as if they had been there since it began, so it has them eat for
/// all of it.
fn comes(world: &WorldState, m: &mut Measuring, r: &Resident) {
    let mut count = count_resident(world, r);
    count.hunger += gone_by(world, m.since) * runs_down(world, r);
    m.start.residents.insert(r.id.clone(), count);
    m.start.wear.extend(wear_of(world, &r.id));
}

/// `r` was sent out: the day goes on as if they had been gone since it began. What they had in their
/// hands then was the city's, and what they ate since and take along for their way stays in it.
fn leaves(world: &WorldState, m: &mut Measuring, r: &Resident) {
    m.start.wear.shift_remove(&r.id);
    let Some(was) = m.start.residents.shift_remove(&r.id) else { return };
    let ran_down = gone_by(world, m.since) * runs_down(world, r);
    let ate = (r.hunger - was.hunger + ran_down).max(0.0) / FILL_PER_FOOD;
    let takes = held(&r.carried, Good::Food);
    more(m, Good::Food, -ate - takes);
    let hands = was.carried.iter().chain(&was.half_made);
    for (good, n) in hands.filter(|(g, _)| lasts(**g).is_none()) {
        more(m, *good, *n);
    }
}

/// Has the city have held `n` more of a good as the day began, where it held most of it.
fn more(m: &mut Measuring, good: Good, n: f64) {
    let most = m.start.buildings.iter_mut().filter(|(_, b)| held(&b.stock, good) > 0.0);
    let most = most.max_by(|(_, a), (_, b)| held(&a.stock, good).total_cmp(&held(&b.stock, good)));
    let Some((id, b)) = most else { return };
    *b.stock.entry(good).or_default() += n;
    if let Some(low) = m.least.get_mut(id).and_then(|l| l.get_mut(&good)) {
        *low += n;
    }
}

/// A day measured already, with or without `r`: they eat from the storage only with them, and only
/// then does it add to what they know and wear. Until when it holds is worked out anew.
fn day_with(world: &WorldState, day: &mut MeasuredDay, r: &Resident, home: bool) {
    if home {
        day.stood.insert(r.id.clone(), Tile { x: r.x, y: r.y });
    } else {
        day.stood.shift_remove(&r.id);
        day.adds.residents.shift_remove(&r.id);
        day.adds.wear.shift_remove(&r.id);
    }
    let eats = runs_down(world, r) / FILL_PER_FOOD;
    eats_less(day, if home { -eats } else { eats });
}

/// Each further day leaves so much more Food in the storage whose Food it changed most.
fn eats_less(day: &mut MeasuredDay, n: f64) {
    day.until = 0;
    let food = |b: &BuildingCount| held(&b.stock, Good::Food).abs();
    let most = day.adds.buildings.values_mut().filter(|b| food(b) > 0.0);
    if let Some(b) = most.max_by(|a, b| food(a).total_cmp(&food(b))) {
        *b.stock.entry(Good::Food).or_default() += n;
    }
}
