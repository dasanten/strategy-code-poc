//! The global values of the game API: `me`, `params` and the helpers.

use csp_lang::interpreter::CallError;
use csp_lang::ParamType;
use csp_lang::Value;
use csp_shared::world::{Building, Resident};
use serde_json::{json, Value as Json};

use crate::queries::carriages::{passengers_of, stands_still};
use crate::script_api::{binding, Is, ScriptBinding};
use crate::script_deps::debt_of;
use crate::script_params::{param_target, param_waypoint, ParamTarget, ParamWithValue};
use crate::script_views::ScriptType;

use super::values::{
    as_view, last_struck, merge, resident_data, resident_view, script_error, struck_view, to_json,
    view_value, view_value_in,
};
use super::ScriptBindings;

/// How many sets of param lines `params` keeps the defaults of.
const DEFAULT_PARAMS_KEPT: usize = 32;

thread_local! {
    /// `params` with no value picked, by its param lines.
    static DEFAULT_PARAMS: std::cell::RefCell<Vec<(Vec<ParamWithValue>, Value)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

impl<'a> ScriptBindings<'a> {
    /// A building a param names (`paramBuilding`): one of the side's own as it is; another's as
    /// the Player sees it, else as they last saw it.
    pub(super) fn param_building(&self, b: &Building) -> Option<Json> {
        self.as_seen_building(b).or_else(|| self.last_saw(b))
    }

    /// Each param as what it names (`params`), the number typed, the word picked or its default.
    /// With no value picked, as for every NPC script, that is the defaults alone: made once for
    /// the same param lines and shared, frozen, by the runs after (#1092).
    pub(super) fn params_value(&self) -> Value {
        let params = self.ctx.params.unwrap_or_default();
        if !params.iter().all(|p| p.value.is_none()) {
            return self.params_value_of(params);
        }
        DEFAULT_PARAMS.with(|cache| {
            let mut cache = cache.borrow_mut();
            if let Some((_, v)) = cache.iter().find(|(ps, _)| ps.as_slice() == params) {
                return v.clone();
            }
            let v = self.params_value_of(params);
            if cache.len() >= DEFAULT_PARAMS_KEPT {
                cache.remove(0);
            }
            cache.push((params.to_vec(), v.clone()));
            v
        })
    }

    pub(super) fn params_value_of(&self, params: &[ParamWithValue]) -> Value {
        let world = self.world();
        let side = self.side.as_deref();
        let mut entries: Vec<(String, Value)> = Vec::new();
        for p in params {
            let decl = &p.param.param;
            let default = || match &decl.default {
                Some(csp_lang::ParamDefault::Number(n)) => Value::Number(*n),
                Some(csp_lang::ParamDefault::Word(w)) => Value::string(w),
                None => Value::Null,
            };
            let picked_id = match &p.value {
                Some(csp_shared::world::ScriptParamValue::Id(id)) => Some(id.as_str()),
                _ => None,
            };
            let value = match decl.ty {
                ParamType::Number => match &p.value {
                    Some(csp_shared::world::ScriptParamValue::Number(n)) => Value::Number(*n),
                    _ => default(),
                },
                ParamType::Choice => {
                    let word = picked_id.filter(|w| {
                        decl.choices.as_ref().is_some_and(|c| c.iter().any(|x| x == w))
                    });
                    word.map_or_else(default, Value::string)
                }
                ParamType::Waypoint => {
                    let w = picked_id.and_then(|id| param_waypoint(world, side, id));
                    view_value(
                        &w.map_or(Json::Null, |w| serde_json::to_value(w).unwrap_or(Json::Null)),
                        ScriptType::View("waypoint"),
                    )
                }
                ty @ (ParamType::Building | ParamType::Storage) => {
                    match picked_id.and_then(|id| param_target(world, side, ty, id)) {
                        Some(ParamTarget::Building(b)) => view_value(
                            &self.param_building(b).unwrap_or(Json::Null),
                            ScriptType::View("building"),
                        ),
                        Some(ParamTarget::Carriage(k)) => {
                            let mut m = to_json(k);
                            let ids: Vec<Json> =
                                passengers_of(world, &k.id).iter().map(|r| json!(r.id)).collect();
                            m.insert("passengerIds".into(), Json::Array(ids));
                            m.insert("standsStill".into(), Json::Bool(stands_still(world, k)));
                            view_value(&Json::Object(m), ScriptType::View("carriage"))
                        }
                        None => Value::Null,
                    }
                }
            };
            entries.push((decl.name.clone(), value));
        }
        Value::object(entries).freeze()
    }

    /// What `me` is (`me`): the resident or army as its view shows it.
    pub(super) fn me_value(&self) -> Value {
        let world = self.world();
        let side = self.side.as_deref();
        let Some(army_id) = self.ctx.army_id else {
            return resident_view(world, self.me(), side, true, self.land().as_ref());
        };
        let ty = binding(self.api, "me").expect("every API has me").returns;
        let army = world.armies.iter().find(|a| a.id == army_id).expect("checked on binding");
        let members: Vec<&Resident> = army
            .member_ids
            .iter()
            .filter_map(|id| world.residents.iter().find(|r| &r.id == id))
            .collect();
        let mut m = to_json(army);
        m.insert(
            "members".into(),
            Json::Array(
                members
                    .iter()
                    .map(|r| Json::Object(as_view(world, resident_data(world, r, side, false))))
                    .collect(),
            ),
        );
        if let Some(s) = last_struck(members.iter().copied()) {
            m = merge(m, struck_view(world, s));
        }
        view_value_in(&Json::Object(m), ty, self.land().as_ref())
    }

    /// The global `b`, the `id`th name of the API (`globals[name]`), made when the script first
    /// reads it: the world doesn't change during a run, so it is what the TypeScript made up front.
    pub(super) fn global_value(&self, id: usize, b: &ScriptBinding) -> Value {
        let world = self.world();
        match (b.is, b.name) {
            (Is::Value, "me") => self.me_value(),
            (Is::Value, "memory") => Value::Object(self.ctx.memory.clone()),
            (Is::Value, "params") => self.params_value(),
            (Is::Value, "debt") => {
                Value::Number(self.side.as_deref().map_or(0.0, |s| debt_of(world, s)))
            }
            (Is::Value, "tick") => Value::Number(world.tick as f64),
            (Is::Value, "mapSize") => Value::Number(f64::from(self.size())),
            (Is::Value, "random") => Value::Number(self.random),
            (Is::Value, other) => panic!("no value {other} to bind"),
            _ => Value::native(b.name, id as u32, b.cost as u64),
        }
    }

    /// The helpers (`scriptHelpers`): `floor(n)`, and `pickRandom(list)`.
    pub(super) fn helper(&self, name: &str, args: &[Value]) -> Option<Result<Value, CallError>> {
        Some(match name {
            "floor" => match args.first() {
                Some(Value::Number(n)) => Ok(Value::Number(n.floor())),
                _ => Err(script_error("\"floor\" needs a number")),
            },
            "pickRandom" => match args.first() {
                Some(Value::List(l)) => {
                    let items = &l.borrow().items;
                    Ok(if items.is_empty() {
                        Value::Null
                    } else {
                        items[(self.random * items.len() as f64).floor() as usize].clone()
                    })
                }
                _ => Err(script_error("\"pickRandom\" needs a list")),
            },
            _ => return None,
        })
    }
}
