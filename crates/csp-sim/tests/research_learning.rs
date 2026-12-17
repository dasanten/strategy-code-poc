//! Learning from a Book (`docs/context/research.md`: Book, T135.7): a Book of a topic the realm
//! doesn't know, at its Academy, makes that topic cost `BOOK_COST_SHARE` of its work and goods; the
//! Book stays, and the scholars fetch one from the realm's storage.

use std::sync::Arc;

use csp_shared::balance::{BOOK_COST_SHARE, MAX_HUNGER};
use csp_shared::world::{BookOf, Building, Good, Offer, Topic, WorldState};
use serde_json::json;

use csp_sim::invariants::check_all;
use csp_sim::orders::order_kinds;
use csp_sim::research::books::{book, book_cost, books_of, cost_at};
use csp_sim::research::card::{academy_card, research_card};
use csp_sim::research::{input_to_fetch, knows, level_cost, progress_share};
use csp_sim::script_runner::ScriptRunner;
use csp_sim::tick::Scratch;
use csp_sim::walking::Walking;
use csp_sim::world::step_world;

use crate::research::{academy_world, add, pile, progress, research, run, Queue};
use crate::research_books::{in_storage, on_pile, scholar, storage_world, Host};

const MINING: Good = Good::Book(BookOf { topic: Topic::Mining, level: 1 });

fn academy(world: &WorldState) -> &Building {
    world.buildings.iter().find(|b| b.id == "ac").unwrap()
}

/// A Book of `g`'s title, written once somewhere else and come here (so the books invariant holds).
fn came(world: &mut WorldState, g: Good) {
    *world.books_written.entry(g).or_insert(0) += 1;
}

#[test]
fn with_a_stolen_book_at_the_academy_a_topic_costs_the_share() {
    let (mut world, terrain) = academy_world();
    pile(&mut world, json!({ "food": 40, "wood": 30, "stone": 30, "book:mining:1": 1 }));
    came(&mut world, MINING);
    let mut q = Queue::new(&terrain);
    add(&mut world, "s1", 6.0, 6.0);
    assert_eq!(q.send(&mut world, research("s1", Some("mining"))), "ack");
    let (full, full_goods) = level_cost(Topic::Mining, 1);
    let (total, goods) = book_cost(Topic::Mining, 1);
    assert!((total - full * BOOK_COST_SHARE).abs() < 1e-9);
    assert_eq!(cost_at(&world, academy(&world), Topic::Mining, 1), (total, goods.clone()));
    // The card says so, and its days are the Book's.
    let card = academy_card(&world, "r1", academy(&world));
    assert_eq!(card.book, Some(MINING));
    assert_eq!(research_card(&world, "r1").books.get(&Topic::Mining), Some(&1));
    run(&mut world, &terrain, total.ceil() as usize + 1);
    assert!(knows(&world, "r1", Topic::Mining));
    for g in [Good::Wood, Good::Stone] {
        assert!(goods[&g] < full_goods[&g]);
        assert_eq!(on_pile(&world, g), 30.0 - goods[&g], "{g:?}");
    }
    // The Book stays, and the one written joins it.
    assert_eq!(on_pile(&world, MINING), 2.0);
}

#[test]
fn without_a_book_the_topic_costs_in_full() {
    let (world, _) = academy_world();
    let full = level_cost(Topic::Mining, 1);
    assert_eq!(cost_at(&world, academy(&world), Topic::Mining, 1), full);
    // A Book of another topic helps nothing with this one.
    let (mut world, _) = academy_world();
    pile(&mut world, json!({ "book:masonry:1": 1 }));
    assert_eq!(cost_at(&world, academy(&world), Topic::Mining, 1), full);
}

#[test]
fn a_book_of_an_improvement_level_helps_with_every_level_up_to_its_own() {
    let (mut world, _) = academy_world();
    pile(&mut world, json!({ "book:forestry:2": 1 }));
    let at = |level| cost_at(&world, academy(&world), Topic::Forestry, level);
    assert_eq!(at(1), book_cost(Topic::Forestry, 1));
    assert_eq!(at(2), book_cost(Topic::Forestry, 2));
    assert_eq!(at(3), level_cost(Topic::Forestry, 3));
}

#[test]
fn a_book_whose_topic_needs_are_not_known_helps_nothing_yet_and_the_card_says_why() {
    let (mut world, terrain) = academy_world();
    let steel = book(Topic::Steel, 1);
    pile(&mut world, json!({ "book:steel:1": 1 }));
    came(&mut world, steel);
    let mut q = Queue::new(&terrain);
    add(&mut world, "s1", 6.0, 6.0);
    // Steel needs Arms first: the realm can't take it up, Book or not.
    assert_ne!(q.send(&mut world, research("s1", Some("steel"))), "ack");
    let card = academy_card(&world, "r1", academy(&world));
    assert_eq!(card.waiting_book, Some(steel));
    assert_eq!(card.book, None);
    assert_eq!(check_all(&world, &terrain), vec![]);
}

#[test]
fn progress_already_made_counts() {
    let (mut world, terrain) = academy_world();
    pile(&mut world, json!({ "food": 40, "wood": 30, "stone": 30 }));
    let mut q = Queue::new(&terrain);
    add(&mut world, "s1", 6.0, 6.0);
    assert_eq!(q.send(&mut world, research("s1", Some("mining"))), "ack");
    let (full, _) = level_cost(Topic::Mining, 1);
    let (total, _) = book_cost(Topic::Mining, 1);
    // A third of the way in full: more than the Book's whole cost.
    let ticks = (full / 3.0).ceil() as usize;
    assert!(ticks as f64 > total);
    run(&mut world, &terrain, ticks);
    assert!(!knows(&world, "r1", Topic::Mining));
    let had = progress(&world, Topic::Mining).unwrap();
    // The Book comes: the next tick finishes the level, using nothing more.
    let i = world.piles.iter().position(|p| p.x == 6.0 && p.y == 6.0).unwrap();
    world.piles[i].goods.insert(MINING, 1.0);
    came(&mut world, MINING);
    // Until then the card and the scripts say all of it is done, never more.
    assert!(had.work > book_cost(Topic::Mining, 1).0, "{had:?}");
    assert_eq!(research_card(&world, "r1").progress[&Topic::Mining], 1.0);
    assert_eq!(progress_share(&world, "r1", Topic::Mining), Some(1.0));
    let wood = on_pile(&world, Good::Wood);
    run(&mut world, &terrain, 1);
    assert!(knows(&world, "r1", Topic::Mining), "{had:?}");
    assert_eq!(on_pile(&world, Good::Wood), wood);
}

#[test]
fn the_research_default_fetches_a_book_from_the_storage_and_keeps_it_at_the_academy() {
    let (mut world, terrain) = storage_world();
    let st = world.buildings.iter_mut().find(|b| b.id == "st").unwrap();
    st.stock.as_mut().unwrap().insert(MINING, 1.0);
    came(&mut world, MINING);
    pile(&mut world, json!({ "food": 40, "wood": 30, "stone": 30 }));
    scholar(&mut world, "s1", 6.0, json!({ "academyId": "ac", "topic": "mining" }));
    scholar(&mut world, "s2", 7.0, json!({ "academyId": "ac" }));
    assert_eq!(books_of(&world, "r1").get(&Topic::Mining), Some(&1));
    let mut runner = ScriptRunner::new(Arc::new(terrain.clone()), Arc::new(Host), order_kinds());
    let mut scratch = Scratch::default();
    let mut walking = Walking::without_budget(Arc::new(terrain.clone()));
    let (full, _) = level_cost(Topic::Mining, 1);
    let mut kept = false;
    // Two scholars without a Book need half the full cost in ticks, and one goes fetching.
    for _ in 0..(full / 2.0) as usize {
        if knows(&world, "r1", Topic::Mining) {
            break;
        }
        for r in &mut world.residents {
            r.hunger = MAX_HUNGER;
        }
        assert_eq!(runner.run_all(&mut world, &mut scratch, true), vec![]);
        step_world(&mut world, &terrain, &mut scratch, Some(&mut walking), None);
        assert_eq!(check_all(&world, &terrain), vec![], "tick {}", world.tick);
        kept |= on_pile(&world, MINING) == 1.0;
    }
    let logs: Vec<String> = world.residents.iter().map(|r| format!("{r:?}")).collect();
    assert!(kept, "the Book lay on the pile: {logs:#?}");
    // Learned at the Book's cost, well before the full cost's time.
    assert!(knows(&world, "r1", Topic::Mining), "{logs:#?}");
    assert_eq!(in_storage(&world, MINING), 0.0);
}

#[test]
fn a_book_taken_away_partway_leaves_the_rest_at_full_cost_and_the_goods_in_step() {
    let (mut world, terrain) = academy_world();
    pile(&mut world, json!({ "food": 40, "wood": 30, "stone": 30, "book:mining:1": 1 }));
    came(&mut world, MINING);
    let mut q = Queue::new(&terrain);
    add(&mut world, "s1", 6.0, 6.0);
    assert_eq!(q.send(&mut world, research("s1", Some("mining"))), "ack");
    let (total, _) = book_cost(Topic::Mining, 1);
    // Every invariant holds after each tick (`run`), the goods used one too.
    run(&mut world, &terrain, (total / 2.0) as usize);
    let i = world.piles.iter().position(|p| p.x == 6.0 && p.y == 6.0).unwrap();
    world.piles[i].goods.shift_remove(&MINING);
    world.books_written.shift_remove(&MINING);
    run(&mut world, &terrain, total.ceil() as usize);
    assert!(!knows(&world, "r1", Topic::Mining));
    let (full, _) = level_cost(Topic::Mining, 1);
    assert_eq!(cost_at(&world, academy(&world), Topic::Mining, 1).0, full);
}

#[test]
fn a_book_set_aside_for_an_offer_is_not_fetched() {
    let (mut world, terrain) = storage_world();
    let st = world.buildings.iter_mut().find(|b| b.id == "st").unwrap();
    st.stock.as_mut().unwrap().insert(MINING, 1.0);
    came(&mut world, MINING);
    pile(&mut world, json!({ "food": 40, "wood": 30, "stone": 30 }));
    let mut q = Queue::new(&terrain);
    add(&mut world, "s1", 6.0, 6.0);
    assert_eq!(q.send(&mut world, research("s1", Some("mining"))), "ack");
    let wanted = |world: &WorldState| {
        let s1 = world.residents.iter().find(|r| r.id == "s1").unwrap();
        input_to_fetch(world, academy(world), s1).contains_key(&MINING)
    };
    assert!(wanted(&world));
    world.offers.push(Offer {
        id: "o1".into(),
        realm_id: "r1".into(),
        storage_id: "st".into(),
        x: 0.0,
        y: 0.0,
        gives: MINING,
        gives_units: 1.0,
        wants: Good::Coins,
        wants_units: 1.0,
        times: 1.0,
        direct: None,
    });
    // No storage has it free, so scholars at work don't say they lack it.
    assert!(!wanted(&world));
}
