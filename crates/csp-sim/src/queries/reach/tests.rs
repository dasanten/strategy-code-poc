//! Reach (`CONTEXT.md`: Reach) and who may watch a city (Watching).

use csp_shared::balance::{CITY_AREA_MARGIN, CITY_REACH_WALK};
use csp_shared::world::{AllianceMember, BuildingKind, ConstructionSite, WorldState};

use super::*;
use crate::test_world::{add_city, building, empty_world, realm, resident};

const SIZE: i32 = 1024;
const MARGIN: f64 = CITY_AREA_MARGIN;
const WALK: f64 = CITY_REACH_WALK;

/// City c1 of realm r1, its 3×3 town hall on (100, 100).
fn one_city() -> WorldState {
    let mut world = empty_world();
    resident(&mut world, "lead", Some("r1"), 100.0, 100.0);
    realm(&mut world, "r1", 7, "lead");
    add_city(&mut world, "c1", Some("r1"), 100.0, 100.0, None);
    world
}

fn put(world: &mut WorldState, id: &str, kind: BuildingKind, city: Option<&str>, x: f64) -> usize {
    building(world, id, kind, city, x, 100.0);
    world.buildings.len() - 1
}

fn at(world: &WorldState, x: f64) -> Option<String> {
    Reaches::of(world, SIZE).city_at(x as i32, 100).map(str::to_string)
}

fn of_building(world: &WorldState, i: usize) -> Option<String> {
    Reaches::of(world, SIZE).city_of_building(world, i).map(str::to_string)
}

fn c(id: &str) -> Option<String> {
    Some(id.to_string())
}

#[test]
fn a_farm_in_the_area_a_mine_just_beyond_it_and_a_mine_far_off() {
    let mut world = one_city();
    // The town hall covers 100 to 102, so the area ends on 102 + the margin.
    let edge = 102.0 + MARGIN;
    let farm = put(&mut world, "farm", BuildingKind::Farm, Some("c1"), 104.0);
    let near = put(&mut world, "near", BuildingKind::Mine, None, edge + WALK);
    assert_eq!(of_building(&world, farm), c("c1"));
    assert_eq!(of_building(&world, near), c("c1"));

    assert_eq!(at(&world, edge), c("c1"));
    // The near mine's grounds are in reach, the land between it and the farm's is nobody's.
    assert_eq!(at(&world, edge + WALK - MARGIN), c("c1"));
    assert_eq!(at(&world, edge + WALK - MARGIN - 1.0), None);

    world.buildings[near].x += 1.0;
    assert_eq!(of_building(&world, near), None, "a tile further is far off");
    assert_eq!(at(&world, edge + WALK + 1.0), None);
}

#[test]
fn the_grounds_of_a_near_workplace_end_a_margin_past_it() {
    let mut world = one_city();
    put(&mut world, "near", BuildingKind::Mine, None, 140.0);
    // A mine is 2 tiles wide: 140 and 141.
    for (x, want) in [(136.0, c("c1")), (135.0, None), (145.0, c("c1")), (146.0, None)] {
        assert_eq!(at(&world, x), want, "tile {x}");
    }
}

#[test]
fn a_citys_own_residents_are_in_its_reach_on_their_walk_to_work_and_strangers_are_not() {
    let mut world = one_city();
    put(&mut world, "near", BuildingKind::Mine, None, 160.0);
    let reaches = Reaches::of(&world, SIZE);
    assert_eq!(reaches.city_of(Some("c1"), 130.0, 100.0), Some("c1"));
    assert_eq!(reaches.city_of(Some("c2"), 130.0, 100.0), None);
    assert_eq!(reaches.city_of(None, 130.0, 100.0), None);
    // In the city or at its mine, anyone is.
    assert_eq!(reaches.city_of(None, 101.0, 101.0), Some("c1"));
    assert_eq!(reaches.city_of(Some("c2"), 160.0, 100.0), Some("c1"));
    // Further than a short walk, its own are travellers too.
    let beyond = 102.0 + MARGIN + WALK + 1.0;
    assert_eq!(reaches.city_of(Some("c1"), beyond - 1.0, 100.0), Some("c1"));
    assert_eq!(reaches.city_of(Some("c1"), beyond, 100.0), None);
}

#[test]
fn only_a_finished_workplace_counts_and_a_storage_or_road_beyond_the_area_never() {
    let mut world = one_city();
    let site = put(&mut world, "site", BuildingKind::Mine, None, 130.0);
    world.buildings[site].site =
        Some(ConstructionSite { delivered: Default::default(), work: 0.0 });
    let ruin = put(&mut world, "ruin", BuildingKind::Mine, None, 136.0);
    world.buildings[ruin].ruined_at = Some(0.0);
    let outpost = put(&mut world, "outpost", BuildingKind::Storage, None, 150.0);
    let road = put(&mut world, "road", BuildingKind::Road, None, 120.0);
    let stable = put(&mut world, "stable", BuildingKind::Stable, Some("c1"), 160.0);
    for i in [site, ruin, outpost, road] {
        assert_eq!(of_building(&world, i), None, "{}", world.buildings[i].id);
    }
    assert_eq!(of_building(&world, stable), c("c1"));
    // In the area they are in reach, whoever's and whatever they are.
    let street = put(&mut world, "street", BuildingKind::Road, None, 104.0);
    assert_eq!(of_building(&world, street), c("c1"));
}

#[test]
fn a_tile_and_a_workplace_go_to_the_nearer_city_then_the_older() {
    let mut world = one_city();
    add_city(&mut world, "c2", None, 180.0, 100.0, None);
    // A mine is 2 wide: on 140 it is 38 from c1's hall (102) and 39 from c2's (180).
    let mine = put(&mut world, "mine", BuildingKind::Mine, None, 140.0);
    assert_eq!(of_building(&world, mine), c("c1"));
    world.buildings[mine].x = 141.0;
    assert_eq!(of_building(&world, mine), c("c2"));
    // A training ground is 3 wide: 38 from either, so the older city's.
    world.buildings[mine].x = 140.0;
    world.buildings[mine].kind = BuildingKind::TrainingGround;
    assert_eq!(of_building(&world, mine), c("c1"));
    assert_eq!(at(&world, 141.0), c("c1"));
    // Two areas that overlap: each tile goes to the nearer hall, the middle one to the older.
    let mut world = one_city();
    add_city(&mut world, "c0", None, 108.0, 100.0, None);
    for (x, want) in [(104.0, "c1"), (105.0, "c0"), (106.0, "c0")] {
        assert_eq!(at(&world, x), c(want), "tile {x}");
    }
}

#[test]
fn a_workplace_on_a_citys_books_is_that_citys_or_nobodys() {
    let mut world = one_city();
    add_city(&mut world, "c2", None, 220.0, 100.0, None);
    let mine = put(&mut world, "mine", BuildingKind::Mine, None, 120.0);
    assert_eq!(of_building(&world, mine), c("c1"));
    world.cities[1].workplace_ids = Some(vec!["mine".into()]);
    assert_eq!(of_building(&world, mine), c("c2"));
    // Out of a short walk of the city whose books it is on.
    world.buildings[mine].x = 108.0;
    assert_eq!(of_building(&world, mine), None);
}

#[test]
fn reaches_hold_across_the_joins_of_the_map() {
    let mut world = empty_world();
    add_city(&mut world, "c1", None, 1.0, 100.0, None);
    let mine = put(&mut world, "mine", BuildingKind::Mine, None, 1000.0);
    assert_eq!(of_building(&world, mine), c("c1"));
    assert_eq!(at(&world, 1022.0), c("c1"));
    assert_eq!(at(&world, 1015.0), None);
}

/// The index against the rule as it reads, tile by tile, on two cities grown into each other.
#[test]
fn the_index_answers_as_looking_at_every_building_does() {
    let size = 256;
    let mut world = empty_world();
    add_city(&mut world, "c5", None, 60.0, 60.0, None);
    add_city(&mut world, "c2", None, 75.0, 66.0, None);
    building(&mut world, "h1", BuildingKind::House, Some("c5"), 250.0, 60.0);
    building(&mut world, "w1", BuildingKind::Wall, Some("c2"), 90.0, 70.0);
    building(&mut world, "m1", BuildingKind::Mine, None, 120.0, 63.0);
    building(&mut world, "m2", BuildingKind::Quarry, None, 124.0, 70.0);
    building(&mut world, "m3", BuildingKind::LumberCamp, None, 200.0, 40.0);
    let reaches = Reaches::of(&world, size);
    let near = |b: &Building, x: i32, y: i32| {
        let (gx, gy) = csp_shared::footprint::gap_to(placed(b), (x, y), size);
        (gx <= CITY_AREA_MARGIN as i32 && gy <= CITY_AREA_MARGIN as i32).then_some(gx.max(gy))
    };
    for y in 0..size {
        for x in 0..size {
            let nearest = |area: bool| {
                (0..world.buildings.len())
                    .filter(|&i| is_city_building(&world.buildings[i]) == area)
                    .filter_map(|i| {
                        let city = reaches.city_of_building(&world, i)?;
                        Some((near(&world.buildings[i], x, y)?, id_number(city) as i32, city))
                    })
                    .min()
                    .map(|n| n.2)
            };
            assert_eq!(reaches.city_at(x, y), nearest(true).or_else(|| nearest(false)), "{x},{y}");
        }
    }
}

#[test]
fn a_player_watches_their_own_and_allied_cities_always_and_others_in_sight_only() {
    let mut world = one_city();
    for (id, user) in [("r2", 8), ("r3", 9)] {
        resident(&mut world, &format!("lead-{id}"), Some(id), 500.0, 500.0);
        realm(&mut world, id, user, &format!("lead-{id}"));
    }
    add_city(&mut world, "ally", Some("r2"), 300.0, 300.0, None);
    add_city(&mut world, "other", Some("r3"), 400.0, 400.0, None);
    add_city(&mut world, "village", None, 600.0, 600.0, None);
    add_city(&mut world, "friends", None, 700.0, 700.0, None);
    let member = |id: &str| -> AllianceMember {
        serde_json::from_value(serde_json::json!({ "realmId": id, "joinedAt": 0 })).unwrap()
    };
    world.alliances.push(
        serde_json::from_value(serde_json::json!({
            "id": "a1", "name": "Pact", "leaderId": "r1", "members": [], "invites": [],
            "army": []
        }))
        .unwrap(),
    );
    world.alliances[0].members = ["r1", "r2", "friends"].map(member).to_vec();
    for (city, allowed) in
        [("c1", true), ("ally", true), ("friends", true), ("other", false), ("village", false)]
    {
        let problem = watch_problem(&world, "r1", city, || false);
        assert_eq!(problem.is_none(), allowed, "{city}: {problem:?}");
        let mut asked = false;
        let seen = || {
            asked = true;
            true
        };
        assert_eq!(watch_problem(&world, "r1", city, seen), None, "{city} in sight");
        assert_eq!(asked, !allowed, "{city}: sight is worked out only where it decides");
    }
    assert_eq!(watch_problem(&world, "r1", "no city", || false), Some(NOT_IN_SIGHT));
}

#[test]
fn the_reaches_follow_single_changes_as_if_worked_out_anew() {
    let mut world = one_city();
    add_city(&mut world, "c2", None, 190.0, 100.0, None);
    let mut kept = Reaches::of(&world, SIZE);
    let followed = std::cell::Cell::new(0);
    let mut same = |world: &WorldState, what: &str| {
        if !kept.follow(world) {
            kept = Reaches::of(world, SIZE);
        } else {
            followed.set(followed.get() + 1);
        }
        let fresh = Reaches::of(world, SIZE);
        for x in (0..400).step_by(3) {
            for y in [90, 100, 113] {
                assert_eq!(kept.city_at(x, y), fresh.city_at(x, y), "{what}: {x} {y}");
                let (mut a, mut b) = (kept.cities_near(x, y), fresh.cities_near(x, y));
                a.sort_unstable();
                b.sort_unstable();
                assert_eq!(a, b, "{what}: {x} {y}");
            }
        }
        for i in 0..world.buildings.len() {
            let city = kept.city_of_building(world, i);
            assert_eq!(city, fresh.city_of_building(world, i), "{what}: building {i}");
        }
    };
    // A mine between both cities goes to the one that grows towards it, and back.
    put(&mut world, "mine", BuildingKind::Mine, None, 146.0);
    same(&world, "a mine");
    let house = put(&mut world, "house", BuildingKind::House, Some("c2"), 150.0);
    same(&world, "a house beside it");
    put(&mut world, "house2", BuildingKind::House, Some("c1"), 120.0);
    world.buildings.remove(house);
    same(&world, "one house for another");
    world.buildings.last_mut().expect("the house").city_id = Some("c2".into());
    same(&world, "the house to the other city");
    world.cities[0].workplace_ids = Some(vec!["mine".into()]);
    same(&world, "the mine on a city's books");
    assert_eq!(followed.get(), 5);
    world.buildings.retain(|b| b.city_id.as_deref() != Some("c2"));
    same(&world, "a city without buildings");
    assert_eq!(followed.get(), 5, "a city gone is worked out anew");
}
