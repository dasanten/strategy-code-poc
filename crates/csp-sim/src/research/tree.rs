//! The topic tree and the levels (`docs/context/research.md`: Topic tree, Unlocking topic,
//! Improvement topic, One topic per Academy): what a level costs and gives, and why a realm can't
//! take up a topic.

use csp_shared::balance::{LEVEL_COST_GROWTH, LEVEL_GAIN_SHRINK};
use csp_shared::world::{Good, ResidentOrder, Stock, Topic, WorldState};

use super::{is_academy, knower_of_resident, knows};

/// The scholars' work one level of a topic takes, and the goods it uses up (`TopicSpec`): an
/// unlocking topic's one level as its block says; each level of an improvement topic
/// `LEVEL_COST_GROWTH` times the one before, goods in whole units.
pub fn level_cost(topic: Topic, level: u32) -> (f64, Stock) {
    let spec = topic.spec();
    let factor = level_factor(topic, level, LEVEL_COST_GROWTH);
    let goods = spec
        .goods
        .0
        .iter()
        .filter_map(|&(g, n)| Some((good_of_name(g)?, (n * factor - 1e-9).ceil())))
        .collect();
    (spec.work * factor, goods)
}

/// What a level of an improvement topic gives, as a share more (`TopicSpec::gain`): the first
/// level's gain, then `LEVEL_GAIN_SHRINK` of the one before each level. 0 for an unlocking topic.
pub fn level_gain(topic: Topic, level: u32) -> f64 {
    topic.spec().gain * level_factor(topic, level, LEVEL_GAIN_SHRINK)
}

/// What all levels up to `level` of an improvement topic give together, as a share more: what a
/// realm knowing it at `level` has of it (`level_of`). The rules that use it read this.
pub fn gain_up_to(topic: Topic, level: u32) -> f64 {
    (1..=level).map(|l| level_gain(topic, l)).sum()
}

fn level_factor(topic: Topic, level: u32, per_level: f64) -> f64 {
    if topic.spec().improvement() {
        per_level.powi(level.max(1) as i32 - 1)
    } else {
        1.0
    }
}

fn good_of_name(name: &str) -> Option<Good> {
    crate::queries::names::good_of(name)
}

/// Why `knower` can't take up `topic` (`docs/context/research.md`: Unlocking topic, Topic tree):
/// an unlocking topic it knows already, or a topic it needs first that it doesn't know.
pub fn topic_problem(world: &WorldState, knower: &str, topic: Topic) -> Option<String> {
    let spec = topic.spec();
    if !spec.improvement() && knows(world, knower, topic) {
        return Some(format!("the realm knows {} already", spec.label));
    }
    let missing: Vec<&str> =
        spec.needs.iter().filter(|&&n| !knows(world, knower, n)).map(|n| n.spec().label).collect();
    (!missing.is_empty()).then(|| format!("it needs {} first", missing.join(" and ")))
}

/// Whether another Academy works on `topic` for `knower` (`docs/context/research.md`: One topic
/// per Academy): one with that topic and a scholar of the realm, there or away fetching, its city
/// awake or resting. A realm never researches one topic in two Academies.
pub fn researched_elsewhere(
    world: &WorldState,
    knower: &str,
    topic: Topic,
    academy_id: &str,
) -> bool {
    // all: every Academy, resting or not.
    world.buildings.iter().any(|b| {
        b.id != academy_id
            && is_academy(b)
            && b.topic == Some(topic)
            // all: its scholars, resting or not.
            && world.residents.iter().any(|r| {
                matches!(&r.order, Some(ResidentOrder::Research(o)) if o.building_id == b.id)
                    && knower_of_resident(r).as_deref() == Some(knower)
            })
    })
}
