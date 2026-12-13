//! Two NPC cities after one free node (#1908): both pick the rock between them for a quarry
//! while it is free; the first lays out its site there, and the other finds it begun.

use csp_shared::balance::NPC_VILLAGE;
use csp_shared::terrain::{tile_index, Terrain};
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{
    Building, BuildingKind, CityProject, Good, ResourceKind, ResourceNode, WorldState,
};
use serde_json::json;

use crate::invariants::scripts::game_default_fetchers;
use crate::npc_behaviour::npc_home;
use crate::npc_cities::found_npc_city;
use crate::npc_plan::plan_city;
use crate::npc_test_world::{fill_houses, storage_of, village, Runner, Village};
use crate::queries::building::node_corner;
use crate::random::Mulberry32;

/// Where the rock lies: between the village at (20, 20) and the other at (100, 20).
const ROCK: (i32, i32) = (67, 34);

/// Those building the quarry site of `city`.
fn crew_of(world: &WorldState, city: &str) -> usize {
    world
        .residents
        .iter()
        .filter(|r| r.city_id.as_deref() == Some(city))
        .filter(|r| r.script.as_ref().and_then(|s| s.memory.get("siteId")) == Some(&json!("q")))
        .count()
}

/// The village (the near one) and another east of the rock (the far one), both short of Wood for
/// the quarry on the rock, a site begun there that is nobody's workplace yet, and the project of
/// both: the near city, the far one and that project.
fn two_cities_one_quarry() -> (Village, String, String, CityProject) {
    let mut v = village(None);
    let near = v.city.clone();
    let mut m = Mulberry32::new(11.0);
    let far =
        found_npc_city(&mut v.world, &v.terrain, &NPC_VILLAGE, 100, 20, &mut || m.next(), None);
    let far_home = npc_home(&v.world, &far).expect("a home").clone();
    let near_home = v.home.clone();
    fill_houses(&mut v.world, &near, &near_home);
    fill_houses(&mut v.world, &far, &far_home);
    let rock = ResourceNode {
        id: "rock".into(),
        kind: ResourceKind::Stone,
        x: f64::from(ROCK.0),
        y: f64::from(ROCK.1),
        richness: Default::default(),
        stock: None,
    };
    v.terrain.tiles[tile_index(v.terrain.size, ROCK.0, ROCK.1)] = Terrain::Hills as u8;
    v.world.nodes.push(rock.clone());
    let at = node_corner(&v.world, &v.terrain, &rock).expect("room for a quarry");
    // Some Wood each, less than the quarry takes: they set out with it, and fetch the rest once
    // their storages hold more.
    for city in [&near, &far] {
        let i = storage_of(&v.world, city);
        v.world.buildings[i].stock =
            Some([(Good::Food, 400.0), (Good::Wood, 5.0)].into_iter().collect());
    }
    // The quarry site on the rock.
    let site: Building = serde_json::from_value(json!({
        "id": "q", "kind": "quarry", "cityId": null, "x": at.0, "y": at.1,
        "site": { "delivered": {}, "work": 0 },
    }))
    .unwrap();
    v.world.buildings.push(site);
    let quarry = CityProject::Build {
        building: BuildingKind::Quarry,
        x: f64::from(at.0),
        y: f64::from(at.1),
        material: None,
    };
    // Both picked it while it was free.
    for city in [&near, &far] {
        plan_city(&mut v.world, city, Some(&v.terrain), None, None);
        v.world.city_plans.get_mut(city.as_str()).expect("a plan").project = Some(quarry.clone());
    }
    (v, near, far, quarry)
}

/// Stocks both storages with Wood for the quarry.
fn stock_wood(v: &mut Village, cities: [&str; 2]) {
    for city in cities {
        let i = storage_of(&v.world, city);
        v.world.buildings[i].stock.as_mut().expect("a stock").insert(Good::Wood, 400.0);
    }
}

#[test]
fn a_city_leaves_a_node_another_city_began_its_workplace_on_to_it() {
    let (mut v, near, far, quarry) = two_cities_one_quarry();
    // The near village laid it out: one of its workplaces.
    v.city_mut().workplace_ids = Some(vec!["q".into()]);
    let mut runner = Runner::new(&v.terrain);
    let mut stocked = false;
    let mut far_crew = 0;
    for _ in 0..2 * TICKS_PER_GAME_DAY as usize {
        runner.step(&mut v.world, &v.terrain);
        // Only one of those building it is away fetching its materials at once.
        assert_eq!(game_default_fetchers(&v.world, &v.terrain), []);
        far_crew = far_crew.max(crew_of(&v.world, &far));
        if !stocked && crew_of(&v.world, &near) > 0 {
            stocked = true;
            stock_wood(&mut v, [&near, &far]);
        }
        if v.world.buildings.iter().any(|b| b.id == "q" && b.site.is_none()) {
            break;
        }
    }
    // The rock is no longer free for the far village: it leaves the quarry to the near one.
    assert_eq!(far_crew, 0);
    assert_ne!(v.world.city_plans.get(far.as_str()).and_then(|p| p.project.clone()), Some(quarry));
}

#[test]
fn builders_already_at_a_node_another_city_turns_out_to_have_begun_on_go_home() {
    let (mut v, near, far, _) = two_cities_one_quarry();
    let mut runner = Runner::new(&v.terrain);
    // Both crews at it before either city counts it as its workplace.
    for _ in 0..TICKS_PER_GAME_DAY as usize {
        if crew_of(&v.world, &near) > 0 && crew_of(&v.world, &far) > 0 {
            break;
        }
        runner.step(&mut v.world, &v.terrain);
    }
    assert!(crew_of(&v.world, &far) > 0);
    // It turns out to be the near village's: the far village's builders leave it.
    v.city_mut().workplace_ids = Some(vec!["q".into()]);
    stock_wood(&mut v, [&near, &far]);
    for _ in 0..TICKS_PER_GAME_DAY as usize {
        runner.step(&mut v.world, &v.terrain);
        if crew_of(&v.world, &far) == 0 {
            break;
        }
    }
    assert_eq!(crew_of(&v.world, &far), 0);
    for _ in 0..TICKS_PER_GAME_DAY as usize {
        runner.step(&mut v.world, &v.terrain);
        assert_eq!(game_default_fetchers(&v.world, &v.terrain), []);
        assert_eq!(crew_of(&v.world, &far), 0);
    }
}
