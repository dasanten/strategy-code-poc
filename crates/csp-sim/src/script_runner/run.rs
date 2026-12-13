//! Running every script once a tick, realm by realm, each with its step budget (`runAll`).

use crate::world_index::resident_index;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use csp_lang::interpreter::{run, RunResult};
use csp_lang::{parse, Program};
use csp_shared::balance::SCRIPT_STEP_BUDGET;
use csp_shared::terrain::TerrainMap;
use csp_shared::world::{
    AlarmScriptId, OutOfSteps, RealmEventWhat, Resident, ScriptRunError, ScriptRunSteps, Task,
    WorldState,
};
use serde_json::Value as Json;

use crate::alarms::runs_npc_alarm;
use crate::defence::resume_interrupted;
use crate::events::record_event;
use crate::order_sender::OrderSender;
use crate::orders::{OrderKind, OrderKinds};
use crate::queries::residents::is_down;
use crate::resting::changes::{self, By};
use crate::script_bindings::{
    army_script_requests_sound, bind_script, script_requests_sound, ScriptContext,
};
use crate::script_log::add_to_script_log;
use crate::script_params::{param_values, script_params_sound, ParamWithValue};
use crate::sight::{
    building_in_sight, entities_in_sight, places_in_sight, sight_of, InvariantViolation, SightCache,
};
use crate::tick::{RunScripts, Scratch, ScriptErrorWhere};
use crate::workplace_settings::{with_work_settings, work_settings_of};

use super::invariants::{
    defaults_have_a_target, line_builders_apart, line_builders_on_their_line,
    one_carrier_at_a_time, one_fetcher_at_a_time, one_input_fetcher_at_a_time,
    running_scripts_sound, runs_work_script,
};
use super::waiting::Waiting;
use super::{
    end_script, error_message, keep_memory, log_limited, memory_object, num, options,
    out_of_steps_event, params_of, script_error_event, stop_script, LoggedAt, Runner, ScriptHost,
};

/// Runs every resident's and army's script once a tick (`ScriptRunner`). Keeps parsed scripts
/// between ticks.
pub struct ScriptRunner {
    terrain: Arc<TerrainMap>,
    host: Arc<dyn ScriptHost + Send + Sync>,
    kinds: OrderKinds,
    programs: HashMap<u64, (String, Arc<Program>)>,
    waiting: Waiting,
    /// The scripts that ran the last `run_all`, waiting ones left out: for tick
    /// health (ADR 0004).
    pub runs: usize,
}

impl ScriptRunner {
    pub fn new(
        terrain: Arc<TerrainMap>,
        host: Arc<dyn ScriptHost + Send + Sync>,
        kinds: OrderKinds,
    ) -> Self {
        ScriptRunner {
            terrain,
            host,
            kinds,
            programs: HashMap::new(),
            waiting: Waiting::default(),
            runs: 0,
        }
    }

    /// Runs the scripts and applies what they requested (`runAll`). Realm by realm, each script
    /// gets `SCRIPT_STEP_BUDGET` steps; a realm has no budget of its own (Daniel, 2026-11-17).
    /// Who goes first rotates with the tick. With `check`, returns the invariant violations found.
    pub fn run_all(
        &mut self,
        world: &mut WorldState,
        scratch: &mut Scratch,
        check: bool,
    ) -> Vec<InvariantViolation> {
        let mut out = Vec::new();
        let size = self.terrain.size;
        self.waiting = std::mem::take(&mut scratch.waiting);
        let mut by_realm: HashMap<String, Vec<Runner>> = HashMap::new();
        // The residents whose scripts the realms run, waiting or not.
        let mut commanded: Vec<String> = Vec::new();
        for i in crate::awake::resident_indices(world) {
            if world.residents[i].script.is_none() {
                continue;
            }
            // Down, they run nothing (`CONTEXT.md`: Down).
            if is_down(world.residents[i].down_until) {
                world.residents[i].script = None;
                world.residents[i].interrupted = None;
                continue;
            }
            let realm_id = {
                let r = &world.residents[i];
                scratch.index(world, size).commander_of(world, &r.id, r.owner.as_deref())
            };
            match realm_id {
                None => {
                    // An NPC city runs its residents' game defaults itself (`runNpcScripts`).
                    if runs_npc_alarm(world, &world.residents[i]) {
                        continue;
                    }
                    // Nobody runs their defence or Alarm script any more: what it interrupted goes on.
                    while resume_interrupted(world, i) {}
                    let r = &mut world.residents[i];
                    let keep = r
                        .script
                        .as_ref()
                        .is_some_and(|s| s.task.is_some() && s.script_id == 0 && r.owner.is_none());
                    if !keep {
                        r.script = None;
                    }
                }
                Some(realm_id) => {
                    commanded.push(world.residents[i].id.clone());
                    if self.waiting.waits(&mut world.residents[i]) {
                        continue;
                    }
                    let r = &world.residents[i];
                    by_realm.entry(realm_id).or_default().push(Runner {
                        id: r.id.clone(),
                        name: r.name.clone(),
                        army: false,
                    });
                }
            }
        }
        for a in &world.armies {
            if a.script.is_some() {
                by_realm.entry(a.realm_id.clone()).or_default().push(Runner {
                    id: a.id.clone(),
                    name: a.name.clone(),
                    army: true,
                });
            }
        }
        let mut used: HashMap<u64, (String, Arc<Program>)> = HashMap::new();
        let mut ran: HashSet<String> = HashSet::new();
        let opened = scratch.sight.is_none();
        if opened {
            scratch.sight = Some(SightCache::open(size));
        }
        let realms: Vec<(String, u64)> =
            world.realms.iter().map(|r| (r.id.clone(), r.user_id)).collect();
        for (realm_id, user_id) in realms {
            let Some(running) = by_realm.get(&realm_id) else { continue };
            let violations = if check { Some(&mut out) } else { None };
            self.run_realm(
                world, scratch, &realm_id, user_id, running, &mut used, &mut ran, violations,
            );
        }
        if opened {
            scratch.sight = None;
        }
        self.programs = used;
        self.runs = ran.len();
        let waiting = std::mem::take(&mut self.waiting);
        if check {
            out.extend(running_scripts_sound(world));
            out.extend(script_params_sound(world));
            out.extend(waiting.sound(world, &commanded));
            let host = self.host.clone();
            let unedited = |r: &Resident| {
                r.script.as_ref().is_some_and(|s| {
                    s.script_id != 0 && host.script(s.script_id).is_some_and(|x| x.follows_default)
                })
            };
            out.extend(one_carrier_at_a_time(world, &unedited));
            out.extend(one_fetcher_at_a_time(world, &unedited));
            out.extend(one_input_fetcher_at_a_time(world, &unedited));
            let task_of = |r: &Resident| {
                if !ran.contains(&r.id) || !unedited(r) {
                    return None;
                }
                host.script(r.script.as_ref()?.script_id)?.task
            };
            out.extend(defaults_have_a_target(world, &task_of));
            out.extend(line_builders_on_their_line(world, &task_of, size));
            out.extend(line_builders_apart(world, &task_of));
        }
        scratch.waiting.join(waiting);
        out
    }

    /// Runs one realm's scripts in turn, each with its own step budget (`runRealm`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_realm(
        &mut self,
        world: &mut WorldState,
        scratch: &mut Scratch,
        realm_id: &str,
        user_id: u64,
        running: &[Runner],
        used: &mut HashMap<u64, (String, Arc<Program>)>,
        ran: &mut HashSet<String>,
        mut violations: Option<&mut Vec<InvariantViolation>>,
    ) {
        let Some(sender) = self.host.sender(user_id) else { return };
        let first = (world.tick as usize) % running.len();
        for k in 0..running.len() {
            let r = &running[(first + k) % running.len()];
            // Its script may have ended this tick.
            if r.script(world).is_none() {
                continue;
            }
            ran.insert(r.id.clone());
            if let Err(error) = self.run_one(
                world,
                scratch,
                realm_id,
                user_id,
                &sender,
                r,
                SCRIPT_STEP_BUDGET,
                used,
                violations.as_deref_mut(),
            ) {
                // The game's own bug, not the script's: it ends this one script and the tick
                // goes on.
                self.failed_in_game(world, realm_id, r, &error);
            }
        }
    }

    /// A script's run hit something the game didn't expect (`failedInGame`): a bug in the game.
    /// The script ends as with `end()`, the realm log notes it once and monitoring gets the error.
    pub(super) fn failed_in_game(
        &self,
        world: &mut WorldState,
        realm_id: &str,
        r: &Runner,
        error: &str,
    ) {
        let script_id = r.script(world).map(|s| s.script_id);
        if let Some(id) = script_id {
            let message = format!(
                "the game hit an error running this script, so it ended: {}",
                error_message(error)
            );
            record_event(world, Some(realm_id), script_error_event(r, id, message, None));
            if r.army {
                r.clear_script(world);
            } else {
                end_script(world, &r.id, None);
            }
        }
        let at = ScriptErrorWhere {
            realm_id: realm_id.to_string(),
            entity_ids: vec![r.id.clone()],
            script_id,
        };
        self.host.script_error(world, error, &at);
    }

    /// Runs one resident's or army's script with `steps`; returns the steps it used (`runOne`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_one(
        &mut self,
        world: &mut WorldState,
        scratch: &mut Scratch,
        realm_id: &str,
        user_id: u64,
        sender: &OrderSender,
        r: &Runner,
        steps: f64,
        used: &mut HashMap<u64, (String, Arc<Program>)>,
        violations: Option<&mut Vec<InvariantViolation>>,
    ) -> Result<f64, String> {
        let running = r.script(world).cloned().expect("checked by the caller");
        // Started on a task without a script of the Player's, a resident of theirs runs their
        // version of its default; one the realm commands but doesn't own stops, but for Defend.
        if running.script_id == 0 {
            let owned = world
                .residents
                .iter()
                .any(|x| x.id == r.id && x.owner.as_deref() == Some(realm_id));
            let runs = owned || running.task == Some(Task::Defend);
            let id = match running.task {
                Some(task) if runs => self.host.default_script(user_id, task).unwrap_or(0),
                _ => 0,
            };
            if id == 0 {
                stop_script(world, r);
                return Ok(0.0);
            }
            r.script_mut(world).expect("running").script_id = id;
            return self
                .run_one(world, scratch, realm_id, user_id, sender, r, steps, used, violations);
        }
        let script = self.host.script(running.script_id).filter(|s| s.user_id == user_id);
        let resident = if r.army { None } else { resident_index(world, &r.id) };
        if script.is_none() {
            if let Some(i) = resident {
                let picked_defence = running.task == Some(Task::Defend)
                    && world.residents[i].defence_script_id == Some(running.script_id);
                let picked_alarm = running.task == Some(Task::Alarm)
                    && world.residents[i].alarm_script_id
                        == Some(AlarmScriptId::Script(running.script_id));
                if picked_defence || picked_alarm {
                    // The script picked is deleted or no longer theirs: they run the default from now on.
                    let (resident_id, name, script_id) =
                        (r.id.clone(), r.name.clone(), running.script_id);
                    let what = if picked_defence {
                        world.residents[i].defence_script_id = None;
                        RealmEventWhat::DefenceScriptGone { resident_id, name, script_id }
                    } else {
                        world.residents[i].alarm_script_id = None;
                        RealmEventWhat::AlarmScriptGone { resident_id, name, script_id }
                    };
                    record_event(world, Some(realm_id), what);
                    r.script_mut(world).expect("running").script_id = 0;
                    return self.run_one(
                        world, scratch, realm_id, user_id, sender, r, steps, used, violations,
                    );
                }
            }
            // Deleted, or the resident now belongs to another Player, whose script it isn't.
            let gone = self.host.script(running.script_id).is_none();
            stop_script(world, r);
            if gone {
                let (resident_id, army_id) = r.by();
                record_event(
                    world,
                    Some(realm_id),
                    RealmEventWhat::ScriptEnded {
                        name: r.name.clone(),
                        script_id: running.script_id,
                        resident_id,
                        army_id,
                    },
                );
            }
            return Ok(0.0);
        }
        let script = script.expect("checked");
        // A saved change is picked up here: the active version's source is read every tick.
        let parsed =
            used.get(&running.script_id).or_else(|| self.programs.get(&running.script_id)).cloned();
        let parsed = match parsed {
            Some((source, program)) if source == script.source => (source, program),
            _ => {
                let program = parse(&script.source)
                    .map_err(|e| format!("an active version that doesn't parse: {e:?}"))?;
                (script.source.clone(), Arc::new(program))
            }
        };
        used.insert(running.script_id, parsed.clone());
        let program = parsed.1;
        // An error belongs to the version that ran into it; another one running clears it.
        if let Some(s) = r.script_mut(world) {
            if s.last_error.as_ref().is_some_and(|e| e.version != u64::from(script.version)) {
                s.last_error = None;
            }
        }
        let memory = memory_object(&running.memory);
        // A resident's picked param values; an army's params are never picked.
        let declared = params_of(&script.source);
        let picked: Vec<ParamWithValue> = match resident {
            Some(i) => param_values(world, i, running.script_id, &declared),
            None => {
                declared.iter().map(|p| ParamWithValue { param: p.clone(), value: None }).collect()
            }
        };
        // Working by a workplace's settings, what isn't picked for them reads the workplace's.
        let params = match &running.settings_from {
            None => picked,
            Some(from) => with_work_settings(picked, from, work_settings_of(world, realm_id, from)),
        };
        let mut violations = violations;
        if let (Some(v), Some(from)) = (violations.as_deref_mut(), &running.settings_from) {
            v.extend(runs_work_script(
                self.host.as_ref(),
                world,
                realm_id,
                user_id,
                &r.id,
                from,
                running.script_id,
            ));
        }
        let size = self.terrain.size;
        let mut slot = scratch.index.take();
        let index = crate::world_index::world_index(&mut slot, world, size);
        let host = self.host.clone();
        let explored = move |x: i32, y: i32| host.explored(user_id, x, y);
        let land_host = self.host.clone();
        let land = land_host.regions(world.seed);
        let (requests, ended, end_reason, waited, logged, result) = {
            let sight = RefCell::new(scratch.sight.take());
            let world_ref: &WorldState = world;
            let seen = || {
                let mut cache = sight.borrow_mut();
                entities_in_sight(world_ref, index, Some(realm_id), cache.as_mut())
            };
            let places = || {
                let mut cache = sight.borrow_mut();
                places_in_sight(world_ref, index, realm_id, cache.as_mut()).seen
            };
            let place = |b: &csp_shared::world::Building| {
                let mut cache = sight.borrow_mut();
                building_in_sight(world_ref, index, realm_id, b, cache.as_mut())
            };
            let eyes = || {
                let mut cache = sight.borrow_mut();
                sight_of(world_ref, index, realm_id, cache.as_mut())
            };
            let ctx = ScriptContext {
                world: world_ref,
                terrain: &self.terrain,
                index,
                sender,
                resident_id: (!r.army).then_some(r.id.as_str()),
                army_id: r.army.then_some(r.id.as_str()),
                memory: memory.clone(),
                seen: &seen,
                places: Some(&places),
                place: Some(&place),
                eyes: &eyes,
                explored: &explored,
                kinds: &self.kinds,
                edge: None,
                land,
                params: Some(&params),
            };
            let mut bound = bind_script(ctx).map_err(|e| e.0)?;
            let result = run(&program, &mut bound, &options(steps as u64)).map_err(|e| e.0)?;
            let out =
                (bound.requests, bound.ended, bound.end_reason, bound.waited, bound.logged, result);
            scratch.sight = sight.into_inner();
            out
        };
        scratch.index = slot;
        if let Some(v) = violations {
            let sound = if r.army { army_script_requests_sound } else { script_requests_sound };
            v.extend(sound(world, &self.terrain, sender, &r.id, &requests, &self.kinds));
            // Invariant (ADR 0046): the game's defaults stay well within a resident's budget.
            if matches!(result, RunResult::OutOfSteps { .. })
                && script.follows_default
                && steps >= SCRIPT_STEP_BUDGET
            {
                v.push(InvariantViolation {
                    invariant: "default-scripts-in-budget".into(),
                    message: format!(
                        "{} ran out of steps running unedited default script {}",
                        r.id, running.script_id
                    ),
                    entity_ids: vec![r.id.clone()],
                });
            }
        }
        // What it requested counts, even when it stopped with an error or out of steps.
        for order in &requests {
            let kind = self
                .kinds
                .get(&order.kind)
                .cloned()
                .ok_or_else(|| format!("no order kind {}", order.kind))?;
            // A waypoint a script puts down is noted in the realm log (`CONTEXT.md`: Waypoint).
            let marks = order.kind == "addWaypoint"
                && kind.validate(world, sender, order, Some(&self.terrain)).is_none();
            changes::order(world, scratch, sender, order, By::Own(&r.id));
            kind.apply(world, sender, order, Some(&self.terrain));
            if marks {
                let (resident_id, army_id) = r.by();
                let f = &order.fields;
                record_event(
                    world,
                    Some(realm_id),
                    RealmEventWhat::WaypointAdded {
                        name: r.name.clone(),
                        waypoint: csp_lang::js::trim(
                            f.get("name").and_then(Json::as_str).unwrap_or_default(),
                        )
                        .to_string(),
                        x: num(f.get("x")).unwrap_or(0.0),
                        y: num(f.get("y")).unwrap_or(0.0),
                        resident_id,
                        army_id,
                    },
                );
            }
        }
        // So are its log lines, and the reason it ended with goes in the log after them. Only the
        // owning Player reads the log.
        let reason = if ended { end_reason } else { None };
        if let Some(i) = world.residents.iter().position(|x| x.id == r.id && !r.army) {
            if world.residents[i].owner.as_deref() == Some(realm_id) {
                let mut lines = logged;
                lines.extend(reason.clone());
                let tick = world.tick as f64;
                add_to_script_log(&mut world.residents[i], tick, &lines);
            }
        }
        let spent = result.steps() as f64;
        if ended {
            let same = !r.army && end_script(world, &r.id, Some(self.terrain.size));
            if r.army {
                r.clear_script(world);
            }
            // An Alarm script going back to an outsider alarm hasn't ended: it keeps what it
            // remembered, and its script log has the reason.
            if same {
                if let Ok(kept) = keep_memory(&memory) {
                    if let Some(s) = r.script_mut(world) {
                        s.memory = kept;
                    }
                }
                return Ok(spent);
            }
            // A Player's builder done outside their city's area walks home (#1914, Daniel to confirm).
            // Only a Build that had a site: one that ends at once, with none to join, is no build.
            let built = running.memory.get("siteId").is_some_and(|v| !v.is_null());
            if !r.army && script.task == Some(Task::Build) && built {
                crate::walk_home::after_build(world, &r.id, self.terrain.size);
            }
            // A reason is noted each time, not rate-limited: an end is no error.
            if let Some(reason) = reason {
                let (resident_id, army_id) = r.by();
                record_event(
                    world,
                    Some(realm_id),
                    RealmEventWhat::ScriptStopped {
                        name: r.name.clone(),
                        script_id: running.script_id,
                        script: script.name.clone(),
                        reason,
                        resident_id,
                        army_id,
                    },
                );
            }
            return Ok(spent);
        }
        // The script may have been ended or replaced by what it requested.
        let still = r.script(world).is_some_and(|s| s.script_id == running.script_id);
        if waited && !r.army && still {
            self.waiting.start(world, &r.id, running.script_id);
        }
        if !still {
            return Ok(spent);
        }
        let version = u64::from(script.version);
        let tick = world.tick as f64;
        let failed = |world: &mut WorldState, message: String, at: Option<(u32, u32)>| {
            if let Some(s) = r.script_mut(world) {
                s.last_error = Some(ScriptRunError {
                    message: message.clone(),
                    line: at.map(|a| f64::from(a.0)),
                    column: at.map(|a| f64::from(a.1)),
                    tick,
                    version,
                });
            }
            log_limited(
                world,
                realm_id,
                r,
                LoggedAt::Error,
                script_error_event(r, running.script_id, message, at),
            );
        };
        match keep_memory(&memory) {
            Err(why) => failed(world, why, None),
            Ok(kept) => {
                if let Some(s) = r.script_mut(world) {
                    s.memory = kept;
                }
            }
        }
        let realm_cut = steps < SCRIPT_STEP_BUDGET;
        if let Some(s) = r.script_mut(world) {
            s.last_run = Some(ScriptRunSteps { steps: spent, out_of_steps: None });
        }
        match result {
            RunResult::Error { message, line, column, .. } => {
                failed(world, message, Some((line, column)))
            }
            RunResult::OutOfSteps { .. } => {
                if let Some(s) = r.script_mut(world) {
                    if let Some(l) = &mut s.last_run {
                        l.out_of_steps =
                            Some(if realm_cut { OutOfSteps::Realm } else { OutOfSteps::Own });
                    }
                }
                log_limited(
                    world,
                    realm_id,
                    r,
                    LoggedAt::Budget,
                    out_of_steps_event(r, running.script_id, realm_cut),
                );
            }
            RunResult::Done { .. } => {}
        }
        Ok(spent)
    }
}

impl RunScripts for ScriptRunner {
    fn run_all(
        &mut self,
        world: &mut WorldState,
        scratch: &mut Scratch,
        check: bool,
    ) -> Vec<InvariantViolation> {
        ScriptRunner::run_all(self, world, scratch, check)
    }
    fn runs(&self) -> usize {
        self.runs
    }
}
