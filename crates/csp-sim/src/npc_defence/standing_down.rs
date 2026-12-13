//! What `npc-soldiers-stand-down` checks of the soldiers an NPC city keeps.

use std::collections::{HashMap, HashSet};

use csp_shared::balance::{MAP_SIZE, NPC_SOLDIERS_ON_HALL};
use csp_shared::footprint::is_at;
use csp_shared::world::{
    BuildingKind, City, DropOrder, GoodsSpot, Resident, ResidentOrder, WorldState,
};

use super::{gear_of, tile};
use crate::npc_behaviour::walk_to;

use crate::npc_founding::founding_party;
use crate::npc_posts::{free_soldiers, soldier_posts};
use crate::queries::alliance::contract_of;
use crate::queries::city::town_hall_of;
use crate::queries::names::placed;
use crate::queries::npc_trade::{is_npc_archer, npc_city_soldier_target};
use crate::queries::residents::can_work;
use crate::resting::days::rest_of;
use crate::sight::InvariantViolation;
use crate::world_index::city_buildings;

/// What a tick's defence did about an NPC city's soldiers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Kept {
    /// How many it keeps.
    pub keeps: f64,
    /// Having more, the ids of those free to stand down.
    pub free: Vec<String>,
}

/// What the latest `step_npc_defence` did about each NPC city's soldiers, by the city's id.
pub type SoldiersKept = HashMap<String, Kept>;

/// Invariant `npc-soldiers-stand-down` (`CONTEXT.md`: Soldiers in peace; ADR 0004): an NPC city
/// with a finished storage never has more of its soldiers free on a post with nothing to do (no
/// order, no script), away from its storage, than the soldiers it keeps by its size: the extra
/// stand down. They do so at the next tick of its defence: in the tick it loses people after its
/// defence counted them (a founding party become its daughter's), or soldiers come free after it
/// (an alarm over), only those it could stand down then, beyond those it `kept`, are too many; one
/// that woke after its defence, which passed it by as resting, is left to the next tick's (#1892).
/// At rest no next tick of its defence comes, so there it is the soldiers it keeps as it is now.
pub fn npc_soldiers_stand_down(
    world: &WorldState,
    kept: Option<&SoldiersKept>,
) -> Vec<InvariantViolation> {
    let mut out = Vec::new();
    let tick = world.tick as f64;
    for city in world.cities.iter().filter(|c| c.realm_id.is_none() && c.trade_org.is_none()) {
        let Some(store) = city_buildings(world, &city.id)
            .find(|b| b.kind == BuildingKind::Storage && b.site.is_none())
        else {
            continue;
        };
        let people: Vec<usize> = crate::queries::city::living_in(world, &city.id)
            .into_iter()
            .filter(|&i| {
                let r = &world.residents[i];
                r.owner.is_none()
                    && r.city_id.as_ref() == Some(&city.id)
                    && r.health > 0.0
                    && contract_of(world, &r.id).is_none()
            })
            .collect();
        let grown: Vec<usize> = people
            .iter()
            .copied()
            .filter(|&i| can_work(world.residents[i].born_at, tick))
            .collect();
        let target = npc_city_soldier_target(city, grown.len() as f64);
        let awake = rest_of(world, &city.id).is_none();
        let defended = kept.filter(|_| awake).and_then(|k| k.get(&city.id));
        // Awake, but not to its defence this tick: it woke after it (#1892).
        if kept.is_some() && awake && defended.is_none() {
            continue;
        }
        let target = defended.map_or(target, |k| k.keeps.max(target));
        let party: HashSet<String> =
            founding_party(world.city_plans.get(&city.id)).into_iter().collect();
        let adults: Vec<usize> =
            grown.into_iter().filter(|&i| !party.contains(&world.residents[i].id)).collect();
        let standing: Vec<&str> = free_soldiers(world, city, &adults)
            .into_iter()
            .map(|i| &world.residents[i])
            .filter(|r| {
                r.order.is_none() && !is_at((r.x as i32, r.y as i32), placed(store), MAP_SIZE)
            })
            .map(|r| r.id.as_str())
            .filter(|id| defended.is_none_or(|k| k.free.iter().any(|f| f == id)))
            .collect();
        if standing.len() as f64 > target {
            out.push(InvariantViolation {
                invariant: "npc-soldiers-stand-down".into(),
                message: format!(
                    "{} has {} soldiers standing with nothing to do, keeps {target}",
                    city.id,
                    standing.len()
                ),
                entity_ids: std::iter::once(city.id.clone())
                    .chain(standing.iter().map(|s| s.to_string()))
                    .collect(),
            });
        }
    }
    out
}

/// Those of a city's free soldiers (`free_soldiers`) its posts put on its town hall (`soldier_posts`),
/// in order of id; none in a city that stands no posts.
pub(super) fn on_its_hall(world: &WorldState, city: &City, free: &[usize]) -> Vec<String> {
    let Some(hall) = town_hall_of(world, city).map(placed) else {
        return Vec::new();
    };
    let mut on: Vec<String> = soldier_posts(world, city, free, MAP_SIZE, None)
        .into_iter()
        .filter(|(_, post)| is_at(post.at, hall, MAP_SIZE))
        .map(|(id, _)| id)
        .collect();
    on.sort();
    on
}

/// With more armed `adults` than the `target` soldiers it keeps, an NPC city stands the extra down
/// (`CONTEXT.md`: Soldiers in peace): first those free and walking to `storage` already, such as a
/// smith carrying the smithy's weapons there, then those free on a post, archers last, by id from
/// the last, never those its posts put on its town hall (`soldier_posts`, the first `target` of
/// them); a city that stands no posts leaves `NPC_SOLDIERS_ON_HALL` of them, at most `target`.
/// (#1892: it kept a number back, not those on the hall, so with its archers kept it stood down all
/// its others, and its pass sent the last of them, still armed on the way to the storage, to the
/// hall nobody then held.) One standing down walks to the storage and there puts their weapons,
/// armour and Arrows into it, and is a spare hand again at the city's next pass. Those on a round,
/// escorting, training, teaching, on alarm, fighting or about anything else stay soldiers for now.
/// Only orders a Player could give (ADR 0002). Returns those standing down, and the ids of all it
/// could choose from.
pub(super) fn stand_down(
    world: &mut WorldState,
    city: &City,
    adults: &[usize],
    soldiers: &[usize],
    target: f64,
    storage: Option<usize>,
) -> (Vec<usize>, Vec<String>) {
    let Some(st) = storage else { return Default::default() };
    let extra = soldiers.len() as f64 - target;
    if extra < 1.0 {
        return Default::default();
    }
    let (sx, sy) = (world.buildings[st].x, world.buildings[st].y);
    let to_store = |r: &Resident| matches!(&r.order, Some(ResidentOrder::WalkTo(w)) if w.target.x == sx && w.target.y == sy);
    let posted = free_soldiers(world, city, adults);
    let keeps = NPC_SOLDIERS_ON_HALL.min(target) as usize;
    let mut on_hall = on_its_hall(world, city, &posted);
    // The first by id, as the posts go: one keeping fewer than the hall takes holds it alone.
    on_hall.truncate(keeps);
    let mut free: Vec<usize> = posted
        .into_iter()
        .filter(|&i| {
            let r = &world.residents[i];
            r.order.is_none() || to_store(r)
        })
        .collect();
    free.sort_by(|&a, &b| {
        let (ra, rb) = (&world.residents[a], &world.residents[b]);
        (!to_store(ra), is_npc_archer(ra))
            .cmp(&(!to_store(rb), is_npc_archer(rb)))
            .then_with(|| rb.id.cmp(&ra.id))
    });
    let could = free.iter().map(|&i| world.residents[i].id.clone()).collect();
    let hold = if on_hall.is_empty() { keeps } else { 0 };
    free.retain(|&i| !on_hall.contains(&world.residents[i].id));
    let hold = hold.min(free.len());
    let most = (extra as usize).min(free.len() - hold);
    let chosen: Vec<usize> = free.into_iter().take(most).collect();
    for &i in &chosen {
        let r = &world.residents[i];
        if r.order.is_some() {
            continue;
        }
        if !is_at(tile(world, i), placed(&world.buildings[st]), MAP_SIZE) {
            walk_to(&mut world.residents[i], (sx, sy));
            continue;
        }
        let gear = gear_of(&r.carried);
        if !gear.is_empty() {
            let to = GoodsSpot::Storage { storage_id: world.buildings[st].id.clone() };
            world.residents[i].order = Some(ResidentOrder::Drop(DropOrder { to, goods: gear }));
        }
    }
    (chosen, could)
}
