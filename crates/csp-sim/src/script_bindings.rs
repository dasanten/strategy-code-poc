//! The game API bound for a running script (`CONTEXT.md`: Script, Memory, Step budget; ADR 0002).
//! [`crate::script_api`] lists the names and their step costs; this gives them their meaning for
//! one resident or army in one tick.
//!
//! Queries read only what the Player sees and has explored, and every value a script gets is
//! built from its script view (ADR 0011), so it holds exactly the view's fields
//! ([`view_value`]). Actions build the very order request the UI sends for `me` and check it with
//! the same order kind, so a script can request nothing an order couldn't; accepted requests are
//! collected for the caller to apply like UI orders.
//!
//! The data a query answers is built as plain JSON (`serde_json::Value`), as the TypeScript
//! builds plain objects, then turned into a script value through the query's view.

mod actions;
mod args;
mod globals;
pub(crate) mod irregular;
mod query;
mod resident_query;
mod seen;
mod values;

use std::cell::OnceCell;
use std::collections::HashSet;
use std::sync::Arc;

use csp_lang::interpreter::{CallError, Host, HostError};
use csp_lang::{NativeFunction, Object, Value};
use csp_shared::protocol::SeenEntity;
use csp_shared::terrain::TerrainMap;
use csp_shared::world::{Building, OrderRequest, WorldState};
use serde_json::Value as Json;

use crate::order_sender::{realm_of, OrderSender};
use crate::orders::OrderKinds;
use crate::regions::Regions;
use crate::script_actions::script_actions;
use crate::script_api::{Is, ScriptBinding, ARMY_SCRIPT_API, SCRIPT_API};
use crate::script_params::ParamWithValue;
use crate::sight::{Eyes, InvariantViolation};
use crate::world_index::WorldIndex;

pub use self::args::{doing_text, tick_random};
use self::args::{js_stringify, place_or_null, plain, short_text};
use self::values::{host_error, view_value_in};
pub use self::values::{region_kind_word, view_value, TileLand};

/// Where `exploredEdge` leads for an NPC city, which has no explored terrain (`ScriptContext.edge`):
/// the next place its scout goes. Takes whether one can go onto a tile, and the tiles to skip.
pub type ScoutEdge<'a> = &'a dyn Fn(&dyn Fn(i32, i32) -> bool, &[(i32, i32)]) -> Option<(i32, i32)>;

/// One building as the side sees it, if it does (`ScriptContext.place`).
pub type PlaceInSight<'a> = &'a dyn Fn(&Building) -> Option<SeenEntity>;

/// What one run of a resident's or army's script may look at and act for (`ScriptContext`).
pub struct ScriptContext<'a> {
    pub world: &'a WorldState,
    pub terrain: &'a TerrainMap,
    pub index: &'a WorldIndex,
    /// The Player whose script it is, as an order's sender.
    pub sender: &'a OrderSender,
    /// The resident running the script; not used with `army_id`.
    pub resident_id: Option<&'a str>,
    /// The army running the script instead.
    pub army_id: Option<&'a str>,
    /// The script's memory for this resident or army, kept by the caller between ticks.
    pub memory: Object,
    /// Everything the Player sees (`entitiesInSight`); called at most once a run.
    pub seen: &'a dyn Fn() -> Arc<Vec<SeenEntity>>,
    /// The buildings and cities in `seen`, as it lists them (`placesInSight`): enough to show one
    /// building without working out everything else in sight (T89.6). Called at most once a run;
    /// without it a building is looked for in `seen`.
    pub places: Option<&'a dyn Fn() -> Arc<Vec<SeenEntity>>>,
    /// One building as `places` shows it, if it is in sight (`building_in_sight`): what
    /// `building(id)` needs, without the rest. Without it the building is looked for in `places`.
    pub place: Option<PlaceInSight<'a>>,
    /// The side's eyes (`sightOf`); called at most once a run.
    pub eyes: &'a dyn Fn() -> Arc<Eyes>,
    /// Whether the Player has explored a tile.
    pub explored: &'a dyn Fn(i32, i32) -> bool,
    /// The order kinds actions go through.
    pub kinds: &'a OrderKinds,
    /// For an NPC city: where `exploredEdge` leads instead (`scoutEdge`).
    pub edge: Option<ScoutEdge<'a>>,
    /// The map's regions, for a tile view's `region` and `regionKind`; without them those are
    /// `null`.
    pub land: Option<&'a Regions>,
    /// The script's `param` lines with what is picked for each; `params` holds nothing without.
    pub params: Option<&'a [ParamWithValue]>,
}

/// The order kinds a resident's script can request (`SCRIPT_ORDER_KINDS`): those its actions ask
/// for, `load` among them (`loadShip`, `unloadShip`).
pub fn script_order_kinds() -> Vec<&'static str> {
    let mut kinds: Vec<&'static str> = Vec::new();
    for (kind, _) in script_actions() {
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    kinds
}

/// The army order each action of an army's script asks for (`ARMY_SCRIPT_ORDERS`).
pub fn army_script_order(action: &str) -> Option<&'static str> {
    Some(match action {
        "walkTo" => "armyWalkTo",
        "guard" => "armyGuard",
        "attack" => "armyAttack",
        "follow" => "armyFollow",
        "stop" => "armyStop",
        "addWaypoint" => "addWaypoint",
        "removeWaypoint" => "removeWaypoint",
        _ => return None,
    })
}

/// The order kinds an army's script can request (`ARMY_SCRIPT_ORDER_KINDS`).
pub fn army_script_order_kinds() -> Vec<&'static str> {
    ARMY_SCRIPT_API
        .iter()
        .filter(|b| b.is == Is::Action)
        .filter_map(|b| army_script_order(b.name))
        .collect()
}

/// The game API bound for one run (`ScriptBindings`): the globals the interpreter asks for, and
/// what the run asked for.
pub struct ScriptBindings<'a> {
    ctx: ScriptContext<'a>,
    side: Option<String>,
    resident: Option<usize>,
    api: &'static [ScriptBinding],
    for_me: (&'static str, String),
    random: f64,
    seen: OnceCell<Arc<Vec<SeenEntity>>>,
    places: OnceCell<Arc<Vec<SeenEntity>>>,
    eyes: OnceCell<Arc<Eyes>>,
    thieves: OnceCell<HashSet<String>>,
    /// The order requests the script's actions asked for and that were accepted, in order.
    pub requests: Vec<OrderRequest>,
    /// Whether the script called `end()`.
    pub ended: bool,
    /// The reason it gave `end(reason)`; `None` without one.
    pub end_reason: Option<String>,
    /// Whether the script called `wait()`.
    pub waited: bool,
    /// The lines it gave `log(text)`, in order.
    pub logged: Vec<String>,
}

/// Binds the game API for one run of a resident's script, or an army's with `army_id`
/// (`bindScript`). Fails for a resident or army that isn't there: a bug of the caller's.
pub fn bind_script(ctx: ScriptContext<'_>) -> Result<ScriptBindings<'_>, HostError> {
    let world = ctx.world;
    let side = match &ctx.sender.npc_city_id {
        Some(city) => Some(city.clone()),
        None => realm_of(world, ctx.sender.user_id).map(|r| r.id.clone()),
    };
    let (api, for_me, resident) = match (ctx.army_id, ctx.resident_id) {
        (Some(army_id), _) => {
            if !world.armies.iter().any(|a| a.id == army_id) {
                return Err(HostError(format!("no army {army_id} to run a script for")));
            }
            (ARMY_SCRIPT_API, ("armyId", army_id.to_string()), None)
        }
        (None, Some(id)) => {
            let i = world.residents.iter().position(|r| r.id == id);
            let Some(i) = i else {
                return Err(HostError(format!("no resident {id} to run a script for")));
            };
            (SCRIPT_API.as_slice(), ("residentId", id.to_string()), Some(i))
        }
        (None, None) => return Err(HostError("a script runs for a resident or an army".into())),
    };
    let random = tick_random(world);
    let b = ScriptBindings {
        ctx,
        side,
        resident,
        api,
        for_me,
        random,
        seen: OnceCell::new(),
        places: OnceCell::new(),
        eyes: OnceCell::new(),
        thieves: OnceCell::new(),
        requests: Vec::new(),
        ended: false,
        end_reason: None,
        waited: false,
        logged: Vec::new(),
    };
    Ok(b)
}

impl<'a> ScriptBindings<'a> {
    fn world(&self) -> &'a WorldState {
        self.ctx.world
    }

    /// What tile views tell of the land: nothing without the map's regions.
    fn land(&self) -> Option<TileLand<'a>> {
        Some(TileLand { regions: self.ctx.land?, explored: self.ctx.explored })
    }

    fn size(&self) -> i32 {
        self.ctx.terrain.size
    }

    fn npc(&self) -> bool {
        self.ctx.sender.npc_city_id.is_some()
    }
}

impl Host for ScriptBindings<'_> {
    fn global(&mut self, name: &str) -> Option<Value> {
        let (id, b) = self.api.iter().enumerate().find(|(_, b)| b.name == name)?;
        Some(self.global_value(id, b))
    }

    fn call(&mut self, function: &NativeFunction, args: Vec<Value>) -> Result<Value, CallError> {
        let Some(b) = self.api.get(function.id as usize) else {
            return Err(host_error(format!("no native function {}", function.name)));
        };
        if let Some(answer) = self.helper(b.name, &args) {
            return answer;
        }
        match b.is {
            Is::Query => match self.direct_query(b.name, &args) {
                Some(answer) => answer,
                None => {
                    let land = self.land();
                    self.query(b.name, &args).map(|mut d| {
                        self.mark_picked_over(&mut d, b.returns);
                        view_value_in(&d, b.returns, land.as_ref())
                    })
                }
            },
            Is::Action => self.action(b.name, &args),
            Is::Value => Err(host_error(format!("{} is a value", b.name))),
        }
    }
}

/// Invariant (`script-requests-as-orders`, ADR 0004): a script can request nothing an order
/// couldn't. Each request a resident's script made is one of the script order kinds, for that
/// resident, and passes that order kind's own check against the world as it is
/// (`scriptRequestsSound`).
pub fn script_requests_sound(
    world: &WorldState,
    terrain: &TerrainMap,
    sender: &OrderSender,
    resident_id: &str,
    requests: &[OrderRequest],
    kinds: &OrderKinds,
) -> Vec<InvariantViolation> {
    requests_sound(world, terrain, sender, resident_id, requests, kinds, false)
}

/// The same invariant for an army's script (`armyScriptRequestsSound`).
pub fn army_script_requests_sound(
    world: &WorldState,
    terrain: &TerrainMap,
    sender: &OrderSender,
    army_id: &str,
    requests: &[OrderRequest],
    kinds: &OrderKinds,
) -> Vec<InvariantViolation> {
    requests_sound(world, terrain, sender, army_id, requests, kinds, true)
}

fn requests_sound(
    world: &WorldState,
    terrain: &TerrainMap,
    sender: &OrderSender,
    id: &str,
    requests: &[OrderRequest],
    kinds: &OrderKinds,
    army: bool,
) -> Vec<InvariantViolation> {
    let allowed = if army { army_script_order_kinds() } else { script_order_kinds() };
    let field_name = if army { "armyId" } else { "residentId" };
    let mut out = Vec::new();
    for order in requests {
        let mut fail = |message: String| {
            out.push(InvariantViolation {
                invariant: "script-requests-as-orders".into(),
                message: format!("{id}'s script requested {}: {message}", order.kind),
                entity_ids: vec![id.to_string()],
            });
        };
        let kind = kinds.get(&order.kind);
        let for_whom = order.fields.get(field_name);
        match kind {
            Some(kind) if allowed.contains(&order.kind.as_str()) => {
                if for_whom.and_then(Json::as_str) != Some(id) {
                    let who = if army { "army" } else { "resident" };
                    let named = for_whom.map_or("undefined".to_string(), |v| {
                        v.as_str().map_or_else(|| js_stringify(v), str::to_string)
                    });
                    fail(format!("for another {who}, {named}"));
                } else if let Some(reason) = kind.validate(world, sender, order, Some(terrain)) {
                    fail(reason);
                }
            }
            _ => fail(format!(
                "not an order {} can get",
                if army { "an army" } else { "a resident" }
            )),
        }
    }
    out
}

#[cfg(test)]
mod tests;
