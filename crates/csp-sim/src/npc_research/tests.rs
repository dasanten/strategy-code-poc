//! NPC cities research (`docs/context/research.md`: NPC cities research, A daughter city, The
//! Trade Organization): the topic its planner picks, its scholars, its reserve and what a city
//! knows from another. A village left alone researching its way to the smithy is the slow run in
//! `npc_slow::research`.

use csp_shared::balance::NPC_VILLAGE;
use csp_shared::terrain::{tile_index, TerrainMap};
use csp_shared::world::{
    BuildingKind, CityJobKind, Good, ResourceKind, ResourceNode, Topic, TradeOrgCity, WorldState,
};
use indexmap::IndexMap;

use super::*;
use crate::npc_cities::found_npc_city;
use crate::npc_plan::{food_short, plan_city};
use crate::npc_slow::node_terrain;
use crate::npc_test_world::plains;
use crate::queries::names::held;
use crate::queries::npc_trade::npc_reserve;
use crate::random::Mulberry32;
use crate::research::{knows, level_of};
use crate::test_support::building;
use crate::world::create_world;
use crate::world_index::city_by_id;

/// A village alone on a Plains map, with nodes of `kinds` 30 tiles out from its home.
fn village_with(kinds: &[ResourceKind]) -> (WorldState, TerrainMap, String) {
    let mut terrain = plains(200);
    let mut world = create_world(&terrain, 1);
    let mut m = Mulberry32::new(5.0);
    let city = found_npc_city(&mut world, &terrain, &NPC_VILLAGE, 40, 40, &mut || m.next(), None);
    let home = npc_home(&world, &city).expect("a home");
    let (hx, hy) = (home.x, home.y);
    let at = [(hx + 30.0, hy), (hx, hy + 30.0), (hx + 30.0, hy + 30.0)];
    for (kind, (x, y)) in kinds.iter().zip(at) {
        world.nodes.push(ResourceNode {
            id: format!("n{x},{y}"),
            kind: *kind,
            x,
            y,
            richness: Default::default(),
            stock: None,
        });
        terrain.tiles[tile_index(terrain.size, x as i32, y as i32)] = node_terrain(*kind) as u8;
    }
    (world, terrain, city)
}

fn city(world: &WorldState, id: &str) -> City {
    city_by_id(world, id).expect("the city").clone()
}

fn learn(world: &mut WorldState, knower: &str, topic: Topic) {
    world.research.entry(knower.to_string()).or_default().known.insert(topic, 1);
}

/// A finished Academy in the city's area, next to its home; returns its id.
fn add_academy(world: &mut WorldState, city_id: &str) -> String {
    let home = npc_home(world, city_id).expect("a home").clone();
    let b = building("academy", BuildingKind::Academy, None, home.x + 4.0, home.y);
    world.buildings.push(b);
    assert!(npc_academy(world, &city(world, city_id)).is_some(), "in its area");
    "academy".into()
}

#[test]
fn a_village_short_of_spears_picks_mining_then_smelting_then_smithing() {
    use ResourceKind::{Forest, IronOre, Stone};
    let (mut world, terrain, id) = village_with(&[Forest, Stone, IronOre]);
    let size = terrain.size;
    let c = city(&world, &id);
    assert!(crate::npc_chain::short_goods(&world, &c, size, None)
        .contains(&crate::queries::npc_trade::NPC_SMITHY_WEAPON));
    assert_eq!(pick_topic(&world, &c, size), Some(Topic::Mining));
    learn(&mut world, &id, Topic::Mining);
    assert_eq!(pick_topic(&world, &c, size), Some(Topic::Smelting));
    learn(&mut world, &id, Topic::Smelting);
    assert_eq!(pick_topic(&world, &c, size), Some(Topic::Smithing));
    learn(&mut world, &id, Topic::Smithing);
    let next = pick_topic(&world, &c, size).expect("a next topic");
    assert!(!knows(&world, &id, next) || next.spec().improvement());
}

#[test]
fn a_topic_whose_goods_cannot_come_is_passed_over() {
    // No iron ore node and no trader: Smelting, which takes iron ore, never comes.
    let (mut world, terrain, id) = village_with(&[ResourceKind::Forest, ResourceKind::Stone]);
    learn(&mut world, &id, Topic::Mining);
    let c = city(&world, &id);
    let picked = pick_topic(&world, &c, terrain.size).expect("a topic");
    assert_ne!(picked, Topic::Smelting);
    assert!(level_cost(picked, 1).1.keys().all(|&g| g != Good::IronOre));
}

#[test]
fn the_trade_organization_knows_every_unlocking_topic_and_researches_nothing() {
    let (mut world, terrain, id) = village_with(&[ResourceKind::Forest]);
    world.cities.iter_mut().find(|c| c.id == id).expect("the city").trade_org =
        Some(TradeOrgCity::Post);
    for &t in Topic::ALL {
        let want = u32::from(!t.spec().improvement());
        assert_eq!(level_of(&world, &id, t), want, "{t:?}");
    }
    let c = city(&world, &id);
    assert_eq!(pick_topic(&world, &c, terrain.size), None);
    assert!(!wants_academy(&world, &c, terrain.size));
}

#[test]
fn a_city_knows_from_another_what_that_one_knew_then_at_the_higher_level() {
    let mut world = create_world(&plains(50), 1);
    learn(&mut world, "mother", Topic::Mining);
    world.research.get_mut("mother").unwrap().known.insert(Topic::Forestry, 3);
    world.research.entry("daughter".into()).or_default().known.insert(Topic::Forestry, 5);
    inherit_knowledge(&mut world, "mother", "daughter");
    let daughter = &world.research["daughter"].known;
    assert_eq!(daughter.get(&Topic::Mining), Some(&1));
    assert_eq!(daughter.get(&Topic::Forestry), Some(&5));
    // What the mother learns afterwards the daughter doesn't.
    learn(&mut world, "mother", Topic::Smelting);
    assert!(!knows(&world, "daughter", Topic::Smelting));
}

#[test]
fn its_academys_topic_is_in_its_reserve_less_what_lies_there() {
    use ResourceKind::{Forest, IronOre, Stone};
    let (mut world, _terrain, id) = village_with(&[Forest, Stone, IronOre]);
    let before = npc_reserve(&world, &city(&world, &id));
    add_academy(&mut world, &id);
    world.city_plans.entry(id.clone()).or_insert_with(empty_plan).research = Some(Topic::Mining);
    let after = npc_reserve(&world, &city(&world, &id));
    let (_, goods) = level_cost(Topic::Mining, 1);
    for (g, n) in goods {
        assert_eq!(held(&after, g) - held(&before, g), n, "{g:?}");
    }
}

#[test]
fn it_puts_no_scholar_in_its_academy_while_its_food_runs_short() {
    use ResourceKind::{Forest, IronOre, Stone};
    let (mut world, terrain, id) = village_with(&[Forest, Stone, IronOre]);
    add_academy(&mut world, &id);
    let scholars = |world: &WorldState| {
        world.city_plans[&id].jobs.values().filter(|j| j.kind == CityJobKind::Research).count()
    };
    // Its Food well above its reserve: its spare hands research.
    let s = crate::npc_test_world::storage_of(&world, &id);
    world.buildings[s].stock.get_or_insert_with(IndexMap::new).insert(Good::Food, 2000.0);
    plan_city(&mut world, &id, Some(&terrain), None, None);
    assert_eq!(world.city_plans[&id].research, Some(Topic::Mining));
    assert!(scholars(&world) > 0);
    // Its Food gone: nobody.
    world.buildings[s].stock.as_mut().unwrap().shift_remove(&Good::Food);
    assert!(food_short(&world, &city(&world, &id)));
    plan_city(&mut world, &id, Some(&terrain), None, None);
    assert_eq!(scholars(&world), 0);
}

#[test]
fn it_learns_from_a_book_it_holds_before_its_stance_and_temperament() {
    use csp_shared::world::BookOf;
    let (mut world, terrain, id) = village_with(&[ResourceKind::Forest, ResourceKind::Stone]);
    // The way to its Spears, which comes before a Book, it knows already.
    for t in [Topic::Mining, Topic::Smelting, Topic::Smithing] {
        learn(&mut world, &id, t);
    }
    let book = Good::Book(BookOf { topic: Topic::Boats, level: 1 });
    let storage = world
        .buildings
        .iter()
        .position(|b| b.kind == BuildingKind::Storage && b.city_id.as_deref() == Some(id.as_str()))
        .expect("its storage");
    world.buildings[storage].stock.get_or_insert_with(Default::default).insert(book, 1.0);
    let c = city(&world, &id);
    assert_eq!(pick_topic(&world, &c, terrain.size), Some(Topic::Boats));
    learn(&mut world, &id, Topic::Boats);
    assert_ne!(pick_topic(&world, &c, terrain.size), Some(Topic::Boats));
}

fn empty_plan() -> csp_shared::world::CityPlan {
    serde_json::from_value(serde_json::json!({ "plannedAt": 0.0, "jobs": {} })).expect("a plan")
}
