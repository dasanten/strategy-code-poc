//! Books (`docs/context/research.md`: Book, T135.6): a finished topic leaves one Book on the
//! Academy's pile, its scholars carry it home, and it is a good in every way, by its title.

use std::sync::Arc;

use csp_shared::balance::MAX_HUNGER;
use csp_shared::terrain::TerrainMap;
use csp_shared::world::{BookOf, CrimeKind, Good, Stock, Task, Topic, WorldState};
use serde_json::{json, Value};

use csp_sim::default_scripts::default_script;
use csp_sim::invariants::{check_all, invariant_named};
use csp_sim::order_sender::OrderSender;
use csp_sim::orders::{order_kinds, OrderQueue, OrderReply};
use csp_sim::research::books::book;
use csp_sim::research::{knows, level_cost, topic_finished};
use csp_sim::script_runner::{ScriptHost, ScriptRunner};
use csp_sim::scripts::RunnableScript;
use csp_sim::survival::die;
use csp_sim::tick::Scratch;
use csp_sim::walking::Walking;
use csp_sim::world::step_world;

use crate::research::{academy_world, add, pile, research, run, Queue};

const MINING: Good = Good::Book(BookOf { topic: Topic::Mining, level: 1 });

pub(crate) fn on_pile(world: &WorldState, g: Good) -> f64 {
    let p = world.piles.iter().find(|p| p.x == 6.0 && p.y == 6.0);
    p.and_then(|p| p.goods.get(&g).copied()).unwrap_or(0.0)
}

pub(crate) fn storage_world() -> (WorldState, TerrainMap) {
    let (mut world, terrain) = academy_world();
    world.buildings.push(
        serde_json::from_value(json!({
            "id": "st", "kind": "storage", "cityId": null, "realmId": "r1", "x": 10, "y": 6,
            "stock": { "food": 200, "wood": 200, "stone": 200 },
        }))
        .unwrap(),
    );
    (world, terrain)
}

pub(crate) fn in_storage(world: &WorldState, g: Good) -> f64 {
    let st = world.buildings.iter().find(|b| b.id == "st").unwrap();
    st.stock.as_ref().and_then(|s| s.get(&g).copied()).unwrap_or(0.0)
}

#[test]
fn finishing_a_topic_leaves_one_book_of_it_on_the_academy_pile() {
    let (mut world, terrain) = academy_world();
    pile(&mut world, json!({ "food": 40, "wood": 30, "stone": 30 }));
    let mut q = Queue::new(&terrain);
    for (id, x) in [("s1", 6.0), ("s2", 7.0), ("s3", 6.0)] {
        add(&mut world, id, x, if id == "s3" { 7.0 } else { 6.0 });
        let topic = (id == "s1").then_some("mining");
        assert_eq!(q.send(&mut world, research(id, topic)), "ack", "{id}");
    }
    let (total, _) = level_cost(Topic::Mining, 1);
    // Every invariant holds after each tick, the Books one too.
    run(&mut world, &terrain, (total / 3.0) as usize + 2);
    assert!(knows(&world, "r1", Topic::Mining));
    assert_eq!(on_pile(&world, MINING), 1.0);
    assert_eq!(world.books_written.get(&MINING), Some(&1));
    assert_eq!(world.books_written.len(), 1);
}

#[test]
fn each_level_of_an_improvement_topic_writes_a_book_of_that_level() {
    let (mut world, _) = academy_world();
    let mut scratch = Scratch::default();
    topic_finished(&mut world, &mut scratch, "r1", Topic::Forestry, "ac");
    topic_finished(&mut world, &mut scratch, "r1", Topic::Forestry, "ac");
    assert_eq!(on_pile(&world, book(Topic::Forestry, 1)), 1.0);
    assert_eq!(on_pile(&world, book(Topic::Forestry, 2)), 1.0);
    // An Academy gone by now leaves no Book, and none is counted.
    topic_finished(&mut world, &mut scratch, "r1", Topic::Masonry, "nowhere");
    assert!(!world.books_written.contains_key(&book(Topic::Masonry, 1)));
}

#[test]
fn a_book_is_named_by_its_topic_and_level() {
    assert_eq!(MINING.key(), "book:mining:1");
    assert_eq!(book(Topic::DeepMining, 12).key(), "book:deepMining:12");
    assert_eq!(MINING.name(), "book");
    for g in [MINING, book(Topic::Teaching, 3), Good::Wood] {
        assert_eq!(Good::parse(&g.key()), Some(g));
        let json = serde_json::to_value(g).unwrap();
        assert_eq!(serde_json::from_value::<Good>(json).unwrap(), g);
    }
    for bad in ["book:mining:0", "book:mining:01", "book:mining", "book:nonsense:1", "book"] {
        assert_eq!(Good::parse(bad), None, "{bad}");
    }
    // A stock keeps each title apart, in a save as in the world.
    let stock: Stock = serde_json::from_value(json!({ "book:mining:1": 2, "wood": 3 })).unwrap();
    assert_eq!(stock.get(&MINING), Some(&2.0));
    let back = serde_json::to_value(&stock).unwrap();
    assert_eq!(back, json!({ "book:mining:1": 2.0, "wood": 3.0 }));
    // It weighs as its block says, whatever its topic.
    assert_eq!(MINING.spec().weight, book(Topic::Ships, 1).spec().weight);
}

#[test]
fn the_books_invariant_finds_a_book_never_written() {
    let (mut world, terrain) = academy_world();
    let check = invariant_named("books-only-written").expect("the invariant");
    pile(&mut world, json!({ "book:mining:1": 1 }));
    assert_eq!((check.check)(&world, &terrain).len(), 1, "never written");
    world.books_written.insert(MINING, 1);
    assert_eq!((check.check)(&world, &terrain), vec![]);
    // The one written can't turn into another topic or level.
    pile(&mut world, json!({ "book:mining:2": 1 }));
    assert_eq!((check.check)(&world, &terrain).len(), 1, "changed its level");
}

#[test]
fn a_book_is_picked_up_stored_and_dropped_at_a_death_as_any_good() {
    let (mut world, terrain) = storage_world();
    world.books_written.insert(MINING, 1);
    pile(&mut world, json!({ "book:mining:1": 1 }));
    add(&mut world, "s1", 20.0, 20.0); // r1's Leader
    let i = add(&mut world, "w1", 6.0, 6.0);
    let mut q = Queue::new(&terrain);
    let take = json!({
        "kind": "pickUp", "residentId": "w1", "spot": { "kind": "ground" },
        "goods": { "book:mining:1": 1 },
    });
    assert_eq!(q.send(&mut world, take), "ack");
    run(&mut world, &terrain, 1);
    assert_eq!(world.residents[i].carried.get(&MINING), Some(&1.0));
    assert_eq!(on_pile(&world, MINING), 0.0);
    (world.residents[i].x, world.residents[i].y) = (10.0, 6.0); // at the storage
    let store = json!({
        "kind": "store", "residentId": "w1", "goods": ["book:mining:1"],
        "to": "st",
    });
    assert_eq!(q.send(&mut world, store), "ack");
    run(&mut world, &terrain, 2);
    assert_eq!(in_storage(&world, MINING), 1.0);
    // Carried again, it drops where its carrier dies.
    let st = world.buildings.iter_mut().find(|b| b.id == "st").unwrap();
    st.stock.as_mut().unwrap().shift_remove(&MINING);
    let r = &mut world.residents[i];
    r.carried.insert(MINING, 1.0);
    let (x, y) = (r.x, r.y);
    die(&mut world, "w1");
    let dropped = world.piles.iter().find(|p| p.x == x.floor() && p.y == y.floor());
    assert_eq!(dropped.and_then(|p| p.goods.get(&MINING)), Some(&1.0));
    assert_eq!(check_all(&world, &terrain), vec![]);
}

#[test]
fn taking_a_book_from_another_realms_storage_is_theft() {
    let (mut world, terrain) = storage_world();
    world.books_written.insert(MINING, 1);
    world.buildings.iter_mut().find(|b| b.id == "st").unwrap().stock =
        Some(serde_json::from_value(json!({ "book:mining:1": 1 })).unwrap());
    world.realms.push(
        serde_json::from_value(json!({ "id": "r2", "userId": 2, "leaderId": "t1" })).unwrap(),
    );
    add(&mut world, "s1", 20.0, 20.0);
    let i = add(&mut world, "t1", 10.0, 6.0);
    (world.residents[i].owner, world.residents[i].city_id) = (Some("r2".into()), None);
    let mut queue = OrderQueue::new(order_kinds(), Some(Arc::new(terrain.clone())));
    let take = json!({
        "kind": "pickUp", "residentId": "t1", "spot": { "kind": "storage", "storageId": "st" },
        "goods": { "book:mining:1": 1 },
    });
    let reply = queue.receive(&world, &OrderSender::player(2, "Tobin"), &json!("q"), &take);
    assert!(matches!(reply, OrderReply::Ack { .. }), "{reply:?}");
    queue.apply_all(&mut world);
    run(&mut world, &terrain, 1);
    assert_eq!(world.residents[i].carried.get(&MINING), Some(&1.0));
    let theft = world.crimes.iter().find(|c| c.kind == CrimeKind::Theft).expect("a theft");
    assert_eq!(theft.goods.as_ref().and_then(|g| g.get(&MINING)), Some(&1.0));
}

// The Research default

pub(crate) struct Host;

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

pub(crate) fn scholar(world: &mut WorldState, id: &str, x: f64, memory: Value) {
    let i = add(world, id, x, 6.0);
    world.residents[i].script =
        Some(serde_json::from_value(json!({ "scriptId": 1, "memory": memory })).unwrap());
}

#[test]
fn the_research_default_carries_the_book_written_to_the_storage() {
    let (mut world, terrain) = storage_world();
    pile(&mut world, json!({ "food": 40, "wood": 30, "stone": 30 }));
    scholar(&mut world, "s1", 6.0, json!({ "academyId": "ac", "topic": "mining" }));
    scholar(&mut world, "s2", 7.0, json!({ "academyId": "ac" }));
    let mut runner = ScriptRunner::new(Arc::new(terrain.clone()), Arc::new(Host), order_kinds());
    let mut scratch = Scratch::default();
    let mut walking = Walking::without_budget(Arc::new(terrain.clone()));
    let (total, _) = level_cost(Topic::Mining, 1);
    let mut carriers = 0;
    for _ in 0..(total as usize + 200) {
        if in_storage(&world, MINING) > 0.0 {
            break;
        }
        for r in &mut world.residents {
            r.hunger = MAX_HUNGER;
        }
        assert_eq!(runner.run_all(&mut world, &mut scratch, true), vec![]);
        let carrying = world
            .residents
            .iter()
            .filter(|r| {
                r.script
                    .as_ref()
                    .is_some_and(|s| s.memory.get("books").is_some_and(|v| !v.is_null()))
            })
            .count();
        carriers = carriers.max(carrying);
        step_world(&mut world, &terrain, &mut scratch, Some(&mut walking), None);
        assert_eq!(check_all(&world, &terrain), vec![], "tick {}", world.tick);
    }
    assert!(knows(&world, "r1", Topic::Mining));
    let logs: Vec<String> = world.residents.iter().map(|r| format!("{r:?}")).collect();
    assert_eq!(in_storage(&world, MINING), 1.0, "{logs:#?}");
    assert_eq!(on_pile(&world, MINING), 0.0);
    assert_eq!(carriers, 1, "one carrier");
}
