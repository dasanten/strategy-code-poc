//! A city on its way to rest (`docs/context/resting-cities.md`, ADR 0049): which cities are left
//! alone, the game day they are measured over, and what wakes them. Runs last in a tick
//! ([`step_resting`]), so a day runs from the world as one turn of the day left it to the world as
//! the next one leaves it.
//!
//! A city nobody watches or attacks, with no alarm running and no traveller in its reach
//! ([`home`]), begins its measured day at the turn of a day. It is played in full meanwhile;
//! [`measure`] counts what it holds at the start and at the end, and what lies between the two is
//! the day's result (`MeasuredDay`). Nothing rests yet: a measured city is able to rest and goes on
//! awake until something wakes it ([`wake`]).

pub mod home;
pub mod measure;
pub mod reaches;

use std::collections::BTreeSet;

use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{CityCount, CityRest, Measuring, WorldState};
use serde::Serialize;

use crate::tick::Scratch;

/// The ticks of a measured day.
const DAY: u64 = TICKS_PER_GAME_DAY as u64;

/// How many cities are awake, measuring and able to rest, for tick health. Each city is in one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CityRestCounts {
    pub awake: usize,
    pub measuring: usize,
    pub able_to_rest: usize,
}

impl CityRestCounts {
    pub fn of(world: &WorldState) -> Self {
        let mut out = CityRestCounts::default();
        for rest in world.city_rests.values() {
            match rest {
                CityRest::Measuring(_) => out.measuring += 1,
                CityRest::Measured(_) => out.able_to_rest += 1,
            }
        }
        out.awake = world.cities.len().saturating_sub(out.measuring + out.able_to_rest);
        out
    }
}

/// Wakes a city, whatever it was about: a day being measured or kept counts no more, and the city
/// is measured again from the next turn of a day it is left alone at (`CONTEXT.md`: Waking).
pub fn wake(world: &mut WorldState, city_id: &str) {
    world.city_rests.shift_remove(city_id);
}

/// One tick of the cities on their way to rest, after everything else it did: wakes those something
/// came up in, and at the turn of a day ends the measured days and begins new ones.
pub fn step_resting(world: &mut WorldState, size: i32, scratch: &mut Scratch) {
    scratch.measured.clear();
    let turn = world.tick > 0 && world.tick.is_multiple_of(DAY);
    if world.city_rests.is_empty() && !turn {
        return;
    }
    let reaches = scratch.reaches.get(world, size);
    for id in home::stirred(world, &reaches) {
        wake(world, &id);
    }
    measure::note_levels(world);
    if !turn {
        return;
    }
    let calm = home::left_alone(world, &reaches, &scratch.watched);
    // Those counted now: whose day ends, and whose begins.
    let counted: BTreeSet<String> = world
        .cities
        .iter()
        .filter(|c| match world.city_rests.get(&c.id) {
            Some(CityRest::Measuring(_)) => true,
            Some(CityRest::Measured(_)) => false,
            None => calm.contains(&c.id),
        })
        .map(|c| c.id.clone())
        .collect();
    for (id, now) in measure::count_cities(world, &reaches, &counted) {
        let begun = match world.city_rests.shift_remove(&id) {
            Some(CityRest::Measuring(m)) => Some(m),
            Some(CityRest::Measured(_)) | None => None,
        };
        if !calm.contains(&id) {
            continue;
        }
        let rest = match begun.filter(|m| measure::holds(world, &m.start, &now, m.since)) {
            Some(m) => {
                let day = measure::day_of(world, &m, &now);
                scratch.measured.push((id.clone(), m.start));
                CityRest::Measured(day)
            }
            None => CityRest::Measuring(begin(world.tick, now)),
        };
        world.city_rests.insert(id, rest);
    }
}

/// A measured day beginning at `tick`, with what the city holds.
fn begin(tick: u64, start: CityCount) -> Measuring {
    let stocks = || start.buildings.iter().filter(|(_, b)| !b.stock.is_empty());
    Measuring {
        since: tick,
        least: stocks().map(|(id, b)| (id.clone(), b.stock.clone())).collect(),
        most: start.buildings.iter().map(|(id, b)| (id.clone(), b.stock.values().sum())).collect(),
        start,
    }
}

#[cfg(test)]
mod tests;
