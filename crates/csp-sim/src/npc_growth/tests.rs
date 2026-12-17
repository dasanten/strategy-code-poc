//! How an NPC city and an NPC village grow, over the shared village (`npc_test_world`).

use std::collections::HashSet;

use csp_shared::balance::{
    BUILD_MATERIALS, CITY_AREA_MARGIN, NPC_ADULTS_PER_PAIR, NPC_VILLAGE, NPC_WALL_STEP,
};
use csp_shared::terrain::{tile_index, Terrain};
use csp_shared::time::{TICKS_PER_GAME_DAY, TICKS_PER_GAME_YEAR};
use csp_shared::world::{
    Building, BuildingKind, Carrying, CityProject, Good, Pair, Resident, ResidentOrder, StatRecord,
    Stock, Task, UpSide, WorldState,
};
use serde_json::{json, Value};

use super::{next_project, wall_rings};
use crate::building::{request_building, resolve_building};
use crate::carrying::{request_carrying, resolve_carrying};
use crate::invariants::check_all;
use crate::npc_behaviour::step_npc_cities;
use crate::npc_plan::{farmers_wanted, plan_city};
use crate::npc_test_world::{
    fill_houses, fill_inside, near_ring, ring, run, village, Runner, Village, FOREST, WALL,
};
use crate::queries::building::{build_problem, max_workers, TerrainLookup};
use crate::queries::city::city_residents;
use crate::queries::city_area::city_area_tiles;
use crate::random::{new_id, Mulberry32};
use crate::residents::{new_resident, NewResident};
use crate::walls::{may_move, wall_map, wall_side};

const DAY: usize = TICKS_PER_GAME_DAY as usize;

fn stock(goods: &[(Good, f64)]) -> Stock {
    goods.iter().copied().collect()
}

fn set_stock(v: &mut Village, goods: &[(Good, f64)]) {
    let i = v.storage();
    v.world.buildings[i].stock = Some(stock(goods));
}

/// Every resident at the home with no order (`Object.assign(r, { x, y, order: null })`).
fn all_home(v: &mut Village) {
    let (x, y) = (v.home.x, v.home.y);
    for r in &mut v.world.residents {
        r.x = x;
        r.y = y;
        r.order = None;
    }
}

fn plan(v: &mut Village) {
    let city = v.city.clone();
    plan_city(&mut v.world, &city, Some(&v.terrain), None, None);
}

fn paired(world: &WorldState) -> Vec<&Resident> {
    world.residents.iter().filter(|r| r.pair.is_some()).collect()
}

fn busy(r: &Resident) -> bool {
    r.order.is_some() || r.script.is_some()
}

fn project(v: &Village) -> Option<CityProject> {
    next_project(&v.world, v.city(), &v.home, &v.terrain)
}

fn build_at(p: &Option<CityProject>, kind: BuildingKind) -> (f64, f64) {
    match p {
        Some(CityProject::Build { building, x, y, .. }) if *building == kind => (*x, *y),
        other => panic!("not a {kind:?} to build: {other:?}"),
    }
}

fn placed(kind: BuildingKind, (x, y): (f64, f64)) -> Building {
    crate::test_support::building("p", kind, None, x, y)
}

fn houses(world: &WorldState, city: &str) -> usize {
    world
        .buildings
        .iter()
        .filter(|b| b.kind == BuildingKind::House && b.city_id.as_deref() == Some(city))
        .count()
}

fn wall_ids(v: &Village) -> HashSet<String> {
    ring(&v.world, &v.city, &v.home, v.terrain.size, WALL)
        .into_iter()
        .map(|b| b.id.clone())
        .collect()
}

/// A JavaScript truthy value.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

#[test]
#[ignore = "15.5 s alone; see #1132"]
fn tears_the_old_wall_down_only_after_the_new_one_is_finished() {
    let mut v = village(None);
    let size = v.terrain.size;
    fill_inside(&mut v.world, &mut v.terrain, &v.home);
    fill_houses(&mut v.world, &v.city, &v.home);
    set_stock(&mut v, &[(Good::Food, 400.0), (Good::Wood, 600.0)]);
    let old_ids = wall_ids(&v);
    let Village { world, terrain, city, home } = &mut v;
    let gone = |w: &WorldState| w.buildings.iter().all(|b| !old_ids.contains(&b.id));
    run(world, terrain, city, home, &old_ids, 180 * DAY, &gone);
    assert!(gone(world));
    // The gate stands in line with the old one, further out.
    let gate = world
        .buildings
        .iter()
        .find(|b| b.kind == BuildingKind::Gate && b.city_id.as_deref() == Some(city.as_str()))
        .expect("a gate");
    assert_eq!((gate.x - home.x, gate.y - home.y), (0.0, f64::from(WALL) + NPC_WALL_STEP));
    // The houses inside are still the city's, with the one it built on its edge.
    assert_eq!(houses(world, city), NPC_VILLAGE.houses as usize + 1);
    let _ = size;
}

#[test]
fn pairs_adults_while_it_has_a_food_surplus_and_ends_pairs_when_food_runs_short() {
    let mut v = village(None);
    all_home(&mut v);
    set_stock(&mut v, &[(Good::Food, 400.0)]);
    // The city decides in its planning pass (ADR 0016) and hands the jobs out in the tick.
    plan(&mut v);
    step_npc_cities(&mut v.world, v.terrain.size, Some(&v.terrain), None);
    let pairs = paired(&v.world);
    assert_eq!(pairs.len(), 2 * (NPC_VILLAGE.residents / NPC_ADULTS_PER_PAIR).floor() as usize);
    assert_eq!(pairs[0].pair, Some(Pair { partner_id: pairs[1].id.clone(), since: 0.0 }));
    // Pairing stops nobody: the pair are put to work like everyone else.
    assert!(pairs.iter().all(|r| busy(r)));
    set_stock(&mut v, &[(Good::Food, 1.0)]);
    plan(&mut v);
    assert!(paired(&v.world).is_empty());
}

#[test]
fn keeps_a_resident_carrying_a_child_out_of_work_at_a_house_the_partner_works() {
    let mut v = village(None);
    all_home(&mut v);
    set_stock(&mut v, &[(Good::Food, 400.0)]);
    plan(&mut v);
    let ids: Vec<usize> = (0..v.world.residents.len())
        .filter(|&i| v.world.residents[i].pair.is_some())
        .take(2)
        .collect();
    let (a, b) = (ids[0], ids[1]);
    for i in [a, b] {
        v.world.residents[i].order = None;
        v.world.residents[i].script = None;
    }
    let (b_id, b_name) = (v.world.residents[b].id.clone(), v.world.residents[b].name.clone());
    let a_id = v.world.residents[a].id.clone();
    v.world.residents[a].carrying = Some(Carrying {
        since: v.world.tick as f64,
        partner_id: b_id.clone(),
        partner_name: b_name,
        partner_base: StatRecord {
            strength: 10.0,
            endurance: 10.0,
            agility: 10.0,
            intellect: 10.0,
        },
    });
    plan(&mut v);
    step_npc_cities(&mut v.world, v.terrain.size, Some(&v.terrain), None);
    assert!(matches!(v.world.residents[a].order, Some(ResidentOrder::WalkTo(_))));
    assert!(v.world.residents[a].script.is_none());
    assert!(busy(&v.world.residents[b]));
    // Food running short doesn't end a pair with a child on the way.
    set_stock(&mut v, &[(Good::Food, 1.0)]);
    plan(&mut v);
    let partner = |i: usize| v.world.residents[i].pair.as_ref().map(|p| p.partner_id.clone());
    assert_eq!((partner(a), partner(b)), (Some(b_id), Some(a_id)));
}

#[test]
fn builds_a_house_inside_its_wall_when_it_has_a_food_surplus_and_no_free_housing() {
    let mut v = village(None);
    fill_houses(&mut v.world, &v.city, &v.home);
    // Its founding party's materials too, else it builds for them (`CONTEXT.md`: Full city).
    set_stock(&mut v, &[(Good::Food, 400.0), (Good::Wood, 400.0), (Good::Stone, 200.0)]);
    let (x, y) = build_at(&project(&v), BuildingKind::House);
    assert!(((x - v.home.x).abs().max((y - v.home.y).abs())) < f64::from(WALL - 1));
    // With room in its houses it builds none: lacking nothing, it builds its Academy instead
    // (`docs/context/research.md`: NPC cities research).
    v.world.residents.pop();
    build_at(&project(&v), BuildingKind::Academy);
}

#[test]
fn builds_the_house_by_the_build_default_one_builder_fetching_its_wood_from_the_storage() {
    let mut v = village(None);
    fill_houses(&mut v.world, &v.city, &v.home);
    set_stock(&mut v, &[(Good::Food, 400.0), (Good::Wood, 100.0)]);
    let storage = v.storage();
    let before = houses(&v.world, &v.city);
    let mut runner = Runner::new(&v.terrain);
    let mut fetched = false;
    for _ in 0..10 * DAY {
        if houses(&v.world, &v.city) != before {
            break;
        }
        runner.step(&mut v.world, &v.terrain);
        let fetchers = v
            .world
            .residents
            .iter()
            .filter(|r| {
                r.script.as_ref().is_some_and(|s| {
                    s.task == Some(Task::Build) && s.memory.get("fetch").is_some_and(truthy)
                })
            })
            .count();
        assert!(fetchers <= 1);
        fetched |= fetchers > 0;
        if v.world.tick.is_multiple_of(DAY as u64) {
            assert_eq!(check_all(&v.world, &v.terrain), []);
        }
    }
    assert_eq!(houses(&v.world, &v.city), before + 1);
    assert!(fetched);
    let wood = BUILD_MATERIALS.get("house").and_then(|m| m.get("wood")).expect("house wood");
    let held = v.world.buildings[storage].stock.as_ref().and_then(|s| s.get(&Good::Wood).copied());
    assert_eq!(held, Some(100.0 - wood));
}

#[test]
fn with_no_room_left_inside_builds_on_its_edge_then_puts_up_a_new_wall_from_its_gate() {
    let mut v = village(None);
    fill_inside(&mut v.world, &mut v.terrain, &v.home);
    fill_houses(&mut v.world, &v.city, &v.home);
    set_stock(&mut v, &[(Good::Food, 400.0), (Good::Wood, 100.0)]);
    let edge = build_at(&project(&v), BuildingKind::House);
    // Its footprint just outside the wall.
    assert_eq!(near_ring(&v.home, &placed(BuildingKind::House, edge)), WALL + 1);
    let size = v.terrain.size;
    assert!(!wall_rings(&v.world, v.city(), &v.home, size).expect("rings").expanding);
    let mut h = placed(BuildingKind::House, edge);
    h.id = "h".into();
    h.city_id = Some(v.city.clone());
    v.world.buildings.push(h);
    let rings = wall_rings(&v.world, v.city(), &v.home, size).expect("rings");
    assert_eq!(
        (rings.inner, rings.outer, rings.expanding),
        (WALL, WALL + NPC_WALL_STEP as i32, true)
    );
    assert_eq!(
        project(&v),
        Some(CityProject::Build {
            building: BuildingKind::Gate,
            x: v.home.x,
            y: v.home.y + f64::from(WALL) + NPC_WALL_STEP,
            material: None,
        })
    );
}

#[test]
fn builds_a_lumber_camp_on_the_nearest_forest_when_it_needs_wood_and_makes_none() {
    let mut v = village(None);
    fill_houses(&mut v.world, &v.city, &v.home);
    set_stock(&mut v, &[(Good::Food, 400.0)]);
    assert_eq!(
        project(&v),
        Some(CityProject::Build {
            building: BuildingKind::LumberCamp,
            x: f64::from(FOREST.0),
            y: f64::from(FOREST.1),
            material: None,
        })
    );
}

#[test]
fn builds_a_farm_beyond_its_next_wall_when_the_farmers_it_wants_do_not_fit() {
    let mut v = village(None);
    let farm = v
        .world
        .buildings
        .iter()
        .find(|b| b.kind == BuildingKind::Farm && b.city_id.as_deref() == Some(v.city.as_str()))
        .expect("a farm")
        .clone();
    let mut m = Mulberry32::new(5.0);
    let most = max_workers(BuildingKind::Farm).expect("farm workers");
    while crate::npc_plan::farmers_to_feed(&v.world, v.city()) <= most {
        let id = new_id("r", &mut v.world.next_id);
        let fields = NewResident {
            id: &id,
            owner: None,
            city_id: Some(&v.city),
            x: farm.x,
            y: farm.y,
            tick: 0.0,
        };
        let r = new_resident(&mut || m.next(), &fields, None);
        v.world.residents.push(r);
    }
    let at = build_at(&project(&v), BuildingKind::Farm);
    assert!(near_ring(&v.home, &placed(BuildingKind::Farm, at)) > WALL + NPC_WALL_STEP as i32);
    // Out of the way of the gate.
    assert_ne!(at.0, v.home.x);
}

#[test]
fn leaves_the_trade_organizations_cities_to_grow_their_own_way() {
    let mut v = village(None);
    v.city_mut().trade_org = Some(serde_json::from_value(json!("post")).unwrap());
    all_home(&mut v);
    set_stock(&mut v, &[(Good::Food, 400.0)]);
    plan(&mut v);
    assert!(paired(&v.world).is_empty());
}

// houses, farms and NPC walls

fn problem(v: &Village, x: f64, y: f64, kind: BuildingKind) -> Option<String> {
    build_problem(&v.world, x as i32, y as i32, kind, Some(&v.terrain as &dyn TerrainLookup))
}

#[test]
fn a_house_goes_only_in_a_citys_area_a_farm_only_on_plains() {
    let mut v = village(None);
    let (hx, hy) = (v.home.x, v.home.y);
    assert_eq!(problem(&v, hx + 4.0, hy, BuildingKind::House), None);
    // Every tile of its footprint in the area, which ends `CITY_AREA_MARGIN` past the wall.
    let edge = hx + f64::from(WALL) + CITY_AREA_MARGIN;
    assert_eq!(problem(&v, edge - 1.0, hy, BuildingKind::House), None);
    assert_eq!(
        problem(&v, edge, hy, BuildingKind::House).as_deref(),
        Some("a house goes in a city’s area")
    );
    assert_eq!(problem(&v, hx + 8.0, hy, BuildingKind::Farm), None);
    let t = tile_index(v.terrain.size, hx as i32 + 11, hy as i32 + 3);
    v.terrain.tiles[t] = Terrain::Forest as u8;
    assert_eq!(
        problem(&v, hx + 8.0, hy, BuildingKind::Farm).as_deref(),
        Some("a farm goes wholly on Plains, off any resource node")
    );
}

#[test]
fn a_farm_is_laid_out_for_its_builders_city_an_npc_citys_lumber_camp_is_one_of_its_own() {
    let mut v = village(None);
    let order = |kind: &str, x: i32, y: i32| -> ResidentOrder {
        serde_json::from_value(
            json!({ "kind": "build", "building": kind, "at": { "x": x, "y": y }, "siteId": null }),
        )
        .unwrap()
    };
    let farmer = &mut v.world.residents[0];
    (farmer.x, farmer.y) = (40.0, 40.0);
    farmer.order = Some(order("farm", 40, 40));
    let woodcutter = &mut v.world.residents[1];
    (woodcutter.x, woodcutter.y) = (f64::from(FOREST.0), f64::from(FOREST.1));
    woodcutter.order = Some(order("lumberCamp", FOREST.0, FOREST.1));
    let actions = request_building(&v.world);
    resolve_building(&mut v.world, &actions, Some(&v.terrain));
    let at = |x: f64, y: f64| v.world.buildings.iter().find(|b| b.x == x && b.y == y).unwrap();
    let farm = at(40.0, 40.0);
    let camp = at(f64::from(FOREST.0), f64::from(FOREST.1));
    assert_eq!((farm.kind, farm.city_id.as_deref()), (BuildingKind::Farm, Some(v.city.as_str())));
    assert_eq!((camp.kind, camp.city_id.as_deref()), (BuildingKind::LumberCamp, None));
    assert_eq!(v.city().workplace_ids, Some(vec![camp.id.clone()]));
    assert_eq!(check_all(&v.world, &v.terrain), []);
}

#[test]
fn the_last_materials_carried_to_a_site_with_all_its_work_finish_it() {
    let mut v = village(None);
    let (hx, hy) = (v.home.x, v.home.y);
    let r = &mut v.world.residents[0];
    (r.x, r.y) = (hx + 4.0, hy);
    r.carried = stock(&[(Good::Wood, 25.0)]);
    let site: Building = serde_json::from_value(json!({
        "id": "h", "kind": "house", "cityId": null, "x": hx + 4.0, "y": hy,
        "site": { "delivered": {}, "work": TICKS_PER_GAME_DAY },
    }))
    .unwrap();
    v.world.buildings.push(site);
    r.order = Some(
        serde_json::from_value(json!({
            "kind": "drop", "to": { "kind": "site", "siteId": "h" }, "goods": { "wood": 25 },
        }))
        .unwrap(),
    );
    let actions = request_carrying(&v.world);
    resolve_carrying(&mut v.world, &actions, v.terrain.size);
    let site = v.world.buildings.iter().find(|b| b.id == "h").unwrap();
    assert!(site.site.is_none());
    assert_eq!(site.city_id.as_deref(), Some(v.city.as_str()));
    assert_eq!(v.world.residents[0].carried.get(&Good::Wood).copied(), Some(5.0));
}

#[test]
fn catches_a_city_working_one_of_its_farms_as_its_own_workplace() {
    let mut v = village(None);
    let farm = v.world.buildings.iter().find(|b| b.kind == BuildingKind::Farm).unwrap().id.clone();
    v.city_mut().workplace_ids = Some(vec![farm]);
    assert!(check_all(&v.world, &v.terrain).iter().any(|x| x.invariant == "city-workplaces-sound"));
}

#[test]
fn an_npc_citys_residents_get_up_on_its_walls_others_dont() {
    let v = village(None);
    let walls = wall_map(&v.world, &v.terrain);
    let size = v.terrain.size;
    let (hx, hy) = (v.home.x as i32, v.home.y as i32);
    let inside = tile_index(size, hx, hy - WALL + 1);
    let wall = tile_index(size, hx, hy - WALL);
    let own = &v.world.residents[0];
    assert_eq!(wall_side(own), Some(v.city.as_str()));
    let up = Some(UpSide::Inside);
    assert!(may_move(&walls, wall_side(own), inside, None, wall, up, false));
    assert!(!may_move(&walls, None, inside, None, wall, up, false));
    assert!(!may_move(&walls, Some("realm1"), inside, None, wall, up, false));
}

// npc-growth-village.test.ts

#[test]
#[ignore = "28.7 s alone; see #1132"]
fn a_village_grows_in_residents_and_area_over_game_weeks() {
    let mut v = village(None);
    let size = v.terrain.size;
    fill_inside(&mut v.world, &mut v.terrain, &v.home);
    fill_houses(&mut v.world, &v.city, &v.home);
    let people = city_residents(&v.world, &v.city).len();
    let area = city_area_tiles(&v.world, &v.city, size).len();
    let old_ids = wall_ids(&v);
    let Village { world, terrain, city, home } = &mut v;
    // Each resident's first pair counts as paired a game year ago, so its first child comes as
    // soon as the city has room and Food for it, not a year into the run (the year's wait is the
    // pairing tests' business). It runs until its wall has moved out, for at most as many ticks as
    // four old game years.
    let moved_out = |w: &WorldState| {
        ring(w, city, home, size, WALL).is_empty()
            && ring(w, city, home, size, WALL + NPC_WALL_STEP as i32).len() > 120
    };
    let mut paired = HashSet::new();
    for _ in 0..240 {
        if moved_out(world) {
            break;
        }
        run(world, terrain, city, home, &old_ids, DAY, &|_| false);
        for r in &mut world.residents {
            let Some(p) = &mut r.pair else { continue };
            if !paired.insert(r.id.clone()) {
                continue;
            }
            p.since -= TICKS_PER_GAME_YEAR;
        }
    }
    assert!(city_residents(world, city).len() > people);
    assert!(city_area_tiles(world, city, size).len() > area);
    // It built its own lumber camp for the wood, and moved its wall out.
    assert!(world.buildings.iter().any(|b| b.kind == BuildingKind::LumberCamp && b.site.is_none()));
    assert!(ring(world, city, home, size, WALL).is_empty());
    assert!(ring(world, city, home, size, WALL + NPC_WALL_STEP as i32).len() > 120);
}

/// A begun site of the city's own, of `kind` at `at`, and a node of `node` under it if any.
fn own_site(v: &mut Village, id: &str, kind: &str, at: (f64, f64), node: Option<&str>) {
    let site: Building = serde_json::from_value(json!({
        "id": id, "kind": kind, "cityId": null, "x": at.0, "y": at.1,
        "site": { "delivered": {}, "work": TICKS_PER_GAME_DAY },
    }))
    .unwrap();
    v.world.buildings.push(site);
    if let Some(node) = node {
        v.world.nodes.push(
            serde_json::from_value(json!({
                "id": format!("{node}-{id}"), "kind": node, "x": at.0, "y": at.1,
            }))
            .unwrap(),
        );
    }
    let i = v.world.cities.iter().position(|c| c.id == v.city).unwrap();
    v.world.cities[i].workplace_ids.get_or_insert_with(Vec::new).push(id.into());
}

#[test]
fn finishes_the_begun_quarry_a_begun_mine_waits_on_for_its_stone() {
    // T100.8: the mine came first and waited for ever on Stone from a quarry that was a site.
    let mut v = village(None);
    crate::test_world::know_all(&mut v.world, &v.city.clone());
    fill_houses(&mut v.world, &v.city, &v.home);
    set_stock(&mut v, &[(Good::Food, 400.0), (Good::Wood, 400.0)]);
    let (hx, hy) = (v.home.x, v.home.y);
    own_site(&mut v, "mine", "mine", (hx + 40.0, hy + 40.0), Some("ironOre"));
    own_site(&mut v, "quarry", "quarry", (hx - 40.0, hy + 40.0), Some("stone"));
    assert_eq!(build_at(&project(&v), BuildingKind::Quarry), (hx - 40.0, hy + 40.0));
}

#[test]
fn finishes_the_begun_mine_whose_ore_a_begun_smithys_iron_waits_on() {
    // T100.8: a smithy needs Iron, which its finished smelter makes only from the begun mine's ore.
    let mut v = village(None);
    crate::test_world::know_all(&mut v.world, &v.city.clone());
    fill_houses(&mut v.world, &v.city, &v.home);
    let goods = [(Good::Food, 400.0), (Good::Wood, 400.0), (Good::Stone, 400.0)];
    set_stock(&mut v, &goods);
    let (hx, hy) = (v.home.x, v.home.y);
    own_site(&mut v, "smithy", "smithy", (hx + 6.0, hy + 6.0), None);
    let mut smelter = placed(BuildingKind::Smelter, (hx - 6.0, hy + 6.0));
    smelter.id = "smelter".into();
    smelter.city_id = Some(v.city.clone());
    v.world.buildings.push(smelter);
    own_site(&mut v, "mine", "mine", (hx + 40.0, hy - 40.0), Some("ironOre"));
    assert_eq!(build_at(&project(&v), BuildingKind::Mine), (hx + 40.0, hy - 40.0));
}

#[test]
fn food_short_of_its_reserve_with_every_farm_full_builds_a_farm_before_a_begun_mine() {
    // #1379: Larkspur's begun mine waited on Stone from a quarry it never built, and with Food
    // below its reserve but above the line where it runs short its farms fell behind as it grew.
    let mut v = village(None);
    fill_houses(&mut v.world, &v.city, &v.home);
    let city = v.city().clone();
    let food = crate::queries::city::city_food_use(&v.world, &city, 10.0).ceil();
    let reserve = crate::queries::npc_trade::npc_reserve(&v.world, &city);
    assert!(food < reserve[&Good::Food]);
    assert!(!crate::npc_plan::food_short(&v.world, &city));
    set_stock(&mut v, &[(Good::Food, food), (Good::Wood, 400.0)]);
    let (hx, hy) = (v.home.x, v.home.y);
    own_site(&mut v, "mine", "mine", (hx + 40.0, hy + 40.0), Some("ironOre"));
    let farms: Vec<String> = v
        .world
        .buildings
        .iter()
        .filter(|b| b.kind == BuildingKind::Farm && b.city_id.as_deref() == Some(v.city.as_str()))
        .map(|b| b.id.clone())
        .collect();
    let most = max_workers(BuildingKind::Farm).expect("farm workers") as usize;
    plan(&mut v);
    let plan = v.world.city_plans.get_mut(&v.city).expect("a plan");
    for farm in &farms {
        for n in 0..most {
            plan.jobs.insert(
                format!("{farm}-farmer{n}"),
                serde_json::from_value(json!({ "kind": "farm", "buildingId": farm })).unwrap(),
            );
        }
    }
    build_at(&project(&v), BuildingKind::Farm);
    // Holding the Food its founding waits on, the mine comes first again (short of that and of no
    // Wood or Stone, it builds a farm for it: `with_nothing_else_short_builds_a_farm_...`).
    let cap = csp_shared::balance::NPC_SURPLUS_CAP.get("food").unwrap_or(0.0);
    let first = reserve[&Good::Food] + csp_shared::balance::NPC_FOUND_FOOD_SURPLUS_SHARE * cap;
    set_stock(&mut v, &[(Good::Food, first + 1.0), (Good::Wood, 400.0)]);
    assert!(!matches!(project(&v), Some(CityProject::Build { building: BuildingKind::Farm, .. })));
}

#[test]
fn with_nothing_else_short_builds_a_farm_until_it_holds_the_food_founding_wants_first() {
    // #1379: Ashford sat at its reserve on two farms for a season, so its founding party's
    // materials never counted as short (`holds_food_first`).
    let mut v = village(None);
    fill_houses(&mut v.world, &v.city, &v.home);
    let city = v.city().clone();
    let mut goods: Vec<(Good, f64)> = crate::queries::npc_trade::npc_reserve(&v.world, &city)
        .into_iter()
        .map(|(g, n)| (g, n + 1.0))
        .collect();
    set_stock(&mut v, &goods);
    let size = v.terrain.size;
    assert_eq!(
        crate::npc_founding::short_for_founding(&v.world, &city, Some(&v.home), size),
        Vec::<Good>::new()
    );
    assert!(!crate::npc_founding::holds_food_first(&v.world, &city));
    let farms: Vec<String> = v
        .world
        .buildings
        .iter()
        .filter(|b| b.kind == BuildingKind::Farm && b.city_id.as_deref() == Some(v.city.as_str()))
        .map(|b| b.id.clone())
        .collect();
    let most = max_workers(BuildingKind::Farm).expect("farm workers") as usize;
    plan(&mut v);
    set_stock(&mut v, &goods);
    let plan = v.world.city_plans.get_mut(&v.city).expect("a plan");
    for farm in &farms {
        for n in 0..most {
            plan.jobs.insert(
                format!("{farm}-farmer{n}"),
                serde_json::from_value(json!({ "kind": "farm", "buildingId": farm })).unwrap(),
            );
        }
    }
    build_at(&project(&v), BuildingKind::Farm);
    // Holding it, it builds no farm for it.
    let cap = csp_shared::balance::NPC_SURPLUS_CAP.get("food").unwrap_or(0.0);
    for g in &mut goods {
        if g.0 == Good::Food {
            g.1 += csp_shared::balance::NPC_FOUND_FOOD_SURPLUS_SHARE * cap;
        }
    }
    set_stock(&mut v, &goods);
    assert!(crate::npc_founding::holds_food_first(&v.world, &city));
    assert!(!matches!(project(&v), Some(CityProject::Build { building: BuildingKind::Farm, .. })));
}

#[test]
fn below_its_reserve_keeps_the_farmers_who_win_back_what_its_food_lacks() {
    // #1379: on those who feed everyone and one more, its Food sank to where it runs short.
    use csp_shared::balance::{NPC_FOOD_REFILL_DAYS, WORK_OUTPUT_PER_DAY};
    let mut v = village(None);
    fill_houses(&mut v.world, &v.city, &v.home);
    let city = v.city().clone();
    let reserve = crate::queries::npc_trade::npc_reserve(&v.world, &city)[&Good::Food];
    set_stock(&mut v, &[(Good::Food, reserve)]);
    let fed = farmers_wanted(&v.world, &city);
    let per = WORK_OUTPUT_PER_DAY.get("food").unwrap() * NPC_FOOD_REFILL_DAYS;
    set_stock(&mut v, &[(Good::Food, reserve - 2.0 * per)]);
    assert!(!crate::npc_plan::food_short(&v.world, &city));
    assert_eq!(farmers_wanted(&v.world, &city), fed + 2.0);
    // One more while it has no food surplus, if that is more.
    set_stock(&mut v, &[(Good::Food, reserve - 1.0)]);
    assert_eq!(farmers_wanted(&v.world, &city), fed + 1.0);
}

#[test]
fn a_builder_of_a_site_beyond_the_node_reach_sets_out_with_food_for_the_walk_there_and_back() {
    // #1379: Larkspur's builders set out for a quarry 360 tiles away on the Build default's few
    // units of Food, and went Down on the way back for more.
    use csp_shared::balance::{road_crew_food, set_out_food, NPC_NODE_REACH, WALK_TICKS_PER_TILE};
    let mut v = village(None);
    let storage = v.storage();
    let (sx, sy) = (v.world.buildings[storage].x, v.world.buildings[storage].y);
    let memory = |v: &mut Village, x: f64| {
        let r = &mut v.world.residents[0];
        (r.order, r.script) = (None, None);
        // Their Food already on them (`a_builder_of_a_far_site_takes_their_food_..._first`).
        r.carried = stock(&[(Good::Food, 40.0)]);
        let project =
            CityProject::Build { building: BuildingKind::Quarry, x, y: sy, material: None };
        assert!(super::take_part(&mut v.world, 0, &project, Some(storage), false, None));
        v.world.residents[0].script.as_ref().expect("the Build default").memory.clone()
    };
    let near = memory(&mut v, sx + 40.0);
    assert_eq!((near.get("foodAt"), near.get("foodTake")), (None, None));
    let far = sx + NPC_NODE_REACH + 200.0;
    let walk = (far - sx) * WALK_TICKS_PER_TILE;
    let m = memory(&mut v, far);
    assert_eq!(m["foodAt"], csp_lang::plain::number_json(road_crew_food(walk)));
    assert_eq!(
        m["foodTake"],
        csp_lang::plain::number_json(set_out_food(walk) + road_crew_food(walk))
    );
    assert!(m["foodTake"].as_f64().unwrap() > 3.0);
    // Kept as a script keeps numbers (#1402: `running-scripts-sound`).
    assert_eq!(crate::script_runner::running_scripts_sound(&v.world), []);
}

#[test]
fn a_builder_of_a_far_site_takes_their_food_from_the_storage_before_setting_out() {
    // #1379: the Build default walks to the site before it looks at the Food its builder carries.
    use csp_shared::balance::NPC_NODE_REACH;
    let mut v = village(None);
    set_stock(&mut v, &[(Good::Food, 400.0)]);
    let storage = v.storage();
    let (sx, sy) = (v.world.buildings[storage].x, v.world.buildings[storage].y);
    let r = &mut v.world.residents[0];
    (r.order, r.script, r.x, r.y) = (None, None, sx, sy);
    r.carried = stock(&[(Good::Food, 1.0)]);
    let far = CityProject::Build {
        building: BuildingKind::Quarry,
        x: sx + NPC_NODE_REACH + 200.0,
        y: sy,
        material: None,
    };
    assert!(super::take_part(&mut v.world, 0, &far, Some(storage), false, None));
    let r = &v.world.residents[0];
    // With the Build default started, which waits until they have it.
    assert!(r.script.is_some());
    assert!(
        matches!(&r.order, Some(ResidentOrder::PickUp(o)) if o.goods[&Good::Food] >= 4.0),
        "{:?}",
        r.order
    );
}

#[test]
fn a_full_city_keeps_the_farmers_who_win_the_food_its_founding_waits_on() {
    // #1379: on its reserve alone a full city's Food never held what founding waits on, so it
    // gathered nothing for its party.
    use csp_shared::balance::{
        NPC_FOOD_REFILL_DAYS, NPC_FOUND_FOOD_SURPLUS_SHARE, NPC_SURPLUS_CAP, WORK_OUTPUT_PER_DAY,
    };
    let mut v = village(None);
    fill_houses(&mut v.world, &v.city, &v.home);
    plan(&mut v);
    let city = v.city().clone();
    let reserve = crate::queries::npc_trade::npc_reserve(&v.world, &city)[&Good::Food];
    set_stock(&mut v, &[(Good::Food, reserve)]);
    v.world.city_plans.get_mut(&v.city).unwrap().full_since = None;
    let fed = farmers_wanted(&v.world, &city);
    v.world.city_plans.get_mut(&v.city).unwrap().full_since = Some(0.0);
    let scale = crate::queries::npc_trade::npc_needs_scale(&v.world, &city);
    let first = NPC_FOUND_FOOD_SURPLUS_SHARE * NPC_SURPLUS_CAP.get("food").unwrap() * scale;
    let per = WORK_OUTPUT_PER_DAY.get("food").unwrap() * NPC_FOOD_REFILL_DAYS;
    assert_eq!(farmers_wanted(&v.world, &city), fed + (first / per).ceil());
}

#[test]
fn saving_for_its_founding_party_it_builds_the_lumber_camp_for_the_wood_its_wall_waits_for() {
    // #1559: holding its party's Wood but not a trip's of its new wall's on top, and lacking only
    // Stone for its party, which no node gives it, the village stood with its wall unfinished and
    // no project for the rest of the run.
    use crate::npc_founding::{kept_from_walls, waits_for_party};
    use crate::queries::names::held;
    let mut v = village(None);
    // No wall yet, so it wants its first.
    v.world.buildings.retain(|b| !matches!(b.kind, BuildingKind::Wall | BuildingKind::Gate));
    set_stock(&mut v, &[(Good::Food, 400.0), (Good::Wood, 600.0)]);
    plan(&mut v);
    v.world.city_plans.get_mut(&v.city).unwrap().full_since = Some(0.0);
    build_at(&project(&v), BuildingKind::Wall);
    let kept = held(&kept_from_walls(&v.world, v.city()), Good::Wood);
    set_stock(&mut v, &[(Good::Food, 400.0), (Good::Wood, kept + 1.0)]);
    let p = project(&v);
    build_at(&p, BuildingKind::LumberCamp);
    assert!(!waits_for_party(&v.world, v.city(), p.as_ref().unwrap()));
}

#[test]
fn saving_for_its_founding_party_a_begun_smithy_waits_until_it_holds_the_partys_stone_too() {
    // #1379 (Daniel, 2026-11-19): Larkspur's quarry brought its Stone home load by load, and a
    // begun smelter, mine, smithy and mint took each one, so it never held its party's and founded
    // no daughter.
    use crate::npc_founding::{founding_materials, waits_for_party};
    use crate::npc_plan::npc_founding_materials_kept;
    use crate::queries::building::build_materials;
    use crate::queries::names::held;
    use crate::queries::npc_trade::{npc_founding_party_size, npc_reserve};
    let mut v = village(None);
    crate::test_world::know_all(&mut v.world, &v.city.clone());
    fill_houses(&mut v.world, &v.city, &v.home);
    let (hx, hy) = (v.home.x, v.home.y);
    own_site(&mut v, "smithy", "smithy", (hx + 6.0, hy + 6.0), None);
    own_site(&mut v, "quarry", "quarry", (hx - 40.0, hy + 40.0), Some("stone"));
    let i = v.world.buildings.iter().position(|b| b.id == "quarry").unwrap();
    v.world.buildings[i].site = None;
    // Iron in store, so the smithy can be finished and isn't stuck (#1487).
    let plenty =
        [(Good::Food, 400.0), (Good::Wood, 400.0), (Good::Stone, 400.0), (Good::Iron, 50.0)];
    set_stock(&mut v, &plenty);
    assert_eq!(build_at(&project(&v), BuildingKind::Smithy), (hx + 6.0, hy + 6.0));
    // Saving for its founding party, with its reserve and the party's Stone but not the smithy's
    // on top: the smithy waits, and nothing else spends them.
    plan(&mut v);
    v.world.city_plans.get_mut(&v.city).unwrap().full_since = Some(0.0);
    let city = v.city().clone();
    let party = founding_materials(Some(npc_founding_party_size(
        city_residents(&v.world, &v.city).len() as f64,
    )));
    let kept = held(&npc_reserve(&v.world, &city), Good::Stone) + held(&party, Good::Stone);
    let smithy = held(&build_materials(BuildingKind::Smithy), Good::Stone);
    assert!(smithy > 0.0);
    set_stock(
        &mut v,
        &[(Good::Food, 400.0), (Good::Wood, 400.0), (Good::Stone, kept), (Good::Iron, 50.0)],
    );
    let p = project(&v);
    assert!(!matches!(p, Some(CityProject::Build { building: BuildingKind::Smithy, .. })), "{p:?}");
    assert!(p.as_ref().is_none_or(|p| !waits_for_party(&v.world, &city, p)), "{p:?}");
    // The invariant catches a plan that builds the smithy from the party's Stone.
    let smithy_project = CityProject::Build {
        building: BuildingKind::Smithy,
        x: hx + 6.0,
        y: hy + 6.0,
        material: None,
    };
    let tick = v.world.tick as f64;
    let plan = v.world.city_plans.get_mut(&v.city).unwrap();
    plan.planned_at = tick;
    plan.project = Some(smithy_project.clone());
    assert_eq!(npc_founding_materials_kept(&v.world).len(), 1);
    // With the smithy's Stone above the party's too, it goes on, and the invariant holds.
    set_stock(
        &mut v,
        &[
            (Good::Food, 400.0),
            (Good::Wood, 400.0),
            (Good::Stone, kept + smithy),
            (Good::Iron, 50.0),
        ],
    );
    assert_eq!(build_at(&project(&v), BuildingKind::Smithy), (hx + 6.0, hy + 6.0));
    assert_eq!(npc_founding_materials_kept(&v.world), []);
    // Not saving (its full wait over or never begun), it builds from them as before.
    v.world.city_plans.get_mut(&v.city).unwrap().full_since = None;
    set_stock(
        &mut v,
        &[(Good::Food, 400.0), (Good::Wood, 400.0), (Good::Stone, kept), (Good::Iron, 50.0)],
    );
    assert_eq!(build_at(&project(&v), BuildingKind::Smithy), (hx + 6.0, hy + 6.0));
}
