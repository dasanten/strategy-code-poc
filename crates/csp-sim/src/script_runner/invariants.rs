//! The invariants of running scripts and of what the default scripts do (ADR 0004).

use std::collections::{HashMap, HashSet};

use csp_shared::balance::SCRIPT_STEP_BUDGET;
use csp_shared::world::{Resident, ResidentOrder, Task, WorldState};
use serde_json::Value as Json;

use crate::queries::building::road_line;
use crate::sight::InvariantViolation;
use crate::workplace_settings::{work_script_id, work_settings_of};

use super::{keep_memory, memory_object, AsWorkHost, ScriptHost};

/// Invariant (`works-by-work-script`): a resident working by a workplace's settings runs its
/// current work script (`runsWorkScript`).
pub(super) fn runs_work_script(
    host: &dyn ScriptHost,
    world: &WorldState,
    realm_id: &str,
    user_id: u64,
    resident_id: &str,
    from: &str,
    script_id: u64,
) -> Vec<InvariantViolation> {
    let settings = work_settings_of(world, realm_id, from);
    if host.default_script(user_id, Task::Work).is_none()
        || Some(script_id) == settings.and_then(|s| s.script_id)
    {
        return Vec::new();
    }
    if script_id == work_script_id(&AsWorkHost(host), user_id, settings) {
        return Vec::new();
    }
    vec![InvariantViolation {
        invariant: "works-by-work-script".into(),
        message: format!("{resident_id} works {from} by its settings but runs script {script_id}"),
        entity_ids: vec![resident_id.to_string(), from.to_string()],
    }]
}

/// Invariant (`running-scripts-sound`, ADR 0004): every running script names a script (or a
/// task, for its default), keeps plain memory within `SCRIPT_MEMORY_MAX`, has logged no trouble
/// and kept no error from the future, and used no more steps than its budget.
pub fn running_scripts_sound(world: &WorldState) -> Vec<InvariantViolation> {
    let mut out = Vec::new();
    let holders = world
        .residents
        .iter()
        .map(|r| ("resident", &r.id, r.script.as_ref()))
        .chain(world.armies.iter().map(|a| ("army", &a.id, a.script.as_ref())));
    let tick = world.tick as f64;
    for (what, id, s) in holders {
        let Some(s) = s else { continue };
        let mut fail = |m: String| {
            out.push(InvariantViolation {
                invariant: "running-scripts-sound".into(),
                message: format!("{what} {id} {m}"),
                entity_ids: vec![id.clone()],
            })
        };
        // 0 only while it runs a task's default without a script of the Player's.
        if s.script_id == 0 && s.task.is_none() {
            fail(format!("runs script {}", s.script_id));
        }
        match keep_memory(&memory_object(&s.memory)) {
            Err(why) => fail(format!("keeps memory it can't: {why}")),
            Ok(kept) => {
                if Json::Object(kept) != Json::Object(s.memory.clone()) {
                    fail("keeps memory that is not plain data".into());
                }
            }
        }
        for at in [s.error_logged_at, s.budget_logged_at].into_iter().flatten() {
            if at > tick {
                fail(format!(
                    "logged script trouble at tick {}, after {}",
                    csp_lang::js::number_to_string(at),
                    world.tick
                ));
            }
        }
        if let Some(e) = s.last_error.as_ref().filter(|e| e.tick > tick) {
            fail(format!(
                "kept an error from tick {}, after {}",
                csp_lang::js::number_to_string(e.tick),
                world.tick
            ));
        }
        if let Some(used) = s.last_run.as_ref().map(|l| l.steps) {
            if !(used.fract() == 0.0 && (0.0..=SCRIPT_STEP_BUDGET).contains(&used)) {
                fail(format!(
                    "used {} steps, outside its budget of {}",
                    csp_lang::js::number_to_string(used),
                    csp_lang::js::number_to_string(SCRIPT_STEP_BUDGET)
                ));
            }
        }
    }
    out
}

/// The residents counted whose script memory has `away` set, by the `key` in their memory they
/// share, where more than one share it (`oneAwayAtATime`).
// all: checked for an invariant.
pub(super) fn one_away_at_a_time(
    world: &WorldState,
    counts: &dyn Fn(&Resident) -> bool,
    key: &str,
    away: &str,
) -> Vec<(String, Vec<String>)> {
    let mut by_key: Vec<(String, Vec<String>)> = Vec::new();
    for r in &world.residents {
        let Some(s) = &r.script else { continue };
        let Some(at) = s.memory.get(key).and_then(Json::as_str) else { continue };
        if s.memory.get(away).is_none_or(Json::is_null) || !counts(r) {
            continue;
        }
        match by_key.iter_mut().find(|(k, _)| k == at) {
            Some((_, ids)) => ids.push(r.id.clone()),
            None => by_key.push((at.to_string(), vec![r.id.clone()])),
        }
    }
    by_key.into_iter().filter(|(_, ids)| ids.len() > 1).collect()
}

/// Invariant (`one-carrier-at-a-time`): at most one resident of a workplace is away carrying its
/// output at once, among those running the Work default as the game ships it.
pub fn one_carrier_at_a_time(
    world: &WorldState,
    counts: &dyn Fn(&Resident) -> bool,
) -> Vec<InvariantViolation> {
    one_away_at_a_time(world, counts, "workplaceId", "carry")
        .into_iter()
        .map(|(place, ids)| InvariantViolation {
            invariant: "one-carrier-at-a-time".into(),
            message: format!(
                "{} residents carry {place}'s output at once: {}",
                ids.len(),
                ids.join(", ")
            ),
            entity_ids: std::iter::once(place).chain(ids).collect(),
        })
        .collect()
}

/// Invariant (`one-fetcher-at-a-time`): at most one resident building a site is away fetching
/// its materials at once, among those running the Build default as the game ships it.
pub fn one_fetcher_at_a_time(
    world: &WorldState,
    counts: &dyn Fn(&Resident) -> bool,
) -> Vec<InvariantViolation> {
    one_away_at_a_time(world, counts, "siteId", "fetch")
        .into_iter()
        .map(|(site, ids)| InvariantViolation {
            invariant: "one-fetcher-at-a-time".into(),
            message: format!(
                "{} residents fetch materials for {site} at once: {}",
                ids.len(),
                ids.join(", ")
            ),
            entity_ids: std::iter::once(site).chain(ids).collect(),
        })
        .collect()
}

/// Invariant (`one-input-fetcher-at-a-time`): at most one resident of a smelter, mint or smithy
/// is away fetching its inputs at once, among those running the Work default as shipped.
pub fn one_input_fetcher_at_a_time(
    world: &WorldState,
    counts: &dyn Fn(&Resident) -> bool,
) -> Vec<InvariantViolation> {
    one_away_at_a_time(world, counts, "workplaceId", "input")
        .into_iter()
        .map(|(place, ids)| InvariantViolation {
            invariant: "one-input-fetcher-at-a-time".into(),
            message: format!(
                "{} residents fetch {place}'s inputs at once: {}",
                ids.len(),
                ids.join(", ")
            ),
            entity_ids: std::iter::once(place).chain(ids).collect(),
        })
        .collect()
}

/// What a default script keeps in memory once it knows its target (`TARGET_KNOWN`).
pub(super) fn target_known(
    task: Task,
) -> Option<(&'static str, &'static [&'static str], &'static str)> {
    Some(match task {
        Task::Work => ("workers-have-a-workplace", &["workplaceId"], "Work without a workplace"),
        Task::Build => ("builders-have-a-site", &["building", "at"], "Build without a site"),
        Task::Haul => {
            ("haulers-have-a-route", &["to", "carriageId"], "Haul without a route or carriage")
        }
        Task::BuildLine => ("line-builders-have-a-line", &["line"], "Build line without a line"),
        Task::TearDown
        | Task::Repair
        | Task::Breed
        | Task::FeedStable
        | Task::Defend
        | Task::Train
        | Task::Explore
        | Task::Alarm
        | Task::Gather
        | Task::Research => return None,
    })
}

/// Invariant (`defaultsHaveATarget`): a resident running the Work, Build, Haul or Build line
/// default as the game ships it knows its target once it has run: for Build, a site or the
/// building it repairs.
pub fn defaults_have_a_target(
    world: &WorldState,
    task_of: &dyn Fn(&Resident) -> Option<Task>,
) -> Vec<InvariantViolation> {
    let mut out = Vec::new();
    for r in &world.residents {
        let Some(s) = &r.script else { continue };
        let Some((invariant, keys, without)) = task_of(r).and_then(target_known) else { continue };
        let known = |k: &str| s.memory.get(k).is_some_and(|v| !v.is_null());
        if keys.iter().all(|k| known(k)) {
            continue;
        }
        // With nothing to build, the Build default repairs (`CONTEXT.md`: Repairing): the
        // building it repairs is its target then.
        if task_of(r) == Some(Task::Build) && known("repairId") {
            continue;
        }
        out.push(InvariantViolation {
            invariant: invariant.into(),
            message: format!("{} runs {without}", r.id),
            entity_ids: vec![r.id.clone()],
        });
    }
    out
}

pub(super) fn memory_tile(v: Option<&Json>) -> Option<(f64, f64)> {
    let v = v?.as_object()?;
    Some((v.get("x")?.as_f64()?, v.get("y")?.as_f64()?))
}

/// Invariant (`lineBuildersOnTheirLine`): a resident running the Build line default as shipped
/// builds only on their line.
pub fn line_builders_on_their_line(
    world: &WorldState,
    task_of: &dyn Fn(&Resident) -> Option<Task>,
    size: i32,
) -> Vec<InvariantViolation> {
    let mut out = Vec::new();
    for r in &world.residents {
        let Some(s) = &r.script else { continue };
        if task_of(r) != Some(Task::BuildLine) {
            continue;
        }
        let Some(line) = s.memory.get("line").filter(|v| !v.is_null()) else { continue };
        let (Some(from), Some(to)) = (memory_tile(line.get("from")), memory_tile(line.get("to")))
        else {
            continue;
        };
        let tiles: HashSet<(i32, i32)> =
            road_line((from.0 as i32, from.1 as i32), (to.0 as i32, to.1 as i32), size)
                .into_iter()
                .collect();
        let took = memory_tile(s.memory.get("at"));
        let builds = match &r.order {
            Some(ResidentOrder::Build(o)) => Some((o.at.x, o.at.y)),
            _ => None,
        };
        let building = line.get("building").and_then(Json::as_str).unwrap_or_default();
        for (what, t) in [("took", took), ("builds on", builds)] {
            let Some(t) = t else { continue };
            if tiles.contains(&(t.0 as i32, t.1 as i32)) {
                continue;
            }
            out.push(InvariantViolation {
                invariant: "line-builders-on-their-line".into(),
                message: format!(
                    "{} {what} ({}, {}), off their {building} line",
                    r.id,
                    csp_lang::js::number_to_string(t.0),
                    csp_lang::js::number_to_string(t.1)
                ),
                entity_ids: vec![r.id.clone()],
            });
        }
    }
    out
}

/// Invariant (`lineBuildersApart`): residents of one realm running the Build line default as
/// shipped on the same line never take the same tile.
pub fn line_builders_apart(
    world: &WorldState,
    task_of: &dyn Fn(&Resident) -> Option<Task>,
) -> Vec<InvariantViolation> {
    let mut out = Vec::new();
    let mut took: HashMap<String, String> = HashMap::new();
    for r in &world.residents {
        let Some(s) = &r.script else { continue };
        if task_of(r) != Some(Task::BuildLine) {
            continue;
        }
        let (Some(line), Some(at)) =
            (s.memory.get("line").filter(|v| !v.is_null()), memory_tile(s.memory.get("at")))
        else {
            continue;
        };
        let org = r.owner.as_deref().or(r.city_id.as_deref()).unwrap_or("null");
        let key = format!("{org}|{}|{},{}", line, at.0, at.1);
        match took.get(&key) {
            None => {
                took.insert(key, r.id.clone());
            }
            Some(other) => out.push(InvariantViolation {
                invariant: "line-builders-apart".into(),
                message: format!(
                    "{other} and {} both took ({}, {}) of their {} line",
                    r.id,
                    csp_lang::js::number_to_string(at.0),
                    csp_lang::js::number_to_string(at.1),
                    line.get("building").and_then(Json::as_str).unwrap_or_default()
                ),
                entity_ids: vec![other.clone(), r.id.clone()],
            }),
        }
    }
    out
}
