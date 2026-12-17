//! How long a measured day holds (`CONTEXT.md`: Waking): worked out once, as a city goes to rest,
//! so nobody has to look at it until then.
//!
//! What comes at its own tick (a birth, a birthday that matters, a death of age or of a horse Down)
//! ends the rest just before it. What the days add up to (a stock run out, a site finished, a building fallen to
//! ruin, a vein dry, the NPC city's plan picking something new, `asks`) ends it at the last day
//! that can still go like the measured one.

use csp_shared::balance::{
    ticks_for_age, ADULT_AGE, CARRYING_TICKS, FOOD_SPOIL_PER_DAY, PAIRING_WAIT_TICKS, PATCH_SIZE,
    REST_DAYS_MAX, RUIN_COLLAPSE_DAYS,
};
use csp_shared::terrain::TerrainMap;
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{Good, Resting, WorldState};

use super::asks::{asks, asks_at_peak, needs_of};
use super::days::in_days;
use super::measure::pair_of;
use super::DAY;
use crate::breeding::STABLE_BREED_TICKS;
use crate::gathering::patch_left;
use crate::queries::building::work_of;
use crate::queries::names::held;
use crate::repair::{decay_days, decays, repair_work_of};
use crate::world_index::{
    building_by_id, city_by_id, horse_by_id, node_by_id, pile_by_id, resident_by_id,
};

/// How long before what comes at its own tick a city wakes, so it is played as it comes.
const AHEAD: f64 = 2.0;

/// The tick the city's day holds until if it goes to rest now: no later than `REST_DAYS_MAX` days
/// after it was measured, however often the city woke for a visit since, and what ends it. Now, or
/// less than a day away, it is not worth resting.
pub fn holds_until(
    world: &mut WorldState,
    terrain: &TerrainMap,
    city: &str,
    rest: &Resting,
) -> (u64, &'static str) {
    let now = world.tick;
    let after = |days: u64| now + days * DAY;
    // Whole days from now on; the part of a day it was to hold for beyond them before a visit holds
    // after it.
    let plan = plan_days(world, terrain, city, rest)
        .map_or(now, |days| after(days).max(rest.day.until.min(after(days + 1))));
    let most = (rest.day.to + REST_DAYS_MAX as u64 * DAY, "it rested the most it may");
    let ends = [
        (after(days_ahead(world, rest)), "a stock, node or site ends"),
        (plan, "it plans otherwise"),
        (next_event(world, rest).max(now), "somebody is born, grows up or dies"),
    ];
    ends.into_iter().fold(most, |first, end| if end.0 < first.0 { end } else { first })
}

/// The tick just before the next thing that comes at a tick of its own.
fn next_event(world: &WorldState, rest: &Resting) -> u64 {
    let now = world.tick as f64;
    let mut next = f64::INFINITY;
    let mut at = |tick: f64| {
        // What is due now comes in the next tick.
        if tick >= now {
            next = next.min(tick);
        }
    };
    for r in rest.day.stood.keys().filter_map(|id| resident_by_id(world, id)) {
        at(r.born_at + ticks_for_age(ADULT_AGE));
        at(r.born_at + ticks_for_age(r.lifespan));
        if let Some(c) = &r.carrying {
            at(c.since + CARRYING_TICKS);
        }
        if let Some(p) = &r.pair {
            at(p.since + PAIRING_WAIT_TICKS);
        }
    }
    // A horse Down dies at its tick, played awake (#1884: one lay past it in a resting village).
    for h in rest.horses.iter().filter_map(|id| horse_by_id(world, id)) {
        if let Some(until) = h.down_until {
            at(until);
        }
    }
    for b in rest.buildings.iter().filter_map(|id| building_by_id(world, id)) {
        if let Some(ruined) = b.ruined_at {
            at(ruined + RUIN_COLLAPSE_DAYS * TICKS_PER_GAME_DAY);
        }
        for k in b.breedings.iter().flatten() {
            // The foal comes when the days brought the pair that far.
            let bred = rest.day.adds.buildings.get(&b.id).and_then(|a| a.bred.get(&pair_of(k)));
            if let Some(a_day) = bred.filter(|n| **n > 0.0) {
                at(now + (STABLE_BREED_TICKS - k.progress) / a_day * TICKS_PER_GAME_DAY);
            }
        }
    }
    if next.is_infinite() {
        return u64::MAX;
    }
    (next - AHEAD).floor().max(0.0) as u64
}

/// How many days can go like the measured one before a stock or a vein runs out, a building is
/// finished or falls to ruin.
fn days_ahead(world: &WorldState, rest: &Resting) -> u64 {
    let day = &rest.day;
    let most = REST_DAYS_MAX;
    // The days until something at `has` that changes by `a_day` is at `end`.
    let until = |has: f64, a_day: f64, end: f64| -> f64 {
        if a_day == 0.0 || (end - has) * a_day < 0.0 {
            return most;
        }
        ((end - has) / a_day - 1e-9).ceil() - 1.0
    };
    let mut days = most;
    for id in &rest.buildings {
        let Some(b) = building_by_id(world, id) else { continue };
        let adds = day.adds.buildings.get(id);
        for (good, a_day) in adds.iter().flat_map(|a| &a.stock) {
            let has = b.stock.as_ref().map_or(0.0, |s| held(s, *good));
            let low = day.least.get(id).and_then(|l| l.get(good)).copied().unwrap_or(0.0);
            let spoils = if *good == Good::Food { has * FOOD_SPOIL_PER_DAY } else { 0.0 };
            let a_day = a_day - spoils;
            if a_day < 0.0 {
                // The last day begins with no less than it sinks by.
                days = days.min(((has + low.min(a_day)) / -a_day).floor() + 1.0);
            }
        }
        if let (Some(site), Some(a)) = (b.site.as_ref().or(b.repair.as_ref()), adds) {
            let work = if b.site.is_some() { work_of(b) } else { repair_work_of(b) };
            let needs = needs_of(b);
            let brought =
                a.delivered.iter().map(|(good, a_day)| (0.0, *a_day, held(&needs, *good)));
            for (has, a_day, all) in brought.chain([(site.work, a.work, work)]) {
                if a_day > 0.0 {
                    // With all of it there, the next day brings no more.
                    days = days.min(until(has, a_day, all.max(has)));
                }
            }
        }
        if let Some(lasts) = decay_days(b.kind).filter(|_| decays(b) && b.ruined_at.is_none()) {
            days = days.min(until(b.decay.unwrap_or(0.0), 1.0 / lasts, 1.0));
        }
    }
    for (id, goods) in &day.adds.piles {
        let Some(p) = pile_by_id(world, id) else {
            continue;
        };
        for (good, a_day) in goods.iter().filter(|(_, n)| **n < 0.0) {
            days = days.min((held(&p.goods, *good) / -a_day).floor());
        }
    }
    for (id, a_day) in &day.adds.nodes {
        let stock = node_by_id(world, id).and_then(|n| n.stock.as_ref());
        days = days.min(stock.map_or(0.0, |s| until(s.left, *a_day, 0.0)));
    }
    days = days.min(super::research::days_left(world, &day.adds.research, most));
    for (at, a_day) in &day.adds.patches {
        if let Some((Ok(x), Ok(y))) = at.split_once(',').map(|(x, y)| (x.parse(), y.parse())) {
            let taken = PATCH_SIZE - patch_left(world, x, y);
            // One gathered bare gives no more.
            days = days.min(until(taken, *a_day, taken.max(PATCH_SIZE - 1.0)));
        }
    }
    days.max(0.0) as u64
}

/// How many days go by before the city would decide otherwise than now (`asks`): looked for further
/// and further ahead, then between the last day it would not and the first it would. None when the
/// next load of Food changes its mind already.
fn plan_days(
    world: &mut WorldState,
    terrain: &TerrainMap,
    city: &str,
    rest: &Resting,
) -> Option<u64> {
    let most = REST_DAYS_MAX as u64;
    let now = asks(world, terrain, city, rest);
    if city_by_id(world, city).is_some_and(|c| now.picks_another_stance(c)) {
        return None;
    }
    let at_peak = asks_at_peak(world, city, rest, false);
    let mut same = |days: u64| {
        in_days(world, rest, days, |w| {
            asks(w, terrain, city, rest) == now && asks_at_peak(w, city, rest, true) == at_peak
        })
    };
    let (mut still, mut otherwise) = (0, 1);
    if !same(0) {
        return None;
    }
    while same(otherwise) {
        still = otherwise;
        if still == most {
            return Some(most);
        }
        otherwise = (2 * otherwise).min(most);
    }
    while otherwise - still > 1 {
        let between = (still + otherwise) / 2;
        if same(between) {
            still = between;
        } else {
            otherwise = between;
        }
    }
    Some(still)
}
