//! Knowing a topic by hand (`docs/context/research.md`: Knowing a topic; ADR 0043), so a tester
//! needn't wait for the scholars.

use csp_shared::world::{Topic, WorldState};

use crate::research::{academy_holder, level_of};
use crate::world_index::city_by_id;

/// The realm, or NPC city, `knower` knows `topic` now: an improvement topic its next level, and
/// every topic it needs and doesn't know yet at its first, so the tree stays whole. Their progress
/// is gone, and its Academies on an unlocking topic it now knows have none until another is
/// picked, as when one is finished. Nothing is used up and the realm log says nothing.
pub fn know_topic(world: &mut WorldState, knower: &str, topic: Topic) -> Result<String, String> {
    let is_knower = world.realms.iter().any(|r| r.id == knower)
        || city_by_id(world, knower).is_some_and(|c| c.realm_id.is_none());
    if !is_knower {
        return Err("No such realm.".into());
    }
    let spec = topic.spec();
    if !spec.improvement() && level_of(world, knower, topic) > 0 {
        return Err(format!("The realm knows {} already.", spec.label));
    }
    let mut learnt = Vec::new();
    learn_with_needs(world, knower, topic, &mut learnt);
    // all: the knower's Academies, resting or not.
    for i in 0..world.buildings.len() {
        let b = &world.buildings[i];
        let unlocking = b.topic.is_some_and(|t| learnt.contains(&t) && !t.spec().improvement());
        if unlocking && academy_holder(world, b).as_deref() == Some(knower) {
            world.buildings[i].topic = None;
        }
    }
    let what = if spec.improvement() {
        format!("{} level {}", spec.label, level_of(world, knower, topic))
    } else {
        spec.label.to_string()
    };
    Ok(match learnt.len() {
        1 => format!("The realm knows {what}."),
        n => format!("The realm knows {what}, and the {} topics it needs.", n - 1),
    })
}

fn learn_with_needs(world: &mut WorldState, knower: &str, topic: Topic, learnt: &mut Vec<Topic>) {
    for &need in topic.spec().needs {
        if level_of(world, knower, need) == 0 {
            learn_with_needs(world, knower, need, learnt);
        }
    }
    let level = level_of(world, knower, topic) + 1;
    let entry = world.research.entry(knower.to_string()).or_default();
    entry.progress.shift_remove(&topic);
    entry.known.insert(topic, level);
    learnt.push(topic);
}
