//! A resource node an NPC city finds no way to (`CONTEXT.md`: Scout, NPC city; #1839). It takes the
//! nearest node it knows of as the crow flies, so one across an arm of the Sea can be the nearest.
//! Once a builder finds no way there from the city, the city gives the node up: it no longer counts
//! on it (`knows_node`), and leaves a site begun on it. Past its set reach it gives the node's
//! whole sector up as well, as it does one a scout found no way to.
//!
//! It goes by node and not by sector within its reach, so a good node beside it is not lost, and
//! only for `NPC_NODE_GIVEN_UP_DAYS`: a wall round it may be gone by then, or a road lead there.

use csp_shared::balance::{MAP_SIZE, NPC_NODE_GIVEN_UP_DAYS, NPC_NODE_REACH};
use csp_shared::footprint::{covers, Placed};
use csp_shared::terrain::wrap_distance;
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{
    Building, BuildingKind, City, CityProject, Resident, ResourceNode, Task, TradeOrgCity,
    WorldState,
};
use serde_json::Value;

use super::begun_by_another::{begun_by_another_city, builds_for_another_city};
use super::{add_all, scouted, sector_of};
use crate::npc_behaviour::{npc_home, stop_work, walk_to};
use crate::npc_growth::on_node;
use crate::npc_roads::{on_road_work, WayFinder};
use crate::queries::building::building_at;
use crate::queries::city::in_city_area;
use crate::queries::names::{kind_name, kind_of, placed};
use crate::world_index::{city_by_id, city_mut};

/// Whether a city has given any node up.
fn gave_any_up(city: &City) -> bool {
    city.scouted.as_ref().is_some_and(|s| s.no_way_nodes.is_some())
}

/// Whether a city gave a node up.
pub fn given_up(city: &City, node: &ResourceNode) -> bool {
    let nodes = city.scouted.as_ref().and_then(|s| s.no_way_nodes.as_ref());
    nodes.is_some_and(|n| n.contains_key(&node.id))
}

/// The resource nodes under a workplace's footprint.
fn nodes_under(world: &WorldState, place: Placed<'_>) -> Vec<ResourceNode> {
    let under = |n: &&ResourceNode| covers(place, n.x as i32, n.y as i32, MAP_SIZE);
    world.nodes.iter().filter(under).cloned().collect()
}

/// Whether a building is a site on a node the city gave up. A finished workplace never is.
pub fn gave_up_site(world: &WorldState, city: &City, b: &Building) -> bool {
    b.site.is_some()
        && gave_any_up(city)
        && on_node(b.kind)
        && nodes_under(world, placed(b)).iter().any(|n| given_up(city, n))
}

/// Whether a project builds on a node the city gave up, or on one another NPC city began its
/// workplace on (`begun_by_another_city`).
pub fn gave_up_project(world: &WorldState, city: &City, project: &CityProject) -> bool {
    if begun_by_another_city(world, city, project) {
        return true;
    }
    let CityProject::Build { building, x, y, .. } = project else { return false };
    gave_any_up(city)
        && on_node(*building)
        && nodes_at(world, *building, (*x as i32, *y as i32)).iter().any(|n| given_up(city, n))
}

/// The nodes a workplace of `kind` at a tile is for: those under the one begun there, or under the
/// one that would have its north-west corner there.
fn nodes_at(world: &WorldState, kind: BuildingKind, at: (i32, i32)) -> Vec<ResourceNode> {
    match building_at(world, at.0, at.1, MAP_SIZE).filter(|b| b.kind == kind) {
        Some(b) => nodes_under(world, placed(b)),
        None => nodes_under(world, Placed { kind: kind_name(kind), x: at.0, y: at.1 }),
    }
}

/// The node's workplace a builder is to walk to by the Build default, while they stand somewhere
/// else with nothing under way: its kind and tile. Not before the Build default has set out
/// (`setOut`, #1379: a builder given Food for a far site), nor while it is away for materials or
/// Food.
fn site_ahead(r: &Resident) -> Option<(BuildingKind, (i32, i32))> {
    let script = r.script.as_ref().filter(|s| s.script_id == 0 && s.task == Some(Task::Build))?;
    let memory = &script.memory;
    let present = |k: &str| memory.get(k).is_some_and(|v| !v.is_null());
    if r.order.is_some() || present("fetch") || present("food") || present("setOut") {
        return None;
    }
    let at = memory.get("at")?.as_object()?;
    let (x, y) = (at.get("x")?.as_f64()?, at.get("y")?.as_f64()?);
    let kind = memory.get("building").and_then(Value::as_str).and_then(kind_of)?;
    (on_node(kind) && (r.x != x || r.y != y)).then_some((kind, (x as i32, y as i32)))
}

/// What becomes of a builder whose walk to a node's site found no way (`WayFinder::no_way`): from
/// the city, the city gives the node up; from outside its area they come home first, as the way
/// may be one only they lack. One on their way to a node given up meanwhile is free again, and so
/// is one building a site another NPC city began (`builds_for_another_city`). Whether the city gave
/// a node up.
pub fn judge_way(
    world: &mut WorldState,
    city_id: &str,
    i: usize,
    ways: Option<&dyn WayFinder>,
    size: i32,
) -> bool {
    let r = &world.residents[i];
    if on_road_work(r) {
        return false;
    }
    let built = r.script.as_ref().filter(|s| s.script_id == 0 && s.task == Some(Task::Build));
    if built.is_some_and(|s| builds_for_another_city(world, city_id, &s.memory)) {
        stop_work(&mut world.residents[i]);
        return false;
    }
    let Some((kind, at)) = site_ahead(r) else { return false };
    let Some(city) = city_by_id(world, city_id) else { return false };
    if gave_any_up(city) && nodes_at(world, kind, at).iter().any(|n| given_up(city, n)) {
        stop_work(&mut world.residents[i]);
        return false;
    }
    let Some(ways) = ways.filter(|w| w.no_way(r, at)) else { return false };
    let Some(home) = npc_home(world, city_id).map(|h| (h.x, h.y)) else { return false };
    if !in_city_area(world, city_id, r.x as i32, r.y as i32, size) {
        // With no way home either, it is they who are cut off, not the node.
        if !ways.no_way(r, (home.0 as i32, home.1 as i32)) {
            stop_work(&mut world.residents[i]);
            walk_to(&mut world.residents[i], home);
        }
        return false;
    }
    let nodes = nodes_at(world, kind, at);
    if nodes.is_empty() {
        return false;
    }
    give_up(world, city_id, &nodes, (home.0 as i32, home.1 as i32), size);
    stop_work(&mut world.residents[i]);
    true
}

/// A city gives nodes up, and the sectors of those past its set reach. The Trade Organization's HQ,
/// which knows every node without scouts, goes by node alone.
fn give_up(
    world: &mut WorldState,
    city_id: &str,
    nodes: &[ResourceNode],
    home: (i32, i32),
    size: i32,
) {
    let tick = world.tick as f64;
    let Some(city) = city_mut(world, city_id) else { return };
    let hq = city.trade_org == Some(TradeOrgCity::Hq);
    let known = scouted(city);
    for node in nodes {
        known.no_way_nodes.get_or_insert_default().insert(node.id.clone(), tick);
        let at = (node.x as i32, node.y as i32);
        if !hq && wrap_distance(size, home, at) > NPC_NODE_REACH {
            add_all(known.no_way.get_or_insert_default(), &[sector_of(size, at.0, at.1)]);
        }
    }
}

/// A city counts again on the nodes it gave up `NPC_NODE_GIVEN_UP_DAYS` ago: should it want one, a
/// builder tries the way again.
pub fn try_given_up_again(world: &mut WorldState, city_id: &str) {
    let tick = world.tick as f64;
    if !city_by_id(world, city_id).is_some_and(gave_any_up) {
        return;
    }
    let Some(known) = city_mut(world, city_id).and_then(|c| c.scouted.as_mut()) else { return };
    if let Some(nodes) = &mut known.no_way_nodes {
        nodes.retain(|_, at| tick - *at < NPC_NODE_GIVEN_UP_DAYS * TICKS_PER_GAME_DAY);
        if nodes.is_empty() {
            known.no_way_nodes = None;
        }
    }
}
