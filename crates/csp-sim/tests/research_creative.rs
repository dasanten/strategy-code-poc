//! Knowing a topic by hand (`docs/context/research.md`: Knowing a topic; ADR 0043; T135.3): the
//! creative action a tester uses from the Research screen.

use csp_shared::world::Topic;
use serde_json::json;

use csp_sim::creative::know_topic;
use csp_sim::invariants::check_all;
use csp_sim::research::level_of;
use csp_sim::tick::Scratch;

use crate::research::{academy_world, add, learned, pile, progress, research, run, Queue};

#[test]
fn a_known_topic_brings_what_it_needs_drops_its_progress_and_frees_the_academy() {
    let (mut world, terrain) = academy_world();
    pile(&mut world, json!({ "food": 40, "wood": 30, "stone": 30 }));
    let mut q = Queue::new(&terrain);
    add(&mut world, "s1", 6.0, 6.0);
    assert_eq!(q.send(&mut world, research("s1", Some("mining"))), "ack");
    run(&mut world, &terrain, 30);
    assert!(progress(&world, Topic::Mining).is_some());
    let piles = world.piles.clone();

    let said = know_topic(&mut world, &mut Scratch::default(), "r1", Topic::Steel).unwrap();
    assert_eq!(said, "The realm knows Steel, and the 4 topics it needs.");
    for t in [Topic::Mining, Topic::Smelting, Topic::Smithing, Topic::Arms, Topic::Steel] {
        assert_eq!(level_of(&world, "r1", t), 1, "{t:?}");
    }
    assert_eq!(progress(&world, Topic::Mining), None);
    let academy = world.buildings.iter().find(|b| b.id == "ac").unwrap();
    assert_eq!(academy.topic, None, "Mining is known: the Academy waits for another");
    // Nothing used up, nothing in the realm log, every invariant holds.
    assert_eq!(world.piles, piles);
    assert!(learned(&world).is_empty());
    assert!(check_all(&world, &terrain).is_empty());
}

#[test]
fn an_improvement_topic_goes_up_a_level_and_an_unlocking_one_is_known_once() {
    let (mut world, _) = academy_world();
    assert_eq!(
        know_topic(&mut world, &mut Scratch::default(), "r1", Topic::BuildingMethods).unwrap(),
        "The realm knows Building methods level 1."
    );
    know_topic(&mut world, &mut Scratch::default(), "r1", Topic::BuildingMethods).unwrap();
    assert_eq!(level_of(&world, "r1", Topic::BuildingMethods), 2);
    know_topic(&mut world, &mut Scratch::default(), "r1", Topic::Drill).unwrap();
    let again = know_topic(&mut world, &mut Scratch::default(), "r1", Topic::Drill).unwrap_err();
    assert_eq!(again, "The realm knows Drill already.");
    assert_eq!(
        know_topic(&mut world, &mut Scratch::default(), "nobody", Topic::Drill).unwrap_err(),
        "No such realm."
    );
}
