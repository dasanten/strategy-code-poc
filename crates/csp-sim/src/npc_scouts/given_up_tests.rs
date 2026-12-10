//! A node an NPC city finds no way to (`given_up`, #1839), over the shared village
//! (`npc_test_world`).

use std::collections::HashSet;

use csp_shared::balance::{NPC_NODE_GIVEN_UP_DAYS, NPC_NODE_REACH};
use csp_shared::terrain::{tile_index, Terrain, TerrainMap};
use csp_shared::time::{TICKS_PER_GAME_DAY, TICKS_PER_GAME_HOUR};
use csp_shared::world::{
    BuildingKind, CityProject, Good, Resident, ResidentOrder, ResourceKind, ResourceNode, Stock,
    Task,
};
use serde_json::json;

use super::{judge_way, knows_node_of, sector_of, try_given_up_again};
use crate::npc_behaviour::default_script;
use crate::npc_roads::WayFinder;
use crate::npc_test_world::{village, Runner, Village, FOREST};
use crate::pathfinding::{PathResult, Point};

const HOUR: usize = TICKS_PER_GAME_HOUR as usize;

/// A second forest, further from the village than `FOREST` and on its own shore.
const FURTHER: (i32, i32) = (34, 34 + 60);

/// Sea all round a tile, `r` tiles off, so nobody walks there.
fn cut_off(terrain: &mut TerrainMap, at: (i32, i32), r: i32) {
    for dy in -r..=r {
        for dx in -r..=r {
            if dx.abs().max(dy.abs()) == r {
                let t = tile_index(terrain.size, at.0 + dx, at.1 + dy);
                terrain.tiles[t] = Terrain::Sea as u8;
            }
        }
    }
}

/// The village short of Wood alone, the forest nearest it across the water and one further off.
fn cut_off_village() -> Village {
    let mut v = village(None);
    cut_off(&mut v.terrain, FOREST, 4);
    let (x, y) = (f64::from(FURTHER.0), f64::from(FURTHER.1));
    v.world.nodes.push(ResourceNode::new("further", ResourceKind::Forest, x, y));
    v.terrain.tiles[tile_index(v.terrain.size, FURTHER.0, FURTHER.1)] = Terrain::Forest as u8;
    let s = v.storage();
    let mut stock = crate::queries::npc_trade::npc_reserve(&v.world, &v.city().clone())
        .into_iter()
        .collect::<Stock>();
    stock.insert(Good::Food, 600.0);
    stock.insert(Good::Wood, 0.0);
    v.world.buildings[s].stock = Some(stock);
    v
}

/// Where the village's project lays out a lumber camp, if it does.
fn camp_project(v: &Village) -> Option<(i32, i32)> {
    match v.world.city_plans.get(&v.city)?.project.as_ref()? {
        CityProject::Build { building: BuildingKind::LumberCamp, x, y, .. } => {
            Some((*x as i32, *y as i32))
        }
        CityProject::Build { .. } | CityProject::TearDown { .. } => None,
    }
}

#[test]
fn a_city_gives_up_a_node_across_the_water_and_builds_on_the_next() {
    let mut v = cut_off_village();
    let mut runner = Runner::new(&v.terrain);
    let mut planned = Vec::new();
    for _ in 0..24 * HOUR {
        runner.step(&mut v.world, &v.terrain);
        if let Some(at) = camp_project(&v).filter(|at| planned.last() != Some(at)) {
            planned.push(at);
        }
    }
    assert_eq!(planned, [FOREST, FURTHER]);
    let camp = v.world.buildings.iter().find(|b| b.kind == BuildingKind::LumberCamp);
    assert_eq!(camp.map(|b| (b.x as i32, b.y as i32)), Some(FURTHER));
}

#[test]
fn it_leaves_a_site_begun_on_a_node_it_no_longer_finds_a_way_to() {
    let mut v = cut_off_village();
    let (x, y) = (f64::from(FOREST.0), f64::from(FOREST.1));
    let mut site = crate::test_support::building("begun", BuildingKind::LumberCamp, None, x, y);
    site.site = serde_json::from_value(json!({ "delivered": {}, "work": 0 })).expect("a site");
    v.world.buildings.push(site);
    v.city_mut().workplace_ids = Some(vec!["begun".into()]);
    let mut runner = Runner::new(&v.terrain);
    for _ in 0..12 * HOUR {
        runner.step(&mut v.world, &v.terrain);
    }
    assert!(v
        .world
        .buildings
        .iter()
        .any(|b| b.kind == BuildingKind::LumberCamp && (b.x as i32, b.y as i32) == FURTHER));
}

/// Ways of which those to these tiles are none.
struct NoWayTo(Vec<Point>);

impl WayFinder for NoWayTo {
    fn way(
        &mut self,
        _key: &str,
        _from: Point,
        _to: Point,
        _side: Option<&str>,
        _area: Option<HashSet<usize>>,
    ) -> PathResult {
        PathResult::Searching
    }

    fn no_way(&self, _r: &Resident, to: Point) -> bool {
        self.0.contains(&to)
    }
}

/// The village's first resident at a tile, on the Build default for a lumber camp at `site`.
fn builder_at(v: &mut Village, at: Point, site: Point) {
    let memory = json!({ "building": "lumberCamp", "at": { "x": site.0, "y": site.1 } });
    let r = &mut v.world.residents[0];
    (r.x, r.y, r.order) = (f64::from(at.0), f64::from(at.1), None);
    r.script = Some(default_script(Task::Build, memory));
}

/// Whether the village gave the nearest forest up, as `no_way_to` has its builder find.
fn judged(v: &mut Village, no_way_to: &[Point], size: i32) -> bool {
    judge_way(&mut v.world, &v.city.clone(), 0, Some(&NoWayTo(no_way_to.to_vec())), size)
}

#[test]
fn a_builder_outside_the_city_comes_home_before_it_gives_the_node_up() {
    let mut v = village(None);
    let size = v.terrain.size;
    let home = (v.home.x as i32, v.home.y as i32);
    builder_at(&mut v, (34, 120), FOREST);
    // On their way, or not told yet: nothing to judge.
    assert!(!judged(&mut v, &[], size));
    assert!(v.world.residents[0].script.is_some());
    assert!(!judged(&mut v, &[FOREST], size));
    let r = &v.world.residents[0];
    assert!(r.script.is_none());
    assert!(
        matches!(&r.order, Some(ResidentOrder::WalkTo(o)) if (o.target.x, o.target.y) == (v.home.x, v.home.y))
    );
    assert_eq!(v.city().scouted, None);
    // Cut off themselves, they say nothing of the node.
    builder_at(&mut v, (34, 120), FOREST);
    assert!(!judged(&mut v, &[FOREST, home], size));
    assert!(v.world.residents[0].script.is_some());
    assert_eq!(v.city().scouted, None);
    // From home, the city gives it up, by node: no sector of its is lost.
    builder_at(&mut v, home, FOREST);
    assert!(judged(&mut v, &[FOREST], size));
    let known = v.city().scouted.clone().expect("what it found out");
    assert!(known.no_way_nodes.is_some_and(|n| n.contains_key("forest")));
    assert_eq!(known.no_way, None);
    // Another on the way there is free again.
    builder_at(&mut v, (34, 120), FOREST);
    assert!(!judged(&mut v, &[], size));
    assert!(v.world.residents[0].script.is_none());
}

#[test]
fn past_its_set_reach_it_gives_the_sector_up_too() {
    let mut v = village(None);
    let (size, far) = (1300, (34 + NPC_NODE_REACH as i32 + 40, 34));
    let node = ResourceNode::new("far", ResourceKind::Forest, f64::from(far.0), f64::from(far.1));
    v.world.nodes.push(node);
    let home = (v.home.x as i32, v.home.y as i32);
    builder_at(&mut v, home, far);
    assert!(judged(&mut v, &[far], size));
    let known = v.city().scouted.clone().expect("what it found out");
    assert!(known.no_way_nodes.is_some_and(|n| n.contains_key("far")));
    assert_eq!(known.no_way, Some(vec![sector_of(size, far.0, far.1)]));
}

#[test]
fn it_counts_on_the_node_again_after_some_days() {
    let mut v = village(None);
    let size = v.terrain.size;
    let home = (v.home.x as i32, v.home.y as i32);
    builder_at(&mut v, home, FOREST);
    assert!(judged(&mut v, &[FOREST], size));
    let knows = |v: &Village| knows_node_of(&v.world, v.city(), home, Good::Wood, size);
    assert!(!knows(&v));
    let city = v.city.clone();
    v.world.tick += (NPC_NODE_GIVEN_UP_DAYS * TICKS_PER_GAME_DAY) as u64 - 1;
    try_given_up_again(&mut v.world, &city);
    assert!(!knows(&v));
    v.world.tick += 1;
    try_given_up_again(&mut v.world, &city);
    assert!(knows(&v));
}
