//! Research in a resting city (`docs/context/research.md`: Progress; `docs/context/resting-cities.md`:
//! Home routine, Measured day; T135.4): the work its Academies' scholars put into their topics is
//! part of its measured day, and each day at rest adds it to the realm's progress. The goods it
//! uses, the Food the scholars eat and the Scholarship they learn are counted with the rest of the
//! city; the goods a level has used follow from its work, as in full play. The rest ends the day
//! before a level would be finished, so it is finished in full play, about when it would have been.

use csp_shared::world::{Building, CityCount, WorldState};
use indexmap::IndexMap;

use crate::research::{academy_holder, goods_due, is_academy, level_cost, next_level, topic_of};

/// What the city's count keeps of an Academy in its reach: the work done on its topic by the realm
/// its scholars hold it for, by `knower/topic`. None while it has no topic or nobody holds it.
pub fn count(world: &WorldState, b: &Building) -> Option<(String, f64)> {
    let topic = b.topic.filter(|_| is_academy(b))?;
    let knower = academy_holder(world, b)?;
    let work =
        world.research.get(&knower).and_then(|r| r.progress.get(&topic)).map_or(0.0, |p| p.work);
    Some((format!("{knower}/{}", topic.name()), work))
}

/// Whether a topic's level was finished or its Academy's topic switched during the day from
/// `start` to `now`: a day like it won't come again.
pub fn changed(start: &CityCount, now: &CityCount) -> bool {
    start.research.iter().any(|(key, work)| now.research.get(key).is_none_or(|n| n < work))
}

/// Adds `share` of a day's research (`adds`) to the realms' progress, the goods used in step with
/// the work, never as far as finishing the level: that is played.
pub fn add(world: &mut WorldState, adds: &IndexMap<String, f64>, share: f64) {
    for (key, a_day) in adds {
        let Some((knower, topic)) = key.rsplit_once('/') else { continue };
        let Some(topic) = topic_of(topic) else { continue };
        let (total, goods) = level_cost(topic, next_level(world, knower, topic));
        let progress = world.research.entry(knower.to_string()).or_default();
        let p = progress.progress.entry(topic).or_default();
        p.work = (p.work + a_day * share).clamp(0.0, (total - 1.0).max(p.work));
        p.used = goods.iter().map(|(&g, &n)| (g, goods_due(n, p.work, total))).collect();
        p.used.retain(|_, n| *n > 0.0);
    }
}

/// How many whole days of research `adds` can go by before a level would be finished, at most
/// `most`.
pub fn days_left(world: &WorldState, adds: &IndexMap<String, f64>, most: f64) -> f64 {
    let mut days = most;
    for (key, a_day) in adds.iter().filter(|(_, n)| **n > 0.0) {
        let Some((knower, topic)) = key.rsplit_once('/') else { continue };
        let Some(topic) = topic_of(topic) else { continue };
        let (total, _) = level_cost(topic, next_level(world, knower, topic));
        let has =
            world.research.get(knower).and_then(|r| r.progress.get(&topic)).map_or(0.0, |p| p.work);
        days = days.min(((total - has) / a_day - 1e-9).ceil() - 1.0);
    }
    days.max(0.0)
}

/// The research work all realms have put in: their progress, and every level they know counted
/// whole. Test-only, to compare a rested city with one played in full.
#[cfg(test)]
pub fn done(world: &WorldState) -> f64 {
    let mut done = 0.0;
    for r in world.research.values() {
        done += r.progress.values().map(|p| p.work).sum::<f64>();
        for (&topic, &level) in &r.known {
            done += (1..=level).map(|l| level_cost(topic, l).0).sum::<f64>();
        }
    }
    done
}
