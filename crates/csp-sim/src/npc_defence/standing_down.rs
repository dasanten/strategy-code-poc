//! What `npc-soldiers-stand-down` checks of the soldiers an NPC city keeps.

use std::collections::{HashMap, HashSet};

use csp_shared::balance::MAP_SIZE;
use csp_shared::footprint::is_at;
use csp_shared::world::{BuildingKind, WorldState};

use crate::npc_founding::founding_party;
use crate::npc_posts::free_soldiers;
use crate::queries::alliance::contract_of;
use crate::queries::names::placed;
use crate::queries::npc_trade::npc_city_soldier_target;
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
