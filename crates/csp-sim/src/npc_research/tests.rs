//! NPC cities research (`docs/context/research.md`: NPC cities research, A daughter city, The
//! Trade Organization): the topic its planner picks, its scholars, its reserve and what a city
//! knows from another. A village left alone researching its way to the smithy is the slow run in
//! `npc_slow::research`.

use csp_shared::balance::NPC_VILLAGE;
use csp_shared::terrain::{tile_index, TerrainMap};
use csp_shared::world::{
    BuildingKind, CityJob, CityJobKind, Good, ResourceKind, ResourceNode, Topic, TradeOrgCity,
    WorldState,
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
fn a_city_drops_its_progress_on_a_level_it_knows_from_another() {
    let mut world = create_world(&plains(50), 1);
    learn(&mut world, "realm", Topic::Mining);
    world.research.get_mut("realm").unwrap().known.insert(Topic::Forestry, 2);
    let begun = csp_shared::world::TopicProgress { work: 5.0, ..Default::default() };
    let city = world.research.entry("city".into()).or_default();
    for t in [Topic::Mining, Topic::Forestry, Topic::Masonry] {
        city.progress.insert(t, begun.clone());
    }
    inherit_knowledge(&mut world, "realm", "city");
    // What it had begun of a topic the realm didn't know goes on.
    let left: Vec<Topic> = world.research["city"].progress.keys().copied().collect();
    assert_eq!(left, vec![Topic::Masonry]);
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

/// A village of `grown` grown residents, all at its farm, with a finished Academy researching
/// Mining (T135.12: one scholar in five).
fn scholar_village(grown: usize) -> (WorldState, String) {
    use ResourceKind::{Forest, IronOre, Stone};
    let (mut world, _terrain, id) = village_with(&[Forest, Stone, IronOre]);
    add_academy(&mut world, &id);
    world.city_plans.entry(id.clone()).or_insert_with(empty_plan).research = Some(Topic::Mining);
    let living = crate::queries::city::living_in(&world, &id);
    for n in living.len()..grown {
        let mut r = world.residents[living[0]].clone();
        r.id = format!("x{n}");
        world.residents.push(r);
    }
    let tick = world.tick as f64;
    let grown_now = crate::queries::city::city_residents(&world, &id)
        .iter()
        .filter(|r| crate::queries::residents::can_work(r.born_at, tick))
        .count();
    assert_eq!(grown_now, grown, "its grown residents");
    (world, id)
}

/// Its Food `past` its reserve (below it when negative), all in its storage.
fn food_past_reserve(world: &mut WorldState, id: &str, past: f64) {
    use crate::queries::npc_trade::npc_city_stock;
    let c = city(world, id);
    let target = held(&npc_reserve(world, &c), Good::Food) + past;
    let now = held(&npc_city_stock(world, &c), Good::Food);
    let s = crate::npc_test_world::storage_of(world, id);
    let stock = world.buildings[s].stock.get_or_insert_with(IndexMap::new);
    let had = stock.get(&Good::Food).copied().unwrap_or(0.0);
    stock.insert(Good::Food, had + target - now);
    assert!((held(&npc_city_stock(world, &c), Good::Food) - target).abs() < 1e-6);
}

fn job(kind: CityJobKind, at: Option<&str>) -> CityJob {
    CityJob {
        kind,
        building_id: at.map(str::to_string),
        target_id: None,
        stable_id: None,
        ground_id: None,
        subject: None,
    }
}

/// Every grown resident at its farm; returns their places in `world.residents`.
fn all_farming(world: &WorldState, id: &str) -> (Vec<usize>, Jobs) {
    let farm = world
        .buildings
        .iter()
        .find(|b| b.kind == BuildingKind::Farm && b.city_id.as_deref() == Some(id))
        .expect("its farm")
        .id
        .clone();
    let living = crate::queries::city::living_in(world, id);
    let jobs = living
        .iter()
        .map(|&i| (world.residents[i].id.clone(), job(CityJobKind::Farm, Some(&farm))))
        .collect();
    (living, jobs)
}

fn plan(world: &WorldState, id: &str, spare: &[usize], jobs: &mut Jobs, old: &Jobs) -> Vec<usize> {
    plan_scholars(world, &city(world, id), spare, jobs, old, false)
}

#[test]
fn well_above_its_reserve_one_in_five_of_its_grown_residents_research() {
    for (grown, scholars) in [(15, 3), (9, 1), (10, 2)] {
        let (mut world, id) = scholar_village(grown);
        food_past_reserve(&mut world, &id, 500.0);
        let (living, mut jobs) = all_farming(&world, &id);
        // Its farmers past those that feed it are its spare hands, at the farm for surplus Food.
        let spare = &living[..6.min(grown)];
        let picked = plan(&world, &id, spare, &mut jobs, &Jobs::new());
        assert_eq!(picked.len(), scholars, "{grown} grown");
        assert!(picked.iter().all(|i| spare.contains(i)));
        let research = jobs.values().filter(|j| j.kind == CityJobKind::Research).count();
        assert_eq!(research, scholars);
    }
}

#[test]
fn no_more_scholars_than_its_academy_has_room_for() {
    let (mut world, id) = scholar_village(40);
    food_past_reserve(&mut world, &id, 2000.0);
    let (living, mut jobs) = all_farming(&world, &id);
    let picked = plan(&world, &id, &living[..12], &mut jobs, &Jobs::new());
    assert_eq!(picked.len(), ACADEMY_MAX_SCHOLARS as usize);
}

#[test]
fn spare_hands_first_then_farmers_past_its_feeders_and_no_other_workers() {
    let (mut world, id) = scholar_village(25);
    let home = npc_home(&world, &id).expect("a home").clone();
    let camp = building("camp", BuildingKind::LumberCamp, None, home.x + 30.0, home.y);
    let quarry = building("quarry", BuildingKind::Quarry, None, home.x, home.y + 30.0);
    world.buildings.extend([camp, quarry]);
    let c = city(&world, &id);
    let reserve = npc_reserve(&world, &c);
    let s = crate::npc_test_world::storage_of(&world, &id);
    let stock = world.buildings[s].stock.get_or_insert_with(IndexMap::new);
    stock.insert(Good::Wood, held(&reserve, Good::Wood) + 100.0);
    stock.insert(Good::Stone, held(&reserve, Good::Stone) + 10.0);
    food_past_reserve(&mut world, &id, 500.0);
    let (living, mut jobs) = all_farming(&world, &id);
    let r = |i: usize| world.residents[living[i]].id.clone();
    // Two at the quarry, two at the lumber camp, two farming for surplus Food, one idle.
    for (i, j) in [
        (0, job(CityJobKind::Work, Some("quarry"))),
        (1, job(CityJobKind::Work, Some("quarry"))),
        (2, job(CityJobKind::Work, Some("camp"))),
        (3, job(CityJobKind::Work, Some("camp"))),
        (6, job(CityJobKind::Idle, None)),
    ] {
        jobs.insert(r(i), j);
    }
    let spare: Vec<usize> = (0..7).map(|i| living[i]).collect();
    let picked = plan(&world, &id, &spare, &mut jobs, &Jobs::new());
    // The idle one and, of those at surplus work, half less those taken: one at the lumber camp
    // (it holds most Wood past its reserve). Then, toward five, its two farmers, and no more:
    // nobody else working for a good is taken for one in five.
    let want = [living[6], living[2], living[4], living[5]];
    assert_eq!(picked, want);
}

#[test]
fn they_stop_at_once_below_its_reserve_and_stay_while_just_above_it() {
    let (mut world, id) = scholar_village(15);
    let (living, farming) = all_farming(&world, &id);
    let spare = &living[..6];
    let scholars = |jobs: &Jobs| jobs.values().filter(|j| j.kind == CityJobKind::Research).count();
    // Well above: three of its farmers research.
    food_past_reserve(&mut world, &id, 500.0);
    let mut jobs = farming.clone();
    plan(&world, &id, spare, &mut jobs, &Jobs::new());
    assert_eq!(scholars(&jobs), 3);
    let old = jobs;
    // Just above its reserve: they stay, back from the farm where the pass put them first.
    food_past_reserve(&mut world, &id, 1.0);
    let mut jobs = farming.clone();
    plan(&world, &id, spare, &mut jobs, &old);
    assert_eq!(scholars(&jobs), 3);
    // Below it: they stop at once.
    food_past_reserve(&mut world, &id, -1.0);
    let mut jobs = farming.clone();
    assert!(plan(&world, &id, spare, &mut jobs, &old).is_empty());
    assert_eq!(scholars(&jobs), 0);
    // Just above it again with none researching: no new one until it is well above.
    food_past_reserve(&mut world, &id, 1.0);
    let mut jobs = farming.clone();
    assert!(plan(&world, &id, spare, &mut jobs, &Jobs::new()).is_empty());
}

#[test]
fn no_scholar_while_it_has_no_topic_to_research() {
    let (mut world, id) = scholar_village(15);
    food_past_reserve(&mut world, &id, 2000.0);
    world.city_plans.get_mut(&id).unwrap().research = None;
    let (living, mut jobs) = all_farming(&world, &id);
    assert!(plan(&world, &id, &living[..6], &mut jobs, &Jobs::new()).is_empty());
    assert!(jobs.values().all(|j| j.kind == CityJobKind::Farm));
}
