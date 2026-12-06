//! Reading a call's arguments: places, tiles, spots and short texts.

use csp_lang::interpreter::CallError;
use csp_lang::js::{json_string, number_to_string, trim};
use csp_lang::{plain_value, NotPlain, Value};
use csp_shared::balance::{DOING_MAX_LENGTH, SCRIPT_ACTION_VALUE_MAX};
use csp_shared::world::WorldState;
use serde_json::Value as Json;

use crate::random::{hash_str, Mulberry32};

use super::values::script_error;

/// A script value as plain data for an order request (`plain`), within `SCRIPT_ACTION_VALUE_MAX`
/// characters of JSON; `None` for null or nothing.
pub(super) fn plain(value: Option<&Value>) -> Result<Option<Json>, CallError> {
    let Some(value) = value.filter(|v| !v.is_null()) else { return Ok(None) };
    match plain_value(value, SCRIPT_ACTION_VALUE_MAX as usize) {
        Ok(p) => Ok(Some(p.value)),
        Err(NotPlain::Function) => Err(script_error("A function can’t be passed to an action")),
        Err(NotPlain::Cycle) => {
            Err(script_error("A value that holds itself can’t be passed to an action"))
        }
        Err(NotPlain::Size) => Err(script_error(format!(
            "A value passed to an action can have at most {} characters",
            number_to_string(SCRIPT_ACTION_VALUE_MAX)
        ))),
    }
}

/// A place for `store` and `fetch` (`placeId`): its id, or the id of a thing a script holds.
pub(super) fn place_id(value: &Value) -> Result<Option<Json>, CallError> {
    if let Value::Object(o) = value {
        if let Some(id) = o.borrow().get("id").cloned() {
            return plain(Some(&id));
        }
    }
    plain(Some(value))
}

/// A thing's id, or the id itself; null for nothing given.
pub(super) fn place_or_null(value: Option<&Value>) -> Result<Option<Json>, CallError> {
    match value.filter(|v| !v.is_null()) {
        None => Ok(Some(Json::Null)),
        Some(v) => place_id(v),
    }
}

pub(super) fn whole(v: Option<&Value>) -> Option<i32> {
    v.and_then(Value::as_number).filter(|n| n.fract() == 0.0 && n.is_finite()).map(|n| n as i32)
}

/// Two whole numbers x and y (`tile`).
pub(super) fn tile(
    x: Option<&Value>,
    y: Option<&Value>,
    name: &str,
) -> Result<(i32, i32), CallError> {
    match (whole(x), whole(y)) {
        (Some(x), Some(y)) => Ok((x, y)),
        _ => Err(script_error(format!("\"{name}\" needs a tile: two whole numbers x and y"))),
    }
}

pub(super) fn field(value: Option<&Value>, key: &str) -> Option<Value> {
    match value {
        Some(Value::Object(o)) => o.borrow().get(key).cloned(),
        _ => None,
    }
}

/// Something with `x` and `y`, such as a resident or a building (`spot`).
pub(super) fn spot(value: Option<&Value>, name: &str) -> Result<(i32, i32), CallError> {
    if !matches!(value, Some(Value::Object(_))) {
        return Err(script_error(format!("\"{name}\" needs things with x and y")));
    }
    tile(field(value, "x").as_ref(), field(value, "y").as_ref(), name)
}

/// A short text a script gives `call` (`shortText`): trimmed and cut to `DOING_MAX_LENGTH`
/// UTF-16 units; empty is null.
pub(super) fn short_text(text: Option<&Value>, call: &str) -> Result<Option<String>, CallError> {
    match text {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let t = trim(s);
            let units: Vec<u16> = t.encode_utf16().take(DOING_MAX_LENGTH as usize).collect();
            let cut = String::from_utf16_lossy(&units);
            Ok((!cut.is_empty()).then_some(cut))
        }
        Some(_) => Err(script_error(format!("\"{call}\" needs a text or null"))),
    }
}

/// What `doing(text)` keeps as `memory.doing` (`doingText`).
pub fn doing_text(text: Option<&Value>) -> Result<Option<String>, CallError> {
    short_text(text, "doing")
}

/// The `random` value of a tick (`tickRandom`): drawn from the world's seed, the same for every
/// script.
pub fn tick_random(world: &WorldState) -> f64 {
    let seed = format!("{}:{}:random", world.seed, world.tick);
    Mulberry32::new(f64::from(hash_str(&seed))).next()
}

/// `JSON.stringify` of plain data, numbers written as JavaScript writes them.
pub(super) fn js_stringify(v: &Json) -> String {
    match v {
        Json::Null => "null".into(),
        Json::Bool(b) => b.to_string(),
        Json::Number(n) => number_to_string(n.as_f64().unwrap_or(0.0)),
        Json::String(s) => json_string(s),
        Json::Array(items) => {
            format!("[{}]", items.iter().map(js_stringify).collect::<Vec<_>>().join(","))
        }
        Json::Object(m) => format!(
            "{{{}}}",
            m.iter()
                .map(|(k, v)| format!("{}:{}", json_string(k), js_stringify(v)))
                .collect::<Vec<_>>()
                .join(",")
        ),
    }
}
