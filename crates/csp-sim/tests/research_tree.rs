//! The topic tree and the levels (`docs/context/research.md`: Topic tree, Unlocking topic,
//! Improvement topic, One topic per Academy, Progress; T135.2): the tree has no loops, every topic
//! can be reached from the starting set and takes no good only a later topic makes; levels cost
//! more and give less; a realm researches a topic in one Academy at a time and keeps its progress
//! when an Academy switches.

use std::collections::HashSet;

use csp_shared::world::{Good, Topic, TopicProgress, WorldState};
use serde_json::json;

use csp_sim::research::{level_cost, level_gain, level_of};

use crate::research::{academy_world, add, learned, pile, progress, research, run, Queue};

/// Goods every realm has without research: it gathers Food, Wood and Stone and trades for Coins.
const HAD_WITHOUT_RESEARCH: [Good; 4] = [Good::Food, Good::Wood, Good::Stone, Good::Coins];

/// The topics `topic` needs, and the topics those need, all the way down.
fn ancestors(topic: Topic) -> HashSet<Topic> {
    let mut seen = HashSet::new();
    let mut todo: Vec<Topic> = topic.spec().needs.to_vec();
    while let Some(t) = todo.pop() {
        if seen.insert(t) {
            todo.extend_from_slice(t.spec().needs);
        }
    }
    seen
}

#[test]
fn the_tree_has_no_loops_and_every_topic_can_be_reached_from_the_starting_set() {
    for &t in Topic::ALL {
        assert!(!ancestors(t).contains(&t), "{t:?} needs itself");
    }
    // Starting with nothing known, take up every topic whose needs are known, until none is left.
    let mut known: HashSet<Topic> = HashSet::new();
    loop {
        let open: Vec<Topic> = Topic::ALL
            .iter()
            .copied()
            .filter(|t| !known.contains(t) && t.spec().needs.iter().all(|n| known.contains(n)))
            .collect();
        if open.is_empty() {
            break;
        }
        known.extend(open);
    }
    let unreached: Vec<_> = Topic::ALL.iter().filter(|t| !known.contains(t)).collect();
    assert!(unreached.is_empty(), "never reached: {unreached:?}");
}

#[test]
fn no_topic_takes_a_good_that_only_a_later_topic_lets_a_realm_make() {
    for &t in Topic::ALL {
        let before = ancestors(t);
        for good in level_cost(t, 1).1.keys() {
            if HAD_WITHOUT_RESEARCH.contains(good) {
                continue;
            }
            let makers: Vec<Topic> =
                Topic::ALL.iter().copied().filter(|u| u.spec().makes.contains(good)).collect();
            assert!(!makers.is_empty(), "{t:?} takes {good:?}, which no topic makes");
            assert!(
                makers.iter().any(|u| before.contains(u)),
                "{t:?} takes {good:?}, made only by {makers:?}, which it doesn't need"
            );
        }
    }
}

#[test]
fn improvement_levels_cost_more_and_give_less_without_end_and_unlocking_topics_have_one() {
    for &t in Topic::ALL {
        let spec = t.spec();
        if !spec.improvement() {
            assert!(!spec.makes.is_empty() || !spec.gives.is_empty(), "{t:?}");
            assert_eq!(level_gain(t, 1), 0.0, "{t:?}");
            continue;
        }
        assert!(spec.makes.is_empty(), "{t:?} makes nothing new");
        let mut last = level_cost(t, 1);
        let mut gain = level_gain(t, 1);
        assert!(gain > 0.0, "{t:?}");
        for level in 2..=40 {
            let cost = level_cost(t, level);
            assert!(cost.0 > last.0 * 1.2, "{t:?} level {level}: work grows clearly");
            for (g, n) in &cost.1 {
                assert!(*n >= last.1[g] && n.fract() == 0.0, "{t:?} level {level} {g:?}");
            }
            let next = level_gain(t, level);
            assert!(next < gain && next > 0.0, "{t:?} level {level}: the gain shrinks");
            (last, gain) = (cost, next);
        }
    }
}

/// A second finished Academy, "ac2", at (14, 6) in c1, its pile `goods`.
fn second_academy(world: &mut WorldState, goods: serde_json::Value) {
    let b = json!({ "id": "ac2", "kind": "academy", "cityId": "c1", "x": 14, "y": 6 });
    world.buildings.push(serde_json::from_value(b).unwrap());
    let goods = serde_json::from_value(goods).unwrap();
    world.piles.push(csp_shared::world::Pile { id: "ac2pile".into(), x: 14.0, y: 6.0, goods });
}

fn work_on(world: &WorldState, topic: Topic) -> f64 {
    progress(world, topic).map_or(0.0, |p| p.work)
}

#[test]
fn two_academies_research_two_topics_at_once_and_refuse_the_same_one() {
    let (mut world, terrain) = academy_world();
    let mut q = Queue::new(&terrain);
    pile(&mut world, json!({ "food": 40, "wood": 40, "stone": 40 }));
    second_academy(&mut world, json!({ "food": 40, "wood": 40, "stone": 40 }));
    add(&mut world, "s1", 6.0, 6.0);
    add(&mut world, "s2", 14.0, 6.0);
    assert_eq!(q.send(&mut world, research("s1", Some("mining"))), "ack");
    assert_eq!(
        q.send(&mut world, research("s2", Some("mining"))),
        "another Academy of the realm researches Mining"
    );
    assert_eq!(q.send(&mut world, research("s2", Some("drill"))), "ack");
    run(&mut world, &terrain, 20);
    assert!(work_on(&world, Topic::Mining) > 0.0 && work_on(&world, Topic::Drill) > 0.0);
    // Set on both by hand, the realm still works the topic in one of them only.
    world.buildings.iter_mut().find(|b| b.id == "ac2").unwrap().topic = Some(Topic::Mining);
    let (mining, drill) = (work_on(&world, Topic::Mining), work_on(&world, Topic::Drill));
    run(&mut world, &terrain, 10);
    // About 1 a tick a scholar: one Academy's ten ticks, not two.
    let gained = work_on(&world, Topic::Mining) - mining;
    assert!(gained > 9.0 && gained < 11.0, "one scholar's work: {gained}");
    assert_eq!(work_on(&world, Topic::Drill), drill);
}

#[test]
fn an_academy_switches_topics_and_the_realm_keeps_its_progress() {
    let (mut world, terrain) = academy_world();
    let mut q = Queue::new(&terrain);
    pile(&mut world, json!({ "food": 60, "wood": 60, "stone": 60 }));
    add(&mut world, "s1", 6.0, 6.0);
    assert_eq!(q.send(&mut world, research("s1", Some("mining"))), "ack");
    run(&mut world, &terrain, 30);
    let mining = progress(&world, Topic::Mining).expect("mining progress");
    assert_eq!(q.send(&mut world, research("s1", Some("drill"))), "ack", "switches");
    run(&mut world, &terrain, 30);
    assert_eq!(progress(&world, Topic::Mining), Some(mining.clone()), "kept while away");
    assert!(work_on(&world, Topic::Drill) > 0.0);
    assert_eq!(q.send(&mut world, research("s1", Some("mining"))), "ack", "and back");
    run(&mut world, &terrain, 10);
    assert!(work_on(&world, Topic::Mining) > mining.work);
}

#[test]
fn a_topic_whose_needs_are_unknown_or_an_unlocking_topic_known_is_refused() {
    let (mut world, terrain) = academy_world();
    let mut q = Queue::new(&terrain);
    add(&mut world, "s1", 6.0, 6.0);
    assert_eq!(q.send(&mut world, research("s1", Some("smelting"))), "it needs Mining first");
    assert_eq!(
        q.send(&mut world, research("s1", Some("crossbows"))),
        "it needs Archery and Arms first"
    );
    let known = &mut world.research.entry("r1".into()).or_default().known;
    known.insert(Topic::Mining, 1);
    assert_eq!(
        q.send(&mut world, research("s1", Some("mining"))),
        "the realm knows Mining already"
    );
    assert_eq!(q.send(&mut world, research("s1", Some("smelting"))), "ack");
}

#[test]
fn an_improvement_topic_goes_on_to_its_next_level_at_the_same_academy() {
    let (mut world, terrain) = academy_world();
    let mut q = Queue::new(&terrain);
    let known = &mut world.research.entry("r1".into()).or_default().known;
    for t in [Topic::Mining, Topic::Smelting, Topic::Smithing] {
        known.insert(t, 1);
    }
    // Level 1 of Forestry all but done: its goods used, two ticks of work left.
    let (total, goods) = level_cost(Topic::Forestry, 1);
    let research_of = world.research.get_mut("r1").unwrap();
    research_of.progress.insert(Topic::Forestry, TopicProgress { work: total - 2.0, used: goods });
    pile(&mut world, json!({ "food": 60, "wood": 60, "tools": 10 }));
    add(&mut world, "s1", 6.0, 6.0);
    assert_eq!(q.send(&mut world, research("s1", Some("forestry"))), "ack");
    run(&mut world, &terrain, 5);
    assert_eq!(level_of(&world, "r1", Topic::Forestry), 1);
    assert_eq!(learned(&world), vec![(Topic::Forestry, 1)]);
    let academy = world.buildings.iter().find(|b| b.id == "ac").unwrap();
    assert_eq!(academy.topic, Some(Topic::Forestry), "on to level 2");
    assert!(work_on(&world, Topic::Forestry) > 0.0, "level 2 under way");
    assert_eq!(
        q.send(&mut world, research("s1", Some("forestry"))),
        "already researching here",
        "a known improvement topic is not refused as known"
    );
}
