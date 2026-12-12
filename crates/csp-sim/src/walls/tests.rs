//! Walls and gates as the path searches see them.

use super::*;

/// A row of three tiles on a 9-wide map: inside (0), own wall (1), outside (2).
fn ring() -> WallMap {
    let mut tiles = FxHashMap::default();
    tiles.insert(
        1,
        WallTile { realm_id: Some("r1".into()), realms: vec!["r1".into()], ..WallTile::wall() },
    );
    WallMap { size: 9, tiles, inside: FxHashSet::from_iter([0]) }
}

#[test]
fn only_the_realm_gets_up_and_down_only_to_the_side_it_came_from() {
    let walls = ring();
    let (r1, inside, outside) = (Some("r1"), Some(UpSide::Inside), Some(UpSide::Outside));
    // Nobody walks onto a wall on the ground.
    assert!(!may_step(&walls, r1, 1));
    // Its realm gets up from either side, keeping the side; nobody else does.
    assert!(may_move(&walls, r1, 0, None, 1, inside, false));
    assert!(may_move(&walls, r1, 2, None, 1, outside, false));
    assert!(!may_move(&walls, r1, 2, None, 1, inside, false));
    assert!(!may_move(&walls, Some("r2"), 0, None, 1, inside, false));
    // Down only to the side they came up from, unless stranded.
    assert!(may_move(&walls, r1, 1, inside, 0, None, false));
    assert!(!may_move(&walls, r1, 1, inside, 2, None, false));
    assert!(may_move(&walls, r1, 1, outside, 2, None, false));
    assert!(!may_move(&walls, r1, 1, outside, 0, None, false));
    assert!(may_move(&walls, r1, 1, inside, 2, None, true));
}

#[test]
fn the_walk_goes_over_a_gate_and_nobody_gets_up_from_under_it() {
    let mut walls = ring();
    walls.tiles.insert(10, WallTile { realms: vec!["r1".into()], ..WallTile::gate(false) });
    let (r1, inside) = (Some("r1"), Some(UpSide::Inside));
    assert!(may_move(&walls, r1, 1, inside, 10, inside, false));
    assert!(may_move(&walls, r1, 10, inside, 1, inside, false));
    assert!(may_step(&walls, Some("r2"), 10));
    assert!(!may_move(&walls, r1, 10, None, 1, inside, false));
    assert!(!may_move(&walls, r1, 1, inside, 10, None, false));
    // Onto a wall they are up; across gates as they were, unless a wall follows.
    assert_eq!(up_after(&walls, 0, None, [1].into_iter()), inside);
    assert_eq!(up_after(&walls, 0, None, [10, 19].into_iter()), None);
    assert_eq!(up_after(&walls, 1, inside, [10, 19].into_iter()), inside);
    assert_eq!(up_after(&walls, 1, inside, [0].into_iter()), None);
    assert_eq!(up_after(&walls, 11, None, [10, 1].into_iter()), Some(UpSide::Outside));
}

#[test]
fn a_closed_gate_lets_only_its_side_through() {
    let mut walls = WallMap { size: 9, ..WallMap::default() };
    walls.tiles.insert(
        1,
        WallTile { realms: vec!["r1".into()], shut_to: vec!["r3".into()], ..WallTile::gate(true) },
    );
    assert!(may_step(&walls, Some("r1"), 1));
    assert!(!may_step(&walls, Some("r2"), 1));
    assert!(!may_step(&walls, None, 1));
    walls.tiles.get_mut(&1).unwrap().closed = false;
    assert!(may_step(&walls, Some("r2"), 1));
    assert!(!may_step(&walls, Some("r3"), 1));
}

#[test]
fn stranded_on_a_foreign_wall_or_one_with_no_way_down() {
    let walls = ring();
    let (inside, outside) = (UpSide::Inside, UpSide::Outside);
    assert!(stranded_on_wall(&walls, Some("r2"), 1, inside));
    assert!(!stranded_on_wall(&walls, Some("r1"), 1, inside));
    assert!(!stranded_on_wall(&walls, Some("r1"), 1, outside));
    assert!(!stranded_on_wall(&walls, Some("r2"), 2, inside));
    let mut cut_off = ring();
    cut_off.inside.clear();
    assert!(stranded_on_wall(&cut_off, Some("r1"), 1, inside));
    assert!(!stranded_on_wall(&cut_off, Some("r1"), 1, outside));
}

/// A world with realm r1's city c1 and a wall and a gate of it, on plains.
fn walled() -> WorldState {
    let terrain =
        TerrainMap { size: 32, tiles: vec![csp_shared::terrain::Terrain::Plains as u8; 32 * 32] };
    let mut world = crate::world::create_world(&terrain, 1);
    let json = serde_json::json!({
        "realms": [{"id": "r1", "userId": 1, "leaderId": "a1"}],
        "cities": [{"id": "c1", "name": "Ashford", "realmId": "r1", "townHallId": "c1-hall", "occupation": null}],
        "buildings": [
            {"id": "c1-hall", "kind": "townHall", "cityId": "c1", "x": 8, "y": 8},
            {"id": "w1", "kind": "wall", "cityId": "c1", "x": 5, "y": 5},
            {"id": "g1", "kind": "gate", "cityId": "c1", "x": 6, "y": 5}
        ]
    });
    world.realms = serde_json::from_value(json["realms"].clone()).expect("realms");
    world.cities = serde_json::from_value(json["cities"].clone()).expect("cities");
    world.buildings = serde_json::from_value(json["buildings"].clone()).expect("buildings");
    world
}

#[test]
fn the_walls_fingerprint_changes_with_the_walls_and_stays_otherwise() {
    let mut world = walled();
    let fingerprint = walls_fingerprint(&world);
    let key = walls_key(&world);
    // What the wall map is not built from leaves it as it was.
    world.tick += 100;
    let mut road: Building = serde_json::from_value(serde_json::json!(
        {"id": "rd1", "kind": "road", "cityId": "c1", "x": 9, "y": 9}
    ))
    .expect("a road");
    world.buildings.push(road.clone());
    assert_eq!(walls_fingerprint(&world), fingerprint);
    assert_eq!(walls_key(&world), key);
    // A wall added, a gate closed, a city changing hands, an alliance: each changes it, as it
    // changes `walls_key`.
    let mut seen = vec![fingerprint];
    let changed = |world: &WorldState, seen: &mut Vec<u64>| {
        let f = walls_fingerprint(world);
        assert!(!seen.contains(&f), "the fingerprint changed");
        assert_ne!(walls_key(world), key);
        seen.push(f);
    };
    road.id = "w2".into();
    road.kind = BuildingKind::Wall;
    world.buildings.push(road);
    changed(&world, &mut seen);
    world.buildings.iter_mut().find(|b| b.id == "g1").expect("the gate").closed = Some(true);
    changed(&world, &mut seen);
    world.cities[0].realm_id = None;
    changed(&world, &mut seen);
    world.alliances.push(
        serde_json::from_value(serde_json::json!({"id": "al1", "name": "North", "leaderId": "r1",
            "members": [{"realmId": "r1", "joinedAt": 0, "leaving": null}], "invites": [], "army": []}))
        .expect("an alliance"),
    );
    changed(&world, &mut seen);
    // Back as it was, it is the same again.
    world.alliances.clear();
    world.cities[0].realm_id = Some("r1".into());
    world.buildings.iter_mut().find(|b| b.id == "g1").expect("the gate").closed = None;
    world.buildings.retain(|b| b.id != "w2");
    assert_eq!(walls_fingerprint(&world), fingerprint);
}

/// Times `walls_key` against `walls_fingerprint` on a city ringed by walls, as near the HQ.
#[test]
#[ignore = "a timing to read, not a check"]
fn the_walls_fingerprint_is_cheaper_than_the_key() {
    let mut world = walled();
    for i in 0..2000 {
        let wall = serde_json::json!({"id": format!("ring{i}"), "kind": "wall", "cityId": "c1", "x": i % 32, "y": i / 32});
        world.buildings.push(serde_json::from_value(wall).expect("a wall"));
    }
    let time = |f: &dyn Fn()| {
        let from = std::time::Instant::now();
        for _ in 0..200 {
            f();
        }
        from.elapsed().as_secs_f64() * 1000.0 / 200.0
    };
    let key = time(&|| drop(std::hint::black_box(walls_key(&world))));
    let fingerprint = time(&|| {
        std::hint::black_box(walls_fingerprint(&world));
    });
    println!("walls_key {key:.3} ms, walls_fingerprint {fingerprint:.3} ms a call, 2000 walls");
}

/// A ring of wall shuts in what lies inside it, on a map big enough to have an outside; with a
/// gap in it, nothing (#1878).
#[test]
fn walled_in_holds_inside_a_whole_ring_only() {
    let mut world = walled();
    let mut tiles: Vec<(i32, i32)> = Vec::new();
    for i in 10..=20 {
        for t in [(i, 10), (i, 20), (10, i), (20, i)] {
            if !tiles.contains(&t) {
                tiles.push(t);
            }
        }
    }
    world.buildings = tiles
        .iter()
        .map(|(x, y)| {
            let id = format!("w{x}-{y}");
            let b = serde_json::json!({ "id": id, "kind": "wall", "cityId": "c1", "x": x, "y": y });
            serde_json::from_value(b).expect("a wall")
        })
        .collect();
    let size = 1000;
    assert!(walled_in(&world, size, |_| true, (15, 15)));
    assert!(!walled_in(&world, size, |_| true, (25, 15)));
    world.buildings.retain(|b| b.id != "w20-15");
    assert!(!walled_in(&world, size, |_| true, (15, 15)));
}
