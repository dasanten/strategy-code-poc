//! Running a script as a resident's or an army's order (`CONTEXT.md`: Running a script, Memory,
//! Step budget).
//!
//! The run-script order sets `Resident.script` or `Army.script`. Each tick, before the world
//! steps, every running script's active version runs once with its memory and the game API bound
//! for its resident or army ([`crate::script_bindings`]). What it requests is applied as UI orders
//! are: an action sets the resident's or army's built-in order, which carries on over the next
//! ticks while the script keeps running. Any other order from the Player ends the script
//! (`OrderQueue`).

mod invariants;
mod npc;
mod orders;
mod run;
mod task;
mod waiting;

use std::cell::RefCell;
use std::sync::Arc;

use csp_lang::interpreter::{RunOptions, ValueLimits};
use csp_lang::{plain_value, script_params, NotPlain, Object, Value};
use csp_shared::balance::{
    SCRIPT_LOG_INTERVAL, SCRIPT_MAX_CALL_DEPTH, SCRIPT_MEMORY_MAX, SCRIPT_VALUE_LIMITS,
};
use csp_shared::protocol::SeenEntity;
use csp_shared::world::{
    OrderRequest, RealmEventWhat, RunningScript, ScriptMemory, Task, WorldState,
};
use serde_json::{json, Map, Value as Json};

use crate::alarms::{back_to_outsider_alarm, on_to_next_attacker};
use crate::defence::resume_interrupted;
use crate::events::record_event;
use crate::order_sender::OrderSender;
use crate::queue::field_str;
use crate::script_params::start_params_problem;
use crate::scripts::RunnableScript;
use crate::sight::entities_in_sight;
use crate::tick::ScriptErrorWhere;
use crate::workplace_settings::WorkSettingsHost;
use crate::world_index::{resident_by_id, resident_index, WorldIndex};

pub use self::invariants::{
    defaults_have_a_target, line_builders_apart, line_builders_on_their_line,
    one_carrier_at_a_time, one_fetcher_at_a_time, one_input_fetcher_at_a_time,
    running_scripts_sound,
};
pub use self::npc::run_npc_scripts;
pub use self::orders::{
    ArmyRunScriptOrder, RunScriptOrder, SetAlarmScriptOrder, SetDefenceScriptOrder,
    ARMY_RUN_SCRIPT_META, RUN_SCRIPT_META, SET_ALARM_SCRIPT_META, SET_DEFENCE_SCRIPT_META,
};
pub use self::run::ScriptRunner;
pub use self::task::{DefaultScriptHost, TaskOrder, TASK_META};
pub use self::waiting::Waiting;

/// What running scripts needs from outside the world (`ScriptHost`): the script library and the
/// Players.
pub trait ScriptHost {
    /// The script's Player and active version; `None` once the script is deleted.
    fn script(&self, script_id: u64) -> Option<RunnableScript>;
    /// The Player as an order's sender; `None` if there is no such account.
    fn sender(&self, user_id: u64) -> Option<OrderSender>;
    /// Whether the Player has explored a tile.
    fn explored(&self, user_id: u64, x: i32, y: i32) -> bool;
    /// The map's regions (`MapTerrain::regions`), for a tile view's `region` and `regionKind`;
    /// without them those are `null`.
    fn regions(&self, _seed: i64) -> Option<&crate::regions::Regions> {
        None
    }
    /// The id of the Player's version of a task's default script; without it such a script ends.
    fn default_script(&self, _user_id: u64, _task: Task) -> Option<u64> {
        None
    }
    /// Where an error of the game's own while running scripts is reported (ADR 0004).
    fn script_error(&self, _world: &WorldState, _error: &str, _at: &ScriptErrorWhere) {}
}

/// A host as the work-settings rules see it.
struct AsWorkHost<'h>(&'h dyn ScriptHost);

impl WorkSettingsHost for AsWorkHost<'_> {
    fn script(&self, script_id: u64) -> Option<RunnableScript> {
        self.0.script(script_id)
    }
    fn default_script(&self, user_id: u64, task: Task) -> u64 {
        self.0.default_script(user_id, task).unwrap_or(0)
    }
}

fn num(v: Option<&Json>) -> Option<f64> {
    v.and_then(Json::as_f64)
}

/// A whole number of zero or more as a script id.
fn script_id_of(v: Option<&Json>) -> Option<u64> {
    num(v).filter(|n| n.fract() == 0.0 && *n >= 0.0).map(|n| n as u64)
}

/// A reason the sender can't run script `scriptId`, if any (`badScript`).
fn bad_script(
    host: &dyn ScriptHost,
    sender: &OrderSender,
    script_id: Option<&Json>,
) -> Option<String> {
    let script = num(script_id).filter(|n| n.fract() == 0.0).and_then(|n| {
        if n >= 0.0 {
            host.script(n as u64)
        } else {
            None
        }
    });
    match script {
        Some(s) if s.user_id == sender.user_id => None,
        _ => Some("not one of your scripts with a version that can run".into()),
    }
}

/// Why the param values an order starting script `scriptId` gives don't fit its `param` lines
/// (`paramsProblem`); none given always fit.
fn params_problem(
    host: &dyn ScriptHost,
    world: &WorldState,
    realm_id: &str,
    script_id: Option<&Json>,
    params: Option<&Json>,
) -> Option<String> {
    let params = params?;
    let Some(source) = script_id_of(script_id).and_then(|id| host.script(id)).map(|s| s.source)
    else {
        return Some("not one of your scripts with a version that can run".into());
    };
    start_params_problem(world, realm_id, &script_params(&source), Some(params))
}

fn ordered_index(world: &WorldState, order: &OrderRequest) -> Option<usize> {
    resident_index(world, field_str(order, "residentId")?)
}

fn running(script_id: u64, memory: ScriptMemory) -> RunningScript {
    serde_json::from_value(json!({ "scriptId": script_id, "memory": memory }))
        .expect("a running script")
}

/// A resident or an army running a script (`Runner`).
#[derive(Clone)]
struct Runner {
    id: String,
    name: String,
    army: bool,
}

impl Runner {
    fn by(&self) -> (Option<String>, Option<String>) {
        if self.army {
            (None, Some(self.id.clone()))
        } else {
            (Some(self.id.clone()), None)
        }
    }

    fn script<'w>(&self, world: &'w WorldState) -> Option<&'w RunningScript> {
        if self.army {
            world.armies.iter().find(|a| a.id == self.id)?.script.as_ref()
        } else {
            resident_by_id(world, &self.id)?.script.as_ref()
        }
    }

    fn script_mut<'w>(&self, world: &'w mut WorldState) -> Option<&'w mut RunningScript> {
        if self.army {
            world.armies.iter_mut().find(|a| a.id == self.id)?.script.as_mut()
        } else {
            crate::world_index::resident_index(world, &self.id[..])
                .map(|i| &mut world.residents[i])?
                .script
                .as_mut()
        }
    }

    fn clear_script(&self, world: &mut WorldState) {
        if self.army {
            if let Some(a) = world.armies.iter_mut().find(|a| a.id == self.id) {
                a.script = None;
            }
        } else if let Some(r) =
            crate::world_index::resident_index(world, &self.id[..]).map(|i| &mut world.residents[i])
        {
            r.script = None;
        }
    }
}

fn limits() -> ValueLimits {
    ValueLimits {
        max_string_length: SCRIPT_VALUE_LIMITS.max_string_length as usize,
        max_list_length: SCRIPT_VALUE_LIMITS.max_list_length as usize,
        max_object_keys: SCRIPT_VALUE_LIMITS.max_object_keys as usize,
    }
}

fn options(steps: u64) -> RunOptions {
    RunOptions { steps, max_call_depth: SCRIPT_MAX_CALL_DEPTH as u32, limits: limits() }
}

/// A script's memory after a run as plain data to keep, or why it can't be kept
/// (`keepMemory`); then the memory from before the run stays.
// A JSON value: a memory that is no object, whatever its shape, is kept empty.
#[allow(clippy::wildcard_enum_match_arm)]
pub fn keep_memory(memory: &Object) -> Result<ScriptMemory, String> {
    match plain_value(&Value::Object(memory.clone()), SCRIPT_MEMORY_MAX as usize) {
        Ok(p) => Ok(match p.value {
            Json::Object(m) => m,
            _ => Map::new(),
        }),
        Err(NotPlain::Function) => {
            Err("Memory can’t keep functions; this tick’s changes were dropped".into())
        }
        Err(NotPlain::Cycle) => {
            Err("Memory can’t keep something that holds itself; this tick’s changes were dropped"
                .into())
        }
        Err(NotPlain::Size) => Err(format!(
            "Memory can keep at most {} characters; this tick’s changes were dropped",
            csp_lang::js::number_to_string(SCRIPT_MEMORY_MAX)
        )),
    }
}

/// A memory as a fresh script value to run with (`structuredClone(running.memory)`).
// A script value: one that is no object, whatever its kind, runs as an empty memory.
#[allow(clippy::wildcard_enum_match_arm)]
fn memory_object(memory: &ScriptMemory) -> Object {
    match Value::from_json(&Json::Object(memory.clone())) {
        Value::Object(o) => o,
        _ => Object::new(),
    }
}

/// A resident's script called `end()` (`endScript`): it ends and they stand idle. A defence or
/// Alarm script hands back to what it interrupted. True when it goes on as the same script (the
/// Alarm default on to the next attacker, on a map of `size` tiles when given, or an Alarm script
/// back on an outsider alarm).
fn end_script(world: &mut WorldState, resident_id: &str, size: Option<i32>) -> bool {
    let Some(i) = resident_index(world, &resident_id) else { return false };
    if size.is_some_and(|size| on_to_next_attacker(world, i, size)) {
        return true;
    }
    if back_to_outsider_alarm(&mut world.residents[i]) {
        return true;
    }
    if resume_interrupted(world, i) {
        return false;
    }
    let r = &mut world.residents[i];
    r.script = None;
    r.order = None;
    false
}

/// A script that can't run any more stops (`stopScript`); a resident's defence script hands back
/// to what it interrupted, as on `end()`.
fn stop_script(world: &mut WorldState, r: &Runner) {
    if !r.army {
        if let Some(i) = resident_index(world, &r.id) {
            if resume_interrupted(world, i) {
                return;
            }
        }
    }
    r.clear_script(world);
}

/// What an error of the game's own says, short enough for the realm log (`errorMessage`).
fn error_message(text: &str) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    if units.len() > 200 {
        format!("{}…", String::from_utf16_lossy(&units[..199]))
    } else {
        text.to_string()
    }
}

fn script_error_event(
    r: &Runner,
    script_id: u64,
    message: String,
    at: Option<(u32, u32)>,
) -> RealmEventWhat {
    let (resident_id, army_id) = r.by();
    RealmEventWhat::ScriptError {
        name: r.name.clone(),
        script_id,
        message,
        line: at.map(|a| f64::from(a.0)),
        column: at.map(|a| f64::from(a.1)),
        resident_id,
        army_id,
    }
}

fn out_of_steps_event(r: &Runner, script_id: u64, realm: bool) -> RealmEventWhat {
    let (resident_id, army_id) = r.by();
    RealmEventWhat::ScriptOutOfSteps {
        name: r.name.clone(),
        script_id,
        realm,
        resident_id,
        army_id,
    }
}

#[derive(Clone, Copy)]
enum LoggedAt {
    Error,
    Budget,
}

/// Writes a script's trouble into the realm log, at most once every `SCRIPT_LOG_INTERVAL` ticks
/// for each resident or army and kind of trouble (`logLimited`).
fn log_limited(
    world: &mut WorldState,
    realm_id: &str,
    r: &Runner,
    at: LoggedAt,
    what: RealmEventWhat,
) {
    let tick = world.tick as f64;
    let Some(running) = r.script_mut(world) else { return };
    let last = match at {
        LoggedAt::Error => &mut running.error_logged_at,
        LoggedAt::Budget => &mut running.budget_logged_at,
    };
    if last.is_some_and(|l| tick - l < SCRIPT_LOG_INTERVAL) {
        return;
    }
    *last = Some(tick);
    record_event(world, Some(realm_id), what);
}

/// A seen thing's list for callers that want all of a side's sight at once.
pub fn seen_by(world: &WorldState, size: i32, side: &str) -> Arc<Vec<SeenEntity>> {
    let index = WorldIndex::new(world, size);
    entities_in_sight(world, &index, Some(side), None)
}

#[cfg(test)]
mod build_line_tests;
#[cfg(test)]
pub(crate) mod default_host;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod working_site_tests;

thread_local! {
    /// The params each script source declares (`scriptParams`), by source. Reading them parses
    /// the source; a source's params never change, and every resident running it reads them
    /// every tick, so each source is read once. Looking a source up hashes all of it, so with
    /// `FxHash` (T89.6).
    static SOURCE_PARAMS: RefCell<rustc_hash::FxHashMap<String, Arc<Vec<csp_lang::ParamInfo>>>> =
        RefCell::default();
}

/// `script_params(source)`, read once per source (`SOURCE_PARAMS`).
fn params_of(source: &str) -> Arc<Vec<csp_lang::ParamInfo>> {
    SOURCE_PARAMS.with(|p| {
        if let Some(found) = p.borrow().get(source) {
            return found.clone();
        }
        let params = Arc::new(script_params(source));
        p.borrow_mut().insert(source.to_string(), params.clone());
        params
    })
}
