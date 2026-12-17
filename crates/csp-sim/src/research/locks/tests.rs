//! The locks: every building kind and every good asks the same lookups.

use csp_shared::world::{BuildingKind, Good, OrderRequest, Topic, WallMaterial};

use super::*;
use crate::test_world::{building, empty_world, realm, resident};

/// Realm r1 with its Leader a1, who knows the topics given.
fn knowing(topics: &[Topic]) -> WorldState {
    let mut world = empty_world();
    realm(&mut world, "r1", 7, "a1");
    resident(&mut world, "a1", Some("r1"), 10.0, 10.0);
    let known = &mut world.research.entry("r1".into()).or_default().known;
    for &t in topics {
        known.insert(t, 1);
    }
    world
}

#[test]
fn the_starting_set_needs_no_topic_and_the_rest_its_own() {
    let starting = [
        BuildingKind::TownHall,
        BuildingKind::House,
        BuildingKind::Storage,
        BuildingKind::Farm,
        BuildingKind::LumberCamp,
        BuildingKind::Quarry,
        BuildingKind::Wall,
        BuildingKind::Gate,
        BuildingKind::Road,
        BuildingKind::Stable,
        BuildingKind::Carriage,
        BuildingKind::Academy,
    ];
    for &kind in BuildingKind::ALL {
        let topic = topic_to_build(kind, false);
        assert_eq!(topic.is_none(), starting.contains(&kind) || kind == BuildingKind::Warehouse);
    }
    assert_eq!(topic_to_build(BuildingKind::Wall, true), Some(Topic::Masonry));
    assert_eq!(topic_to_build(BuildingKind::Gate, true), Some(Topic::Masonry));
    assert_eq!(topic_to_build(BuildingKind::Tower, false), Some(Topic::Towers));
    assert_eq!(topic_to_build(BuildingKind::Mine, false), Some(Topic::Mining));
    for good in [Good::Food, Good::Wood, Good::Stone] {
        assert_eq!(topic_to_make(good), None, "{good:?}");
    }
    assert_eq!(topic_to_make(Good::Spear), Some(Topic::Smithing));
    assert_eq!(topic_to_make(Good::SteelSword), Some(Topic::Steel));
}

#[test]
fn no_building_kind_is_begun_without_its_topic_and_every_one_with_it() {
    let world = knowing(&[]);
    let all = knowing(Topic::ALL);
    for &kind in BuildingKind::ALL {
        for material in [None, Some(WallMaterial::Stone)] {
            let lock = build_lock(&world, Some("r1"), kind, material);
            let stone = material == Some(WallMaterial::Stone);
            match topic_to_build(kind, stone) {
                Some(t) => assert_eq!(lock, Some(format!("it needs {} first", t.spec().label))),
                None => assert_eq!(lock, None),
            }
            assert_eq!(build_lock(&all, Some("r1"), kind, material), None);
        }
    }
    assert!(build_lock(&world, None, BuildingKind::Smithy, None).is_some());
}

#[test]
fn a_taken_over_workplace_makes_what_its_kind_is_for_and_no_more() {
    let mut world = knowing(&[]);
    building(&mut world, "s1", BuildingKind::Smithy, None, 12.0, 12.0);
    let smithy = world.buildings[0].clone();
    assert!(taken_over(&world, Some("r1"), &smithy));
    assert!(may_make(&world, Some("r1"), &smithy, Good::Spear));
    assert!(may_make(&world, Some("r1"), &smithy, Good::Tools));
    assert!(!may_make(&world, Some("r1"), &smithy, Good::Sword));
    assert!(!can_make(&world, "r1", Good::Spear));
    let world = knowing(&[Topic::Mining, Topic::Smelting, Topic::Smithing]);
    assert!(!taken_over(&world, Some("r1"), &smithy));
    assert!(may_make(&world, Some("r1"), &smithy, Good::Spear));
    assert!(!may_make(&world, Some("r1"), &smithy, Good::Sword));
    assert!(can_make(&world, "r1", Good::Iron));
}

/// A Game of realm r1 (Player 7), its Leader a1 on (10, 10) of plains, knowing `topics`.
fn game_knowing(topics: &[Topic]) -> crate::game_test_world::Game {
    let mut world = knowing(topics);
    let a1 = crate::test_world::live_mut(&mut world, "a1");
    a1.carried.clear();
    let s = &mut a1.stats;
    for stat in [&mut s.strength, &mut s.endurance, &mut s.agility, &mut s.intellect] {
        stat.base = 10.0;
    }
    crate::game_test_world::Game::new(world, crate::test_support::plains(40))
}

/// Every building kind, through the game's order queue (scripts, queues and every UI path send
/// the same build order), is refused without its topic, naming it, and never for one with it.
#[test]
fn no_path_begins_a_locked_building() {
    use crate::queries::building::BUILDABLE;
    use crate::queries::names::kind_name;
    for &kind in BUILDABLE {
        for stone in [false, true] {
            if stone
                && !matches!(kind, BuildingKind::Wall | BuildingKind::Gate | BuildingKind::Tower)
            {
                continue;
            }
            let mut order = serde_json::json!({
                "kind": "build", "residentId": "a1", "building": kind_name(kind),
            });
            if stone {
                order["material"] = serde_json::json!("stone");
            }
            let answer = game_knowing(&[]).order(7, order.clone());
            let topic = topic_to_build(kind, stone);
            let lock = topic.map(|t| format!("it needs {} first", t.spec().label));
            match &lock {
                Some(lock) => assert_eq!(&answer, lock, "{kind:?} stone {stone}"),
                None => assert!(!answer.starts_with("it needs"), "{kind:?}: {answer}"),
            }
            let with = game_knowing(Topic::ALL).order(7, order);
            assert!(!with.starts_with("it needs"), "{kind:?} stone {stone}: {with}");
        }
    }
}

/// A build order given before its topic was checked (a queue, a line) lays out no site.
#[test]
fn laying_out_a_locked_building_ends_the_order() {
    let mut game = game_knowing(&[]);
    crate::building::apply_build(
        &mut game.world,
        &OrderRequest {
            kind: "build".into(),
            fields: serde_json::json!({ "residentId": "a1", "building": "smithy" })
                .as_object()
                .cloned()
                .unwrap_or_default(),
        },
    );
    game.run(3);
    assert!(game.world.buildings.iter().all(|b| b.kind != BuildingKind::Smithy));
}

/// Every recipe of every workplace: a realm that knows the topic of the workplace (it built it)
/// but not that of the good can't make it, and the refusal names it.
#[test]
fn no_path_makes_a_locked_good() {
    use crate::queries::building::{recipe_good, recipes_of};
    use crate::queries::names::good_of;
    for &kind in BuildingKind::ALL {
        let Some(own) = topic_to_build(kind, false) else { continue };
        for recipe in recipes_of(kind) {
            let good = good_of(recipe_good(recipe)).expect("a good");
            let topics = with_needs(own);
            let mut game = game_knowing(&topics);
            building(&mut game.world, "w1", kind, None, 10.0, 10.0);
            let order = serde_json::json!({
                "kind": "workAt", "residentId": "a1", "makes": recipe_good(recipe),
            });
            let answer = game.order(7, order);
            let needed = topic_to_make(good).filter(|t| !topics.contains(t));
            match needed {
                Some(t) => {
                    assert_eq!(answer, format!("it needs {} first", t.spec().label), "{good:?}")
                }
                None => assert!(!answer.starts_with("it needs"), "{kind:?} {good:?}: {answer}"),
            }
        }
    }
}

/// A captured smelter works on for a realm that doesn't know Smelting (`docs/context/
/// research.md`: Use, not build), and it can't begin a second.
#[test]
fn a_captured_smelter_works_on_and_a_second_cant_be_begun() {
    let mut game = game_knowing(&[]);
    building(&mut game.world, "s1", BuildingKind::Smelter, None, 10.0, 10.0);
    crate::test_world::live_mut(&mut game.world, "a1").carried =
        csp_shared::world::Stock::from([(Good::IronOre, 10.0)]);
    let work = serde_json::json!({ "kind": "workAt", "residentId": "a1", "makes": "iron" });
    assert_eq!(game.order(7, work), "ack");
    game.run(600);
    let pile = crate::queries::goods::pile_at(&game.world, 10.0, 10.0);
    let iron = pile.map_or(0.0, |p| crate::queries::names::held(&p.goods, Good::Iron));
    assert!(iron > 0.0, "the captured smelter made no Iron");
    let build = serde_json::json!({ "kind": "build", "residentId": "a1", "building": "smelter" });
    crate::test_world::live_mut(&mut game.world, "a1").order = None;
    crate::test_world::live_mut(&mut game.world, "a1").x = 20.0;
    assert_eq!(game.order(7, build), "it needs Smelting first");
}

/// A topic and every topic it needs, all the way down.
fn with_needs(topic: Topic) -> Vec<Topic> {
    let mut all = vec![topic];
    let mut i = 0;
    while i < all.len() {
        for &n in all[i].spec().needs {
            if !all.contains(&n) {
                all.push(n);
            }
        }
        i += 1;
    }
    all
}
