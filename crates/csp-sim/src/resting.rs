//! Resting cities (`docs/context/resting-cities.md`, ADR 0049): which cities are left alone, the
//! game day they are measured over, the days they rest and what wakes them. Runs last in a tick
//! ([`step_resting`]), so a day runs from the world as one turn of the day left it to the world as
//! the next one leaves it.
//!
//! A city nobody watches or attacks, with no alarm running and no traveller in its reach
//! ([`home`]), begins its measured day at the turn of a day. It is played in full meanwhile;
//! [`measure`] counts what it holds at the start and at the end and works out what each further
//! day like it adds. Then the city rests ([`rest`]): its home routine leaves the index of what is
//! awake (`crate::awake`), and each game day adds the measured one ([`days`]), until the tick that
//! day holds until ([`until`]), worked out as it went to rest.
//!
//! **Waking is one function, [`wake`], with why ([`Why`]); going back to rest is one, [`rest`].**
//! Whatever else should wake a city calls the first; what a Player or an admin changes goes through
//! [`changes`], which says for every order kind what it changes. A city that woke with its day still true goes
//! back to rest by itself as soon as it is left alone.

mod asks;
#[cfg(test)]
pub mod census;
pub mod changes;
pub mod days;
pub mod goings;
pub mod home;
pub mod loads;
pub mod measure;
pub mod reaches;
mod sells;
#[cfg(test)]
pub mod shortcut;
mod until;
pub mod visits;

use std::collections::{BTreeSet, HashMap, HashSet};

use csp_shared::balance::{NPC_PLAN_TICKS, REST_DAYS_MAX};
use csp_shared::terrain::TerrainMap;
use csp_shared::time::{TICKS_PER_GAME_DAY, TICKS_PER_GAME_HOUR};
use csp_shared::world::{CityCount, CityRest, MeasuredDay, Measuring, Resting, WorldState};
use serde::Serialize;

use crate::queries::reach::Reaches;
use crate::tick::Scratch;

/// The ticks of a measured day.
pub(crate) const DAY: u64 = TICKS_PER_GAME_DAY as u64;

/// Why a city wakes (`CONTEXT.md`: Waking).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Its measured day stops being true: the tick it holds until came, or a day ended otherwise.
    DayOver,
    /// A Player watches it.
    Watched,
    /// Somebody who is not of its home routine is in its reach or near it.
    Traveller,
    /// Something of it was changed: an order, a script, a setting, a trade, its people, a blow
    /// ([`changes`]).
    Changed,
    /// Its NPC plan's first planning pass since it went to rest is due, and the plan had not passed
    /// on its day when it went to rest (a rest begun before #1899, or by `rest_left_alone`): what
    /// the plan goes by may have changed since its last pass, so the pass is played awake and may
    /// pick something new. Like a visit, it goes back to rest on the same day if its hands are
    /// still shared out as on it.
    Plans,
}

impl Why {
    /// Whether the measured day still holds after it, so the city can rest on it again without
    /// being measured anew (`CONTEXT.md`: Back to rest).
    fn keeps_the_day(self) -> bool {
        match self {
            Why::Watched | Why::Traveller | Why::Plans => true,
            Why::DayOver | Why::Changed => false,
        }
    }
}

/// How often cities woke since the world was loaded, by why. Scratch: never saved.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Wakes {
    pub day_over: u64,
    pub watched: u64,
    pub traveller: u64,
    pub changed: u64,
    pub plans: u64,
}

impl Wakes {
    fn count(&mut self, why: Why) {
        *match why {
            Why::DayOver => &mut self.day_over,
            Why::Watched => &mut self.watched,
            Why::Traveller => &mut self.traveller,
            Why::Changed => &mut self.changed,
            Why::Plans => &mut self.plans,
        } += 1;
    }
}

/// What step_resting keeps beside the world between ticks. Never saved.
#[derive(Debug, Default)]
pub struct RestScratch {
    /// No city rests, nor is measured: every one is played in full. A switch for the tests that
    /// compare with a run played in full.
    pub all_awake: bool,
    /// Only this city rests, or is measured: every other one is played in full. A switch for the
    /// tests that compare one city's rest with it played in full: what other cities do, the
    /// traders they send above all, is then the same in both plays (#1900).
    pub only: Option<String>,
    /// The cities whose measured day ended with this tick, for `measured-days-true`.
    pub measured: Vec<MeasuredNow>,
    pub wakes: Wakes,
    /// What the cities were kept up, woken and sent to rest by, for a run that reports it. Nobody
    /// empties it otherwise, so the game keeps none.
    pub log: Option<Vec<Noted>>,
    /// Who moves, and who visits the cities kept awake by it.
    pub visits: visits::Visits,
}

/// What came of a city: it was `Kept` from resting or measuring a day, `Woke`, or went to rest until
/// its day `Ends`.
#[derive(Debug, Clone, PartialEq)]
pub enum Noted {
    Kept(String, &'static str),
    Woke(String, Why),
    Ends(String, &'static str),
}

impl RestScratch {
    fn note(&mut self, what: impl FnOnce() -> Noted) {
        if let Some(log) = &mut self.log {
            log.push(what());
        }
    }
}

/// A city whose measured day just ended: what it held when it began and what that day changed.
#[derive(Debug, Clone, PartialEq)]
pub struct MeasuredNow {
    pub city: String,
    pub start: CityCount,
    pub change: CityCount,
}

/// How many cities are awake, measuring and resting, for tick health. Each city is in one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CityRestCounts {
    pub awake: usize,
    pub measuring: usize,
    pub resting: usize,
}

impl CityRestCounts {
    pub fn of(world: &WorldState) -> Self {
        let mut out = CityRestCounts::default();
        for rest in world.city_rests.values() {
            match rest {
                CityRest::Measuring(_) => out.measuring += 1,
                CityRest::Resting(_) => out.resting += 1,
                CityRest::Measured(_) => (),
            }
        }
        out.awake = world.cities.len().saturating_sub(out.measuring + out.resting);
        out
    }
}

/// Wakes a city (`CONTEXT.md`: Waking): the one way out of rest, whatever the cause. Everyone
/// stands where they stood when it went to rest, its goods are as the days since left them, the
/// day under way counted for the part of it gone by, and from the next step on it is played in
/// full. It is measured again before it rests again, unless `why` left its day true. For a city
/// that is not resting, a day being measured or kept ends the same way. Nothing for one awake.
pub fn wake(world: &mut WorldState, scratch: &mut Scratch, city_id: &str, why: Why) {
    let day = match world.city_rests.shift_remove(city_id) {
        None => return,
        // Watched, it is played in full as before.
        Some(m @ CityRest::Measuring(_)) if why == Why::Watched => {
            world.city_rests.insert(city_id.to_string(), m);
            return;
        }
        Some(CityRest::Measuring(_)) => return,
        Some(CityRest::Measured(day)) => day,
        Some(CityRest::Resting(r)) => {
            world.rest_changes += 1;
            scratch.rest.wakes.count(why);
            scratch.rest.note(|| Noted::Woke(city_id.to_string(), why));
            scratch.rest.visits.goings.woke(city_id, &r);
            let gone = (world.tick - r.since) as f64 / TICKS_PER_GAME_DAY;
            if gone > r.days as f64 {
                days::add(world, &r, (r.days as f64, gone), &mut scratch.made);
            }
            asks::fade_while_resting(world, city_id, r.since);
            scratch.waiting.resume(world, r.day.stood.keys());
            r.day
        }
    };
    if why.keeps_the_day() {
        world.city_rests.insert(city_id.to_string(), CityRest::Measured(day));
    }
}

/// Sends a city to rest on `day` (`CONTEXT.md`: Back to rest): the one way into it, after its
/// measured day as after a visit that changed nothing. `parts` is what of it rests. False, and the
/// city stays awake, when the day does not hold for `least` ticks more.
fn rest(
    world: &mut WorldState,
    terrain: &TerrainMap,
    city_id: &str,
    day: MeasuredDay,
    parts: Parts,
    (least, scratch): (u64, &mut RestScratch),
) -> bool {
    let mut rest = Resting {
        since: world.tick,
        days: 0,
        until: 0,
        day: MeasuredDay { stood: parts.stood, ..day },
        buildings: parts.buildings,
        piles: parts.piles,
        horses: parts.horses,
        carriages: parts.carriages,
    };
    let ends;
    (rest.until, ends) = until::holds_until(world, terrain, city_id, &rest);
    if rest.until < world.tick + least {
        scratch.note(|| Noted::Kept(city_id.to_string(), ends));
        return false;
    }
    scratch.note(|| Noted::Ends(city_id.to_string(), ends));
    rest.day.until = rest.until;
    world.city_rests.insert(city_id.to_string(), CityRest::Resting(rest));
    world.rest_changes += 1;
    true
}

pub use measure::Parts;

/// Sends every city left alone to rest at once, on a day in which nothing changed but what
/// everyone ate and what spoils: what a benchmark of a resting world starts from (T134.8), as
/// playing the measured day of a large world takes far longer than the ticks it measures. How long
/// such a day would hold is not asked. Returns how many cities rest.
pub fn rest_left_alone(
    world: &mut WorldState,
    terrain: &TerrainMap,
    scratch: &mut Scratch,
) -> usize {
    let reaches = reaches::kept(world, terrain.size);
    let kept = home::kept_up(world, &reaches, &scratch.watched).into_iter();
    let calm: BTreeSet<String> = kept.filter(|(_, by)| by.is_none()).map(|(id, _)| id).collect();
    let mut parts = measure::parts_of(world, &reaches, &calm);
    for (id, now) in measure::count_cities(world, &reaches, &calm) {
        let Some(parts) = parts.remove(&id) else { continue };
        let mut day = measure::day_of(world, &begin(world.tick, now.clone()), &now);
        day.stood = parts.stood;
        let rest = Resting {
            since: world.tick,
            days: 0,
            until: world.tick + REST_DAYS_MAX as u64 * DAY,
            day,
            buildings: parts.buildings,
            piles: parts.piles,
            horses: parts.horses,
            carriages: parts.carriages,
        };
        world.city_rests.insert(id, CityRest::Resting(rest));
    }
    world.rest_changes += 1;
    CityRestCounts::of(world).resting
}

/// One tick of the resting cities and those on their way there, after everything else it did:
/// adds the days that are over, wakes those whose day holds no longer or something came up in,
/// and, at the turn of a day, ends the measured days and begins new ones.
pub fn step_resting(world: &mut WorldState, terrain: &TerrainMap, scratch: &mut Scratch) {
    let size = terrain.size;
    scratch.rest.measured.clear();
    let turn = world.tick > 0 && world.tick.is_multiple_of(DAY);
    if scratch.rest.all_awake || (world.city_rests.is_empty() && !turn) {
        return;
    }
    let reaches = reaches::kept(world, size);
    add_days(world, scratch);
    // Whoever was picked is played from here on; the day goes on without them (`goings`).
    for id in home::sent_away(world, &reaches) {
        wake(world, scratch, &id, Why::Traveller);
    }
    for (id, why) in home::stirred(world, &reaches) {
        day_ends(world, scratch, (&id, why), "a visitor, a fight or somebody Down within the day");
    }
    for id in scratch.rest.visits.touched(world, &reaches) {
        day_ends(world, scratch, (&id, Why::Changed), "a visitor took or brought goods");
    }
    for id in scratch.rest.visits.goings.lost(world) {
        wake(world, scratch, &id, Why::Changed);
    }
    let now = goings::look(world, &reaches);
    for (id, by) in scratch.rest.visits.goings.ended(world, &now) {
        day_ends(world, scratch, (&id, Why::Changed), by);
    }
    scratch.rest.visits.goings.step(world, now);
    for id in scratch.watched.clone() {
        if days::rest_of(world, &id).is_some() {
            wake(world, scratch, &id, Why::Watched);
        }
    }
    measure::note_levels(world);
    let visited = |r: &CityRest| matches!(r, CityRest::Measured(_));
    if !turn && !world.city_rests.values().any(visited) {
        wake_for_passes(world, scratch);
        return;
    }
    let kept = home::kept_up(world, &reaches, &scratch.watched);
    let only = |id: &String| scratch.rest.only.as_ref().is_none_or(|only| only == id);
    let calm: HashSet<String> =
        kept.iter().filter(|(id, by)| by.is_none() && only(id)).map(|(id, _)| id.clone()).collect();
    let near = visits::visited(world, &reaches);
    back_to_rest(world, terrain, &mut scratch.rest, &reaches, |id| {
        calm.contains(id) && !near.contains_key(id)
    });
    if turn {
        for (id, by) in &kept {
            let waits = matches!(world.city_rests.get(id), Some(CityRest::Measured(_)));
            if let Some(by) = by.or_else(|| near.get(id).copied().filter(|_| waits)) {
                scratch.rest.note(|| Noted::Kept(id.clone(), by));
            }
        }
        turn_of_the_day(world, terrain, scratch, &reaches, (&calm, &near));
        // Those whose day begins now are followed from here on.
        scratch.rest.visits.goings = goings::look(world, &reaches);
    }
    wake_for_passes(world, scratch);
}

/// Whether the city's NPC plan last passed before the step that ended at `since` (the tick turns
/// at the end of a step), so it has not planned on what the city holds since (#1899), though it
/// runs: it passed in the hour before `now`. A plan nobody is left to run for passes no more.
fn plan_behind(world: &WorldState, city: &str, since: u64, now: u64) -> bool {
    std::env::var_os("NO_1899").is_none()
        && world.city_plans.get(city).is_some_and(|p| {
            let passed = p.planned_at + 1.0;
            passed < since as f64 && passed + NPC_PLAN_TICKS >= now as f64
        })
}

/// A city whose day holds, but whose NPC plan did not pass in this step, keeps its day awake until
/// the plan's next pass (`back_to_rest`), at most an hour: what the plan goes by can change between
/// a pass and the turn of the day, and the days a city rests can't show a pick made after it went
/// to rest (#1899: a town's Food sank below its reserve five ticks after the pass, and the next one
/// sent its woodcutters to the farms).
fn waits_for_its_plan(world: &mut WorldState, scratch: &mut RestScratch, city: &str) {
    if let Some(CityRest::Resting(r)) = world.city_rests.shift_remove(city) {
        world.rest_changes += 1;
        scratch.note(|| Noted::Kept(city.to_string(), "its plan did not pass on its day yet"));
        world.city_rests.insert(city.to_string(), CityRest::Measured(r.day));
    }
}

/// Wakes each resting city whose NPC plan has its first planning pass since the city went to rest
/// in the next step, if the plan had passed neither since the day it rests on ended nor since it
/// went to rest (`CONTEXT.md`: Waking, "its NPC plan picks something new"; #1899): a rest begun
/// otherwise than after a pass (`waits_for_its_plan`), as in a save from before or the bench's
/// `rest_left_alone`. That pass is played awake, and the city goes back to rest as after a visit
/// (`back_to_rest`), or is measured anew if its hands were shared out anew.
fn wake_for_passes(world: &mut WorldState, scratch: &mut Scratch) {
    // The tick has turned: the next step's planning passes are those due now. One that passed in
    // the step its city went to rest in did so at the tick before.
    let due: Vec<String> = world
        .city_rests
        .iter()
        .filter_map(|(id, rest)| match rest {
            CityRest::Resting(r) => Some((id, r.day.to, r.since)),
            CityRest::Measuring(_) | CityRest::Measured(_) => None,
        })
        .filter(|(id, to, since)| {
            plan_behind(world, id, (*to).min(*since), *since)
                && crate::npc_plan::plan_due(world, id)
        })
        .map(|(id, _, _)| id.clone())
        .collect();
    for id in due {
        wake(world, scratch, &id, Why::Plans);
    }
}

/// Wakes a city, noting `by` what if that ends a day being measured or kept.
fn day_ends(
    world: &mut WorldState,
    scratch: &mut Scratch,
    (id, why): (&str, Why),
    by: &'static str,
) {
    let kept =
        matches!(world.city_rests.get(id), Some(CityRest::Measuring(_) | CityRest::Measured(_)));
    if kept && !why.keeps_the_day() {
        scratch.rest.note(|| Noted::Kept(id.to_string(), by));
    }
    wake(world, scratch, id, why);
}

/// Adds the day just over to each resting city whose day ends now, and wakes those whose measured
/// day holds no longer. Of the others only these two ticks are looked at.
fn add_days(world: &mut WorldState, scratch: &mut Scratch) {
    let tick = world.tick;
    let due: Vec<String> = world
        .city_rests
        .iter()
        .filter(|(_, rest)| match rest {
            CityRest::Resting(r) => tick >= r.until || tick - r.since >= (r.days + 1) * DAY,
            CityRest::Measuring(_) | CityRest::Measured(_) => false,
        })
        .map(|(id, _)| id.clone())
        .collect();
    for id in due {
        let Some(CityRest::Resting(r)) = world.city_rests.get_mut(&id) else { continue };
        let mut holds = tick < r.until;
        if tick - r.since >= (r.days + 1) * DAY {
            r.days += 1;
            let r = r.clone();
            let days = (r.days as f64 - 1.0, r.days as f64);
            holds &= days::add(world, &r, days, &mut scratch.made);
        }
        if !holds {
            wake(world, scratch, &id, Why::DayOver);
        }
    }
}

/// The cities with a day still true that nobody is in, near or watches any more rest on it again. One
/// whose day holds no longer, or that is another city by now, is measured anew.
fn back_to_rest(
    world: &mut WorldState,
    terrain: &TerrainMap,
    scratch: &mut RestScratch,
    reaches: &Reaches,
    alone: impl Fn(&str) -> bool,
) {
    let back: BTreeSet<String> = world
        .city_rests
        .iter()
        .filter(|(id, r)| match r {
            // One whose day ended between two planning passes waits for the next
            // (`waits_for_its_plan`).
            CityRest::Measured(day) => alone(id) && !plan_behind(world, id, day.to, world.tick),
            CityRest::Measuring(_) | CityRest::Resting(_) => false,
        })
        .map(|(id, _)| id.clone())
        .collect();
    let mut parts = measure::parts_of(world, reaches, &back);
    for id in back {
        let Some(CityRest::Measured(day)) = world.city_rests.shift_remove(&id) else { continue };
        let Some(parts) = parts.remove(&id) else { continue };
        if measure::still_holds(world, &id, &day, &parts) {
            // Less than an hour is not worth it.
            rest(world, terrain, &id, day, parts, (TICKS_PER_GAME_HOUR as u64, scratch));
        }
    }
}

/// The turn of a day: the measured days end, and their cities go to rest; the cities left alone
/// that are awake, or whose day did not hold, begin one. Somebody passing near keeps no city from
/// either, only from resting until they are gone.
fn turn_of_the_day(
    world: &mut WorldState,
    terrain: &TerrainMap,
    scratch: &mut Scratch,
    reaches: &Reaches,
    (calm, near): (&HashSet<String>, &HashMap<String, &'static str>),
) {
    // Those counted now: whose day ends, and whose begins.
    let counted: BTreeSet<String> = crate::awake::cities(world)
        .filter(|c| match world.city_rests.get(&c.id) {
            Some(CityRest::Measuring(_)) => true,
            Some(CityRest::Measured(_) | CityRest::Resting(_)) => false,
            None => calm.contains(&c.id),
        })
        .map(|c| c.id.clone())
        .collect();
    let mut parts: HashMap<String, Parts> = measure::parts_of(world, reaches, &counted);
    for (id, now) in measure::count_cities(world, reaches, &counted) {
        let begun = match world.city_rests.shift_remove(&id) {
            Some(CityRest::Measuring(m)) => Some(m),
            Some(CityRest::Measured(_) | CityRest::Resting(_)) | None => None,
        };
        if !calm.contains(&id) {
            continue;
        }
        let otherwise =
            begun.as_ref().and_then(|m| measure::otherwise(world, &m.start, &now, m.since));
        if let Some(why) = otherwise {
            scratch.rest.note(|| Noted::Kept(id.clone(), why));
        }
        if let Some(m) = begun.filter(|_| otherwise.is_none()) {
            let day = measure::day_of(world, &m, &now);
            let change = measure::change(&m.start, &now);
            scratch.rest.measured.push(MeasuredNow { city: id.clone(), start: m.start, change });
            if let Some(by) = near.get(&id) {
                scratch.rest.note(|| Noted::Kept(id.clone(), by));
                world.city_rests.insert(id, CityRest::Measured(day));
                continue;
            }
            let with = (DAY, &mut scratch.rest);
            if parts.remove(&id).is_some_and(|parts| rest(world, terrain, &id, day, parts, with)) {
                if plan_behind(world, &id, world.tick, world.tick) {
                    waits_for_its_plan(world, &mut scratch.rest, &id);
                }
                continue;
            }
        }
        world.city_rests.insert(id, CityRest::Measuring(begin(world.tick, now)));
    }
}

/// A measured day beginning at `tick`, with what the city holds.
fn begin(tick: u64, start: CityCount) -> Measuring {
    let stocks = start.buildings.iter().filter(|(_, b)| !b.stock.is_empty());
    Measuring {
        since: tick,
        least: stocks.map(|(id, b)| (id.clone(), b.stock.clone())).collect(),
        most_food: 0.0,
        start,
    }
}

#[cfg(test)]
mod goings_tests;
#[cfg(test)]
mod rest_tests;
#[cfg(test)]
mod shortcut_tests;
#[cfg(test)]
mod tests;
