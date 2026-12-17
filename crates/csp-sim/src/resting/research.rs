//! Research in a resting city (`docs/context/research.md`: Progress; `docs/context/resting-cities.md`:
//! Home routine, Measured day; T135.4): the work its Academies' scholars put into their topics is
//! part of its measured day, and each day at rest adds it to the realm's progress. The goods it
//! uses, the Food the scholars eat and the Scholarship they learn are counted with the rest of the
//! city; the goods a level has used follow from its work, as in full play. The rest ends the day
//! before a level would be finished, so it is finished in full play, about when it would have been.
//!
//! What a city counts is what each of its Academies put in itself (`Research::researched`), never
//! the realm's progress, which its other cities' Academies add to as well; and a topic a resting
//! city works on is worked on for its realm, so no awake Academy works on it too
//! ([`worked_at_rest`]).

use csp_shared::world::{Building, CityCount, CityRest, Stock, Topic, WorldState};
use indexmap::IndexMap;

use crate::research::books::cost_at;
use crate::research::{academy_holder, goods_due, is_academy, next_level, topic_of};
use crate::world_index::building_by_id;

/// What the city's count keeps of an Academy in its reach: the work it has put in for the realm
/// its scholars hold it for, by `academy/topic/level`, the level the realm researches next. None
/// while it has no topic or nobody holds it.
pub fn count(world: &WorldState, b: &Building) -> Option<(String, f64)> {
    let topic = b.topic.filter(|_| is_academy(b))?;
    let knower = academy_holder(world, b)?;
    let level = next_level(world, &knower, topic);
    let work = world.research.get(&knower).and_then(|r| r.researched.get(&b.id)).copied();
    Some((format!("{}/{}/{level}", b.id, topic.name()), work.unwrap_or(0.0)))
}

/// Whether a level was finished, or an Academy's topic switched, during the day from `start` to
/// `now`: a day like it won't come again.
pub fn changed(start: &CityCount, now: &CityCount) -> bool {
    start.research.iter().any(|(key, work)| now.research.get(key).is_none_or(|n| n < work))
}

/// An Academy, its topic and the level, and the realm it researches for now, from a count's key.
fn of_key(world: &WorldState, key: &str) -> Option<(String, Topic, String)> {
    let mut parts = key.rsplitn(3, '/');
    let level: u32 = parts.next()?.parse().ok()?;
    let topic = topic_of(parts.next()?)?;
    let academy = building_by_id(world, parts.next()?)?;
    let knower = academy_holder(world, academy)?;
    (academy.topic == Some(topic) && next_level(world, &knower, topic) == level)
        .then(|| (academy.id.clone(), topic, knower))
}

/// What the next level of `topic` costs `knower` at the Academy `academy` (`books::cost_at`): less
/// with a Book of it there.
fn cost(world: &WorldState, academy: &str, topic: Topic, knower: &str) -> (f64, Stock) {
    let level = next_level(world, knower, topic);
    match building_by_id(world, academy) {
        Some(b) => cost_at(world, b, topic, level),
        None => crate::research::level_cost(topic, level),
    }
}

/// Adds `share` of a day's research (`adds`) to the realms' progress and to what each Academy put
/// in, the goods used in step with the work, never as far as finishing the level: that is played.
pub fn add(world: &mut WorldState, adds: &IndexMap<String, f64>, share: f64) {
    for (key, a_day) in adds {
        let Some((academy, topic, knower)) = of_key(world, key) else { continue };
        let (total, goods) = cost(world, &academy, topic, &knower);
        let research = world.research.entry(knower).or_default();
        let p = research.progress.entry(topic).or_default();
        let was = p.work;
        p.work = (p.work + a_day * share).clamp(0.0, (total - 1.0).max(p.work));
        // What a Book that was there before used up stays used up.
        p.used = goods
            .iter()
            .map(|(&g, &n)| {
                (g, goods_due(n, p.work, total).max(p.used.get(&g).copied().unwrap_or(0.0)))
            })
            .collect();
        p.used.retain(|_, n| *n > 0.0);
        let put_in = p.work - was;
        *research.researched.entry(academy).or_default() += put_in;
    }
}

/// How many whole days of research `adds` can go by before a level would be finished, at most
/// `most`.
pub fn days_left(world: &WorldState, adds: &IndexMap<String, f64>, most: f64) -> f64 {
    let mut days = most;
    for (key, a_day) in adds.iter().filter(|(_, n)| **n > 0.0) {
        let Some((academy, topic, knower)) = of_key(world, key) else { continue };
        let (total, _) = cost(world, &academy, topic, &knower);
        let research = world.research.get(&knower);
        let has = research.and_then(|r| r.progress.get(&topic)).map_or(0.0, |p| p.work);
        days = days.min(((total - has) / a_day - 1e-9).ceil() - 1.0);
    }
    days.max(0.0)
}

/// The topics resting cities work on, each with the realm it is worked on for: no awake Academy of
/// that realm works on them meanwhile (`docs/context/research.md`: One topic per Academy).
pub fn worked_at_rest(world: &WorldState) -> Vec<(String, Topic)> {
    let mut worked = Vec::new();
    for rest in world.city_rests.values() {
        let CityRest::Resting(rest) = rest else { continue };
        for (key, a_day) in &rest.day.adds.research {
            if *a_day > 0.0 {
                worked.extend(of_key(world, key).map(|(_, topic, knower)| (knower, topic)));
            }
        }
    }
    worked
}

/// The research work all realms have put in: their progress, and every level they know counted
/// whole. Test-only, to compare a rested city with one played in full.
#[cfg(test)]
pub fn done(world: &WorldState) -> f64 {
    let mut done = 0.0;
    for r in world.research.values() {
        done += r.progress.values().map(|p| p.work).sum::<f64>();
        for (&topic, &level) in &r.known {
            done += (1..=level).map(|l| crate::research::level_cost(topic, l).0).sum::<f64>();
        }
    }
    done
}
