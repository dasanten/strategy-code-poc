//! The locks: every building kind and every good asks the same lookups.

use csp_shared::world::{BuildingKind, Good, Topic, WallMaterial};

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
