//! Research (`docs/context/research.md`, T135.1): scholars at an Academy research its topic,
//! using up their time and the topic's goods from the Academy's pile and their hands; the realm
//! keeps the progress and knows the topic once it is finished. The Research default fetches what
//! the Academy lacks.

use std::sync::Arc;

use csp_shared::balance::{ACADEMY_MAX_SCHOLARS, MAX_HUNGER, OWN_FOOD};
use csp_shared::terrain::{Terrain, TerrainMap};
use csp_shared::time::{TICKS_PER_GAME_DAY, TICKS_PER_GAME_YEAR};
use csp_shared::world::{
    Building, Good, Pile, RealmEventWhat, ResidentOrder, SkillName, Stat, Stock, Task, Topic,
    TopicProgress, WorldState,
};
use serde_json::{json, Value};

use csp_sim::default_scripts::default_script;
use csp_sim::invariants::check_all;
use csp_sim::order_sender::OrderSender;

use csp_sim::orders::{order_kinds, OrderQueue, OrderReply};
use csp_sim::queries::balance::skill_of;
use csp_sim::random::Mulberry32;
use csp_sim::research::card::research_card;
use csp_sim::research::{knows, level_cost, level_of, research_work, step_research};
use csp_sim::residents::{new_resident, NewResident};
use csp_sim::script_runner::{ScriptHost, ScriptRunner};
use csp_sim::scripts::RunnableScript;
use csp_sim::tick::Scratch;
use csp_sim::walking::Walking;
use csp_sim::world::{create_world, step_world};

const SIZE: i32 = 32;
const SCRIPT: u64 = 1;

/// Mara's realm r1 (Player 1) with city c1 and a finished Academy at (6, 6), its pile empty.
pub(crate) fn academy_world() -> (WorldState, TerrainMap) {
    let terrain =
        TerrainMap { size: SIZE, tiles: vec![Terrain::Plains as u8; (SIZE * SIZE) as usize] };
    let mut world = create_world(&terrain, 1);
    world.nodes.clear();
    world.realms.push(
        serde_json::from_value(json!({ "id": "r1", "userId": 1, "leaderId": "s1" })).unwrap(),
    );
    for b in [
        json!({ "id": "c1-hall", "kind": "townHall", "cityId": "c1", "x": 24, "y": 24 }),
        json!({ "id": "ac", "kind": "academy", "cityId": "c1", "x": 6, "y": 6 }),
    ] {
        world.buildings.push(serde_json::from_value(b).unwrap());
    }
    world.cities.push(
        serde_json::from_value(json!({
            "id": "c1", "name": "Ashford", "realmId": "r1", "townHallId": "c1-hall",
            "occupation": null,
        }))
        .unwrap(),
    );
    (world, terrain)
}

/// A grown resident of r1 on (x, y), Intellect 10, no skills, with their own Food.
pub(crate) fn add(world: &mut WorldState, id: &str, x: f64, y: f64) -> usize {
    let mut m = Mulberry32::new(world.residents.len() as f64 + 1.0);
    let fields = NewResident { id, owner: Some("r1"), city_id: Some("c1"), x, y, tick: 0.0 };
    let mut r = new_resident(&mut || m.next(), &fields, None);
    r.born_at = -20.0 * TICKS_PER_GAME_YEAR;
    r.stats.intellect = Stat { base: 10.0, trained: 0.0 };
    r.stats.strength = Stat { base: 10.0, trained: 0.0 };
    r.skills.clear();
    r.carried = [(Good::Food, OWN_FOOD)].into_iter().collect();
    world.residents.push(r);
    world.residents.len() - 1
}

fn academy(world: &WorldState) -> &Building {
    world.buildings.iter().find(|b| b.id == "ac").unwrap()
}

pub(crate) fn pile(world: &mut WorldState, goods: Value) {
    let goods: Stock = serde_json::from_value(goods).unwrap();
    world.piles.retain(|p| !(p.x == 6.0 && p.y == 6.0));
    world.piles.push(Pile { id: "acpile".into(), x: 6.0, y: 6.0, goods });
}

fn on_pile(world: &WorldState, g: Good) -> f64 {
    let p = world.piles.iter().find(|p| p.x == 6.0 && p.y == 6.0);
    p.and_then(|p| p.goods.get(&g).copied()).unwrap_or(0.0)
}

pub(crate) struct Queue(OrderQueue);

impl Queue {
    pub(crate) fn new(terrain: &TerrainMap) -> Self {
        Queue(OrderQueue::new(order_kinds(), Some(Arc::new(terrain.clone()))))
    }
    pub(crate) fn send(&mut self, world: &mut WorldState, order: Value) -> String {
        let reply = self.0.receive(world, &OrderSender::player(1, "Mara"), &json!("q"), &order);
        self.0.apply_all(world);
        match reply {
            OrderReply::Ack { .. } => "ack".into(),
            OrderReply::Rejected { reason, .. } => reason,
        }
    }
}

pub(crate) fn research(id: &str, topic: Option<&str>) -> Value {
    let mut o = json!({ "kind": "research", "residentId": id });
    if let Some(t) = topic {
        o["topic"] = json!(t);
    }
    o
}

/// Steps the world `ticks` times, everyone fed, every invariant holding after each step.
#[track_caller]
pub(crate) fn run(world: &mut WorldState, terrain: &TerrainMap, ticks: usize) {
    let mut scratch = Scratch::default();
    for _ in 0..ticks {
        for r in &mut world.residents {
            r.hunger = MAX_HUNGER;
        }
        step_world(world, terrain, &mut scratch, None, None);
        let broken = check_all(world, terrain);
        assert!(broken.is_empty(), "tick {}: {broken:?}", world.tick);
    }
}

pub(crate) fn progress(world: &WorldState, topic: Topic) -> Option<TopicProgress> {
    world.research.get("r1").and_then(|r| r.progress.get(&topic)).cloned()
}

pub(crate) fn learned(world: &WorldState) -> Vec<(Topic, u32)> {
    world
        .events
        .iter()
        .filter_map(|e| {
            if let RealmEventWhat::TopicLearned(t) = &e.what {
                Some((t.topic, t.level))
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn three_scholars_research_mining_with_the_goods_on_the_pile_and_the_realm_knows_it() {
    let (mut world, terrain) = academy_world();
    pile(&mut world, json!({ "food": 80, "wood": 30, "stone": 30 }));
    let mut q = Queue::new(&terrain);
    for (id, x) in [("s1", 6.0), ("s2", 7.0), ("s3", 6.0)] {
        add(&mut world, id, x, if id == "s3" { 7.0 } else { 6.0 });
        let topic = (id == "s1").then_some("mining");
        assert_eq!(q.send(&mut world, research(id, topic)), "ack", "{id}");
    }
    assert_eq!(academy(&world).topic, Some(Topic::Mining));
    let (total, goods) = level_cost(Topic::Mining, 1);
    let pace = research_work(&world.residents[0], 0.0);
    assert_eq!(pace, 1.0, "average Intellect, no Scholarship");
    // Half way: the realm's progress, and the goods used in step with it.
    run(&mut world, &terrain, (total / 3.0 / 2.0) as usize);
    let half = progress(&world, Topic::Mining).expect("progress");
    let share = half.work / total;
    assert!(share > 0.4 && share < 0.6, "{share}");
    for (g, n) in &goods {
        let used = half.used.get(g).copied().unwrap_or(0.0);
        assert_eq!(used, (n * share - 1e-9).ceil(), "{g:?}");
    }
    let card = research_card(&world, "r1");
    let ac = &card.academies["ac"];
    assert_eq!((ac.topic, ac.scholars), (Some(Topic::Mining), 3));
    assert!(ac.lacking.is_empty());
    let days = ac.days_left.expect("about how long");
    let want = (total - half.work) / 3.0 / TICKS_PER_GAME_DAY;
    assert!((days - want).abs() <= 0.051, "{days} vs {want}");
    // Through to the end: known, its progress gone, the Academy free for another topic.
    run(&mut world, &terrain, (total / 3.0) as usize);
    assert!(knows(&world, "r1", Topic::Mining));
    assert_eq!(level_of(&world, "r1", Topic::Mining), 1);
    assert_eq!(progress(&world, Topic::Mining), None);
    assert_eq!(academy(&world).topic, None);
    assert_eq!(learned(&world), vec![(Topic::Mining, 1)]);
    assert_eq!(research_card(&world, "r1").known.get(&Topic::Mining), Some(&1));
    // Every good it takes, used up from the pile; Food the scholars ate there aside.
    let cost = |g: Good| goods.get(&g).copied().unwrap_or(0.0);
    assert!((on_pile(&world, Good::Wood) - (30.0 - cost(Good::Wood))).abs() < 1e-6);
    assert!((on_pile(&world, Good::Stone) - (30.0 - cost(Good::Stone))).abs() < 1e-6);
    assert!(on_pile(&world, Good::Food) <= 80.0 - cost(Good::Food) + 1e-6);
    // Researching taught them Scholarship.
    let r = world.residents.iter().find(|r| r.id == "s1").unwrap();
    assert!(skill_of(r, SkillName::Scholarship) > 0.0);
    // A topic the realm knows can't be picked again.
    let again = research("s1", Some("mining"));
    assert_eq!(q.send(&mut world, again), "the realm knows Mining already");
}

#[test]
fn a_missing_good_stops_the_research_and_the_card_names_it() {
    let (mut world, terrain) = academy_world();
    pile(&mut world, json!({ "food": 40, "wood": 30 }));
    let mut q = Queue::new(&terrain);
    add(&mut world, "s1", 6.0, 6.0);
    assert_eq!(q.send(&mut world, research("s1", Some("mining"))), "ack");
    run(&mut world, &terrain, 50);
    assert_eq!(progress(&world, Topic::Mining), None, "nothing done, nothing used");
    assert_eq!(on_pile(&world, Good::Wood), 30.0);
    let r = world.residents.iter().find(|r| r.id == "s1").unwrap();
    assert_eq!(skill_of(r, SkillName::Scholarship), 0.0, "nothing learned");
    assert_eq!(research_card(&world, "r1").academies["ac"].lacking, vec![Good::Stone]);
    // Stone in a scholar's hands counts too, and the research goes on.
    world.residents[0].carried.insert(Good::Stone, 5.0);
    run(&mut world, &terrain, 50);
    assert!(progress(&world, Topic::Mining).is_some_and(|p| p.work > 0.0));
    assert!(world.residents[0].carried.get(&Good::Stone).copied().unwrap_or(0.0) < 5.0);
    assert!(research_card(&world, "r1").academies["ac"].lacking.is_empty());
}

#[test]
fn a_scholar_without_a_topic_waits_and_another_picks_one_for_the_academy() {
    let (mut world, terrain) = academy_world();
    pile(&mut world, json!({ "food": 40, "wood": 30, "stone": 30 }));
    let mut q = Queue::new(&terrain);
    add(&mut world, "s1", 6.0, 6.0);
    add(&mut world, "s2", 7.0, 7.0);
    assert_eq!(q.send(&mut world, research("s1", None)), "ack");
    run(&mut world, &terrain, 20);
    assert!(matches!(world.residents[0].order, Some(ResidentOrder::Research(_))));
    assert_eq!(progress(&world, Topic::Mining), None);
    assert_eq!(research_card(&world, "r1").academies["ac"].topic, None);
    assert_eq!(q.send(&mut world, research("s2", Some("mining"))), "ack");
    run(&mut world, &terrain, 20);
    let p = progress(&world, Topic::Mining).expect("both research it now");
    assert!((p.work - 40.0).abs() < 0.05, "{}", p.work);
}

#[test]
fn research_orders_are_refused_where_the_rules_say() {
    let (mut world, terrain) = academy_world();
    let mut q = Queue::new(&terrain);
    add(&mut world, "far", 12.0, 12.0);
    assert_eq!(q.send(&mut world, research("far", None)), "stand on an Academy to research there");
    let kid = add(&mut world, "kid", 6.0, 6.0);
    world.residents[kid].born_at = 0.0;
    assert_eq!(q.send(&mut world, research("kid", None)), "children can’t research");
    add(&mut world, "s0", 6.0, 6.0);
    assert_eq!(q.send(&mut world, research("s0", Some("magic"))), "no such topic");
    for i in 0..ACADEMY_MAX_SCHOLARS as usize {
        let id = format!("s{i}");
        if i > 0 {
            add(&mut world, &id, 7.0, 6.0);
        }
        assert_eq!(q.send(&mut world, research(&id, None)), "ack", "{id}");
    }
    assert_eq!(q.send(&mut world, research("s0", None)), "already researching here");
    add(&mut world, "more", 7.0, 7.0);
    assert_eq!(
        q.send(&mut world, research("more", None)),
        format!("it already has {ACADEMY_MAX_SCHOLARS} scholars")
    );
    // Like a workplace, an Academy is held by its scholars' realm: another's can't join them.
    world.residents.retain(|r| r.id != "s5");
    for r in world.residents.iter_mut().filter(|r| r.id.starts_with('s')) {
        r.owner = Some("r2".into());
    }
    assert_eq!(
        q.send(&mut world, research("more", None)),
        "another realm's scholars hold this Academy"
    );
}

#[test]
fn an_academy_of_no_city_researches_for_the_realm_of_its_scholars() {
    let (mut world, terrain) = academy_world();
    world.buildings.iter_mut().find(|b| b.id == "ac").unwrap().city_id = None;
    pile(&mut world, json!({ "food": 40, "wood": 30, "stone": 30 }));
    let mut q = Queue::new(&terrain);
    assert!(research_card(&world, "r1").academies.is_empty(), "nobody holds it yet");
    add(&mut world, "s1", 6.0, 6.0);
    assert_eq!(q.send(&mut world, research("s1", Some("mining"))), "ack");
    run(&mut world, &terrain, 10);
    assert!(progress(&world, Topic::Mining).is_some_and(|p| p.work > 0.0));
    assert_eq!(research_card(&world, "r1").academies["ac"].scholars, 1);
}

#[test]
fn a_scholar_who_leaves_the_academy_stops() {
    let (mut world, terrain) = academy_world();
    let mut q = Queue::new(&terrain);
    add(&mut world, "s1", 6.0, 6.0);
    assert_eq!(q.send(&mut world, research("s1", None)), "ack");
    world.residents[0].x = 10.0;
    run(&mut world, &terrain, 1);
    assert_eq!(world.residents[0].order, None);
}

#[test]
fn progress_stays_the_realms_when_its_scholars_stop_and_a_realm_new_after_a_leader_death_has_none()
{
    let (mut world, terrain) = academy_world();
    pile(&mut world, json!({ "food": 40, "wood": 30, "stone": 30 }));
    let mut q = Queue::new(&terrain);
    add(&mut world, "s1", 6.0, 6.0);
    assert_eq!(q.send(&mut world, research("s1", Some("mining"))), "ack");
    run(&mut world, &terrain, 30);
    world.residents[0].order = None;
    run(&mut world, &terrain, 30);
    let p = progress(&world, Topic::Mining).expect("kept");
    assert!((p.work - 30.0).abs() < 0.05, "{}", p.work);
    // What a realm knew is kept by its id: a realm new after a Leader death has another.
    world.research.get_mut("r1").unwrap().known.insert(Topic::Mining, 1);
    world.research.get_mut("r1").unwrap().progress.clear();
    assert!(knows(&world, "r1", Topic::Mining));
    assert!(!knows(&world, "r9", Topic::Mining));
    // Once the realm ends, what it knew goes with it.
    world.realms.clear();
    step_research(&mut world, &mut csp_sim::tick::Scratch::default());
    assert!(world.research.get("r1").is_none());
}

#[test]
fn the_research_invariants_find_goods_out_of_step_and_topics_off_academies() {
    let (mut world, terrain) = academy_world();
    let mut p = TopicProgress { work: 60.0, used: Stock::new() };
    p.used.insert(Good::Wood, 1.0);
    world.research.entry("r1".into()).or_default().progress.insert(Topic::Mining, p);
    world.buildings[0].topic = Some(Topic::Mining);
    let broken: Vec<String> =
        check_all(&world, &terrain).into_iter().map(|v| v.invariant).collect();
    assert!(broken.contains(&"research-progress-sound".to_string()), "{broken:?}");
    assert!(broken.contains(&"topics-only-at-academies".to_string()), "{broken:?}");
}

// The Research default

struct Host;

impl ScriptHost for Host {
    fn script(&self, _: u64) -> Option<RunnableScript> {
        let (name, source) = default_script(Task::Research);
        Some(RunnableScript {
            user_id: 1,
            name: name.into(),
            version: 1,
            source: source.into(),
            follows_default: true,
            task: None,
        })
    }
    fn sender(&self, user_id: u64) -> Option<OrderSender> {
        Some(OrderSender::player(user_id, "Mara"))
    }
    fn explored(&self, _: u64, _: i32, _: i32) -> bool {
        true
    }
}

fn scholar(world: &mut WorldState, id: &str, x: f64, y: f64, memory: Value) {
    let i = add(world, id, x, y);
    let r = &mut world.residents[i];
    r.script =
        Some(serde_json::from_value(json!({ "scriptId": SCRIPT, "memory": memory })).unwrap());
}

#[test]
fn the_research_default_sets_the_topic_and_fetches_what_the_academy_lacks() {
    let (mut world, terrain) = academy_world();
    world.buildings.push(
        serde_json::from_value(json!({
            "id": "st", "kind": "storage", "cityId": null, "realmId": "r1", "x": 10, "y": 6,
            "stock": { "food": 200, "wood": 200, "stone": 200 },
        }))
        .unwrap(),
    );
    scholar(&mut world, "s1", 6.0, 6.0, json!({ "academyId": "ac", "topic": "mining" }));
    scholar(&mut world, "s2", 7.0, 6.0, json!({ "academyId": "ac" }));
    let mut runner = ScriptRunner::new(Arc::new(terrain.clone()), Arc::new(Host), order_kinds());
    let mut scratch = Scratch::default();
    let mut walking = Walking::without_budget(Arc::new(terrain.clone()));
    let (total, _) = level_cost(Topic::Mining, 1);
    let mut most_fetchers = 0;
    for _ in 0..(total as usize) {
        if knows(&world, "r1", Topic::Mining) {
            break;
        }
        for r in &mut world.residents {
            r.hunger = MAX_HUNGER;
        }
        assert_eq!(runner.run_all(&mut world, &mut scratch, true), vec![]);
        let fetching = world
            .residents
            .iter()
            .filter(|r| {
                r.script
                    .as_ref()
                    .is_some_and(|s| s.memory.get("input").is_some_and(|v| !v.is_null()))
            })
            .count();
        most_fetchers = most_fetchers.max(fetching);
        step_world(&mut world, &terrain, &mut scratch, Some(&mut walking), None);
    }
    let logs: Vec<String> = world
        .residents
        .iter()
        .map(|r| {
            format!(
                "{} {:?} {:?} {:?}",
                r.id,
                r.order,
                r.script_log,
                r.script.as_ref().map(|s| &s.memory)
            )
        })
        .collect();
    assert!(knows(&world, "r1", Topic::Mining), "{:?} {logs:#?}", progress(&world, Topic::Mining));
    assert_eq!(most_fetchers, 1, "one fetcher at a time");
    let st = world.buildings.iter().find(|b| b.id == "st").unwrap().stock.clone().unwrap();
    let stone = level_cost(Topic::Mining, 1).1[&Good::Stone];
    assert!(st[&Good::Stone] <= 200.0 - stone + 1e-6, "the stone came from the storage");
    assert_eq!(check_all(&world, &terrain), vec![]);
}
