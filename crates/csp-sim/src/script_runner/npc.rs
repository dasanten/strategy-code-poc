//! The scripts of NPC cities: each resident runs its task's default script (ADR 0046).

use crate::world_index::{city_by_id, city_mut, resident_by_id, resident_index, resident_mut};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use indexmap::IndexMap;

use csp_lang::interpreter::run;
use csp_lang::{parse, Program};
use csp_shared::balance::{NPC_DECIDE_TICKS, SCRIPT_STEP_BUDGET};
use csp_shared::terrain::TerrainMap;
use csp_shared::world::{City, Resident, ResidentOrder, ScriptRunSteps, Task, WorldState};

use crate::awake;
use crate::default_scripts::default_script;
use crate::order_sender::{npc_sender, ordered_resident};
use crate::orders::{order_kinds, OrderKind, OrderKinds};
use crate::queries::residents::is_down;
use crate::random::hash_str;
use crate::resting::changes::{self, By};
use crate::script_bindings::{bind_script, ScriptContext};
use crate::script_params::ParamWithValue;
use crate::sight::{building_in_sight, entities_in_sight, places_in_sight, sight_of, SightCache};
use crate::tick::Scratch;

use super::waiting::Waiting;
use super::{end_script, keep_memory, memory_object, options, params_of};

/// A task's default script as an NPC city runs it: parsed, with its params and no values picked.
pub(super) struct NpcDefault {
    program: Arc<Program>,
    params: Vec<ParamWithValue>,
}

thread_local! {
    /// The game's default scripts as parsed, by task, for NPC cities (`gamePrograms`). By task
    /// rather than by source, so a run doesn't hash the whole source to find it (#1092).
    static NPC_DEFAULTS: RefCell<HashMap<Task, Rc<NpcDefault>>> = RefCell::new(HashMap::new());
}

/// The default script of `task`, parsed once, with its params: nobody picks values for an NPC
/// city, so its defaults fall back on their own.
pub(super) fn npc_default(task: Task) -> Rc<NpcDefault> {
    NPC_DEFAULTS.with(|d| {
        d.borrow_mut()
            .entry(task)
            .or_insert_with(|| {
                let (_, source) = default_script(task);
                let program = parse(source).expect("the game's default scripts parse");
                let params = params_of(source)
                    .iter()
                    .cloned()
                    .map(|p| ParamWithValue { param: p, value: None })
                    .collect();
                Rc::new(NpcDefault { program: Arc::new(program), params })
            })
            .clone()
    })
}

/// Whether `r` fights back at who last struck them (`fightsBack`).
pub(super) fn fights_back(r: &Resident) -> bool {
    match &r.order {
        Some(ResidentOrder::Attack(o)) => {
            o.defending == Some(true) && r.struck.as_ref().is_some_and(|s| s.by == o.target_id)
        }
        _ => false,
    }
}

/// Where an NPC city's scout explores next (`scoutEdge`), and noting how its scouting ended
/// (`scoutEnded`).
pub(super) fn scout_edge(
    world: &WorldState,
    city: &City,
    r: &Resident,
    size: i32,
    can_enter: &dyn Fn(i32, i32) -> bool,
    skip: &[(i32, i32)],
) -> Option<(i32, i32)> {
    crate::npc_scouts::scout_edge(world, city, r, size, can_enter, skip)
}

pub(super) fn scout_ended(world: &mut WorldState, city_id: &str, reason: Option<&str>) {
    if let Some(city) = city_mut(world, city_id) {
        crate::npc_scouts::scout_ended(city, reason);
    }
}

/// An NPC city's residents run the game's default of their task (`runNpcScripts`, `CONTEXT.md`:
/// NPC city, Default script; ADR 0046), through the same interpreter and game API as a Player's
/// scripts, with the city as the sender: it sees what its residents see, explored or not.
/// Returns how many scripts ran, for tick health.
pub fn run_npc_scripts(
    world: &mut WorldState,
    terrain: &TerrainMap,
    scratch: &mut Scratch,
) -> usize {
    let kinds = npc_order_kinds();
    // all: one away from a resting city goes on with their script.
    let mut by_city: IndexMap<&str, Vec<String>> = IndexMap::new();
    for r in awake::residents(world) {
        let default = r.script.as_ref().is_some_and(|s| s.script_id == 0 && s.task.is_some());
        if r.owner.is_some() || !default || is_down(r.down_until) {
            continue;
        }
        if let Some(city) = r.city_id.as_deref() {
            by_city.entry(city).or_default().push(r.id.clone());
        }
    }
    let city = |id: &str| city_by_id(world, id);
    let by_city: Vec<(City, Vec<String>)> = by_city
        .into_iter()
        .filter_map(|(id, people)| Some((city(id)?.clone(), people)))
        .filter(|(c, _)| c.realm_id.is_none())
        .collect();
    let opened = scratch.sight.is_none();
    if opened {
        scratch.sight = Some(SightCache::open(terrain.size));
    }
    let mut runs = 0;
    let mut waiting = std::mem::take(&mut scratch.waiting);
    for (city, people) in by_city {
        runs += run_city_scripts(world, terrain, scratch, &mut waiting, &city, &people, kinds);
    }
    scratch.waiting.join(waiting);
    if opened {
        scratch.sight = None;
    }
    runs
}

/// The order kinds an NPC city's script requests go through. They are the same every tick and
/// hold nothing that changes, so they are made once rather than every tick (T89.6).
pub(super) fn npc_order_kinds() -> &'static OrderKinds {
    static KINDS: std::sync::OnceLock<OrderKinds> = std::sync::OnceLock::new();
    KINDS.get_or_init(order_kinds)
}

/// Whether resident `i` of an NPC city decides this tick (`NPC_DECIDE_TICKS`): one whose order is
/// under way goes on with it in between. One with nothing to do, just given a task, just struck, on
/// alarm or defending decides at once.
fn decides(world: &WorldState, i: usize, task: Task, city_turn: bool) -> bool {
    let r = &world.residents[i];
    r.order.is_none()
        || r.script.as_ref().is_some_and(|s| s.last_run.is_none())
        || matches!(task, Task::Alarm | Task::Defend)
        || r.struck.as_ref().is_some_and(|s| s.tick + NPC_DECIDE_TICKS >= world.tick as f64)
        || city_turn
}

/// Runs one NPC city's residents' scripts; returns how many ran (`runCityScripts`).
pub(super) fn run_city_scripts(
    world: &mut WorldState,
    terrain: &TerrainMap,
    scratch: &mut Scratch,
    waiting: &mut Waiting,
    city: &City,
    people: &[String],
    kinds: &OrderKinds,
) -> usize {
    let sender = npc_sender(city);
    // A city's people take their turn together: a crew's scripts each pick the same one of them at
    // random, who then goes (`build.script`, `pickFetcher`), and that one has to be deciding too.
    let city_turn =
        (world.tick + u64::from(hash_str(&city.id))).is_multiple_of(NPC_DECIDE_TICKS as u64);
    let mut runs = 0;
    for id in people {
        let Some(i) = resident_index(world, id) else { continue };
        let Some(task) = world.residents[i].script.as_ref().and_then(|s| s.task) else { continue };
        // A resident lent out is run by the hirer.
        if ordered_resident(world, &sender, Some(id)).is_none()
            || waiting.waits(&mut world.residents[i])
        {
            continue;
        }
        if !decides(world, i, task, city_turn) {
            continue;
        }
        // Struck on alarm, they fight back first, as Defend does, and it goes on after.
        if task == Task::Alarm && fights_back(&world.residents[i]) {
            continue;
        }
        runs += 1;
        let default = npc_default(task);
        let Some(script) = &world.residents[i].script else { continue };
        let memory = memory_object(&script.memory);
        let mut slot = scratch.index.take();
        let index = crate::world_index::world_index(&mut slot, world, terrain.size);
        let outcome = {
            let sight = RefCell::new(scratch.sight.take());
            let world_ref: &WorldState = world;
            let seen = || {
                let mut cache = sight.borrow_mut();
                entities_in_sight(world_ref, index, Some(&city.id), cache.as_mut())
            };
            let places = || {
                let mut cache = sight.borrow_mut();
                places_in_sight(world_ref, index, &city.id, cache.as_mut()).seen
            };
            let place = |b: &csp_shared::world::Building| {
                let mut cache = sight.borrow_mut();
                building_in_sight(world_ref, index, &city.id, b, cache.as_mut())
            };
            let eyes = || {
                let mut cache = sight.borrow_mut();
                sight_of(world_ref, index, &city.id, cache.as_mut())
            };
            let explored = |_: i32, _: i32| true;
            let resident = &world_ref.residents[i];
            // A scout explores what their city doesn't know yet (`CONTEXT.md`: Scout).
            let edge = |can_enter: &dyn Fn(i32, i32) -> bool, skip: &[(i32, i32)]| {
                scout_edge(world_ref, city, resident, terrain.size, can_enter, skip)
            };
            let ctx = ScriptContext {
                world: world_ref,
                terrain,
                index,
                sender: &sender,
                resident_id: Some(id),
                army_id: None,
                memory: memory.clone(),
                seen: &seen,
                places: Some(&places),
                place: Some(&place),
                eyes: &eyes,
                explored: &explored,
                kinds,
                edge: Some(&edge),
                land: None,
                params: Some(&default.params),
            };
            let outcome = bind_script(ctx).ok().map(|mut bound| {
                let ran = run(&default.program, &mut bound, &options(SCRIPT_STEP_BUDGET as u64));
                let steps = ran.map_or(0.0, |r| r.steps() as f64);
                (bound.requests, bound.ended, bound.end_reason, bound.waited, steps)
            });
            scratch.sight = sight.into_inner();
            outcome
        };
        scratch.index = slot;
        let Some((requests, ended, end_reason, waited, steps)) = outcome else { continue };
        // What it logs is dropped: no Player owns an NPC city's residents to read their script log.
        for order in &requests {
            if let Some(kind) = kinds.get(&order.kind) {
                changes::order(world, scratch, &sender, order, By::Own(id));
                kind.apply(world, &sender, order, Some(terrain));
            }
        }
        if ended {
            if task == Task::Explore {
                scout_ended(world, &city.id, end_reason.as_deref());
            }
            // An Alarm script going back to an outsider alarm hasn't ended: it keeps what it remembered.
            if end_script(world, id, Some(terrain.size)) {
                if let Ok(kept) = keep_memory(&memory) {
                    if let Some(s) = resident_mut(world, id).and_then(|r| r.script.as_mut()) {
                        s.memory = kept;
                    }
                }
            }
            continue;
        }
        let still = resident_by_id(world, id)
            .and_then(|r| r.script.as_ref())
            .is_some_and(|s| s.script_id == 0 && s.task == Some(task));
        if waited && still {
            waiting.start(world, id, 0);
        }
        if let (Ok(kept), true) = (keep_memory(&memory), still) {
            if let Some(s) = resident_mut(world, id).and_then(|r| r.script.as_mut()) {
                s.memory = kept;
                // Says that it has begun its task (`decides`).
                s.last_run = Some(ScriptRunSteps { steps, out_of_steps: None });
            }
        }
    }
    runs
}
