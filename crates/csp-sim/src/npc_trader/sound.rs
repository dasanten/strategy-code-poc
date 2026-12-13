//! The invariant of the NPC cities' traders (`npc_traders_sound`).

use std::collections::HashSet;

use csp_shared::world::{CityJobKind, WorldState};

use super::traders_wanted;
use crate::queries::city::city_residents;
use crate::queries::names::good_name;
use crate::queries::residents::is_armed;
use crate::queries::warehouse::in_hqs_inner_ring;
use crate::sight::InvariantViolation;
use crate::world_index::{building_by_id, city_by_id, resident_by_id};

/// Invariant `npc-traders-sound` (`CONTEXT.md`: NPC trader; ADR 0004), on a map of `size` tiles.
pub fn npc_traders_sound(world: &WorldState, size: i32) -> Vec<InvariantViolation> {
    let mut out = Vec::new();
    let tick = world.tick as f64;
    for (city_id, plan) in &world.city_plans {
        let jobbed: Vec<&String> = plan
            .jobs
            .iter()
            .filter(|(_, j)| j.kind == CityJobKind::Trade)
            .map(|(id, _)| id)
            .collect();
        let runs = plan.traders.as_deref().unwrap_or(&[]);
        let on_run: HashSet<&String> = runs.iter().map(|t| &t.resident_id).collect();
        let city = city_by_id(world, city_id);
        let mut push = |message: String, ids: Vec<String>| {
            out.push(InvariantViolation {
                invariant: "npc-traders-sound".into(),
                message,
                entity_ids: ids,
            })
        };
        if jobbed.iter().any(|id| !on_run.contains(id)) || on_run.len() < runs.len() {
            let names: Vec<&str> = jobbed.iter().map(|s| s.as_str()).collect();
            let run_names: Vec<&str> = runs.iter().map(|t| t.resident_id.as_str()).collect();
            let mut ids = vec![city_id.clone()];
            ids.extend(jobbed.iter().map(|s| s.to_string()));
            push(
                format!(
                    "{city_id} plans traders {}, with runs for {}",
                    names.join(", "),
                    run_names.join(", ")
                ),
                ids,
            );
        }
        if let Some(city) = city {
            if runs.iter().any(|t| t.since == tick) && runs.len() > traders_wanted(world, city) + 1
            {
                let mut ids = vec![city_id.clone()];
                ids.extend(on_run.iter().map(|s| s.to_string()));
                push(
                    format!(
                        "{city_id} sent a trader with {} out, for {} residents",
                        runs.len(),
                        city_residents(world, &city.id).len()
                    ),
                    ids,
                );
            }
        }
        for t in runs {
            if let Some(o) = &t.offer {
                if ![o.times, o.units].iter().all(|n| n.fract() == 0.0 && *n > 0.0) {
                    push(
                        format!(
                            "{city_id}'s trader goes to {} {} times for {} {}",
                            o.offer_id,
                            o.times,
                            o.units,
                            good_name(o.pays)
                        ),
                        vec![city_id.clone(), t.resident_id.clone(), o.offer_id.clone()],
                    );
                }
            }
            let to = t.warehouse_id.as_ref().and_then(|id| building_by_id(world, id));
            if let Some(b) = to.filter(|b| in_hqs_inner_ring(world, b, size)) {
                push(
                    format!("{city_id}'s trader goes to {}, inside the HQ's inner ring", b.id),
                    vec![city_id.clone(), t.resident_id.clone(), b.id.clone()],
                );
            }
            if city.is_some_and(|c| c.trade_org.is_some()) {
                push(
                    format!("{city_id}, the Trade Organization's, sends trader {}", t.resident_id),
                    vec![city_id.clone(), t.resident_id.clone()],
                );
            }
            let Some(r) = resident_by_id(world, &t.resident_id).filter(|r| r.health > 0.0) else {
                continue;
            };
            if r.city_id.as_ref() != Some(city_id) || r.owner.is_some() || is_armed(r) {
                let what = if is_armed(r) { "armed" } else { "not of the city" };
                push(
                    format!("{city_id}'s trader {} is {what}", r.id),
                    vec![city_id.clone(), r.id.clone()],
                );
            }
        }
    }
    out
}
