//! A query's answer as a script value: plain JSON built from the world, turned into a value
//! through its script view (ADR 0011).

use csp_lang::interpreter::{CallError, HostError};
use csp_lang::Value;
use csp_shared::protocol::SeenEntity;
use csp_shared::terrain::Terrain;
use csp_shared::world::{
    AlarmScriptId, Good, Resident, ResidentOrder, SkillName, Stat, StatRecord, Stock, Struck,
    WorldState,
};
use indexmap::IndexMap;
use serde_json::{json, Map, Value as Json};

use crate::queries::names::good_name;
use crate::queries::residents::age_in_years;
use crate::queue::queue_view;
use crate::regions::{Region, RegionKind, Regions};
use crate::script_views::{script_view, ScriptType};
use crate::world_index::resident_index;

/// A terrain byte's name as scripts read it (`TERRAIN_NAMES`).
pub(super) fn terrain_name(t: u8) -> Option<&'static str> {
    Some(match Terrain::from_byte(t)? {
        Terrain::Plains => "plains",
        Terrain::Forest => "forest",
        Terrain::Hills => "hills",
        Terrain::Mountain => "mountain",
        Terrain::Lake => "lake",
        Terrain::Sea => "sea",
        Terrain::Road => "road",
    })
}

pub(super) fn script_error(message: impl Into<String>) -> CallError {
    CallError::Script(message.into())
}

pub(super) fn host_error(message: impl Into<String>) -> CallError {
    CallError::Host(HostError(message.into()))
}

/// Plain data of any serialisable world thing, as the TypeScript's objects hold it.
pub(super) fn to_json<T: serde::Serialize>(t: &T) -> Map<String, Json> {
    match serde_json::to_value(t) {
        Ok(Json::Object(m)) => m,
        _ => Map::new(),
    }
}

/// `{ ...a, ...b }`.
pub(super) fn merge(mut a: Map<String, Json>, b: Option<Map<String, Json>>) -> Map<String, Json> {
    for (k, v) in b.into_iter().flatten() {
        a.insert(k, v);
    }
    a
}

/// A seen thing without its `is` tag (`untagged`).
pub(super) fn untagged(e: &SeenEntity) -> Map<String, Json> {
    let mut m = to_json(e);
    m.shift_remove("is");
    m
}

pub(super) fn seen_is(e: &SeenEntity) -> &'static str {
    match e {
        SeenEntity::Resident(_) => "resident",
        SeenEntity::Building(_) => "building",
        SeenEntity::City(_) => "city",
        SeenEntity::Horse(_) => "horse",
        SeenEntity::Carriage(_) => "carriage",
        SeenEntity::Pile(_) => "pile",
        SeenEntity::Army(_) => "army",
        SeenEntity::Caravan(_) => "caravan",
        SeenEntity::Trader(_) => "trader",
        SeenEntity::Vessel(_) => "vessel",
        SeenEntity::Machine(_) => "machine",
        SeenEntity::Patch(_) => "patch",
    }
}

/// `struckBy` and `struckAt` for who last struck a resident, or nothing once they are gone
/// (`struckView`).
pub(super) fn struck_view(world: &WorldState, struck: &Struck) -> Option<Map<String, Json>> {
    resident_index(world, &struck.by).is_some().then(|| {
        let mut m = Map::new();
        m.insert("struckBy".into(), Json::String(struck.by.clone()));
        m.insert("struckAt".into(), json!(struck.tick));
        m
    })
}

/// A resident (or anything) as its script view shows it (`asView`): its queue as `queueView`, who
/// last struck them, whether they are Down as `down`, the defence and Alarm scripts picked.
pub(super) fn as_view(world: &WorldState, mut r: Map<String, Json>) -> Map<String, Json> {
    let down = r.get("downUntil").is_some_and(|v| !v.is_null())
        || r.get("down") == Some(&Json::Bool(true));
    r.insert("down".into(), Json::Bool(down));
    // Up on the wall walk, whichever side they came from (`CONTEXT.md`: Wall walk).
    let up = r.get("up").is_some_and(|v| !v.is_null() && *v != Json::Bool(false));
    r.insert("up".into(), Json::Bool(up));
    if let Some(q) = r.get("queue").filter(|v| !v.is_null()).cloned() {
        if let Ok(q) = serde_json::from_value(q) {
            r.insert("queue".into(), serde_json::to_value(queue_view(&q)).unwrap_or(Json::Null));
        }
    }
    if let Some(s) = r.get("struck").filter(|v| !v.is_null()).cloned() {
        if let Ok(s) = serde_json::from_value::<Struck>(s) {
            r = merge(r, struck_view(world, &s));
        }
    }
    if let Some(d) = r.get("defenceScriptId").filter(|v| !v.is_null()).cloned() {
        r.insert("defenceScript".into(), d);
    }
    if let Some(a) = r.get("alarmScriptId").filter(|v| !v.is_null()).cloned() {
        r.insert("alarmScript".into(), a);
    }
    r
}

/// A number as plain data turns it: `null` when it isn't finite, as `JSON.stringify` writes it.
pub(super) fn number(n: f64) -> Value {
    if n.is_finite() {
        Value::Number(n)
    } else {
        Value::Null
    }
}

pub(super) fn text(s: Option<&String>) -> Value {
    s.map_or(Value::Null, |s| Value::string(s))
}

/// A field of a world thing as a script value of its view type, through its plain data.
pub(super) fn field_value<T: serde::Serialize>(t: &T, ty: ScriptType) -> Value {
    view_value(&serde_json::to_value(t).unwrap_or(Json::Null), ty)
}

/// A resident's order as its view (`residentOrder`), through its plain data less the path of a
/// moving order: the view has no `path`, and a walk's path can run to hundreds of tiles, each of
/// which would become a JSON object only to be dropped (T89.6).
pub(super) fn order_value(
    order: Option<&ResidentOrder>,
    ty: ScriptType,
    land: Option<&TileLand<'_>>,
) -> Value {
    let Some(order) = order else { return Value::Null };
    let mut order = order.clone();
    if let Some(going) = crate::running::RunningOrder::going_mut(&mut order) {
        *going.path = None;
    }
    view_value_in(&serde_json::to_value(&order).unwrap_or(Json::Null), ty, land)
}

/// Numbers by name as a view of number fields, such as `goods` or `skills`: each field the
/// number `named` gives it, `null` for none.
pub(super) fn numbers_view<K: Copy>(
    view: &'static str,
    entries: &IndexMap<K, f64>,
    name_of: fn(K) -> &'static str,
) -> Value {
    let fields = script_view(view).map_or(&[][..], |v| v.fields);
    Value::frozen_fields(fields.iter().map(|f| {
        let n = entries.iter().find(|(k, _)| name_of(**k) == f.name);
        (f.name, n.map_or(Value::Null, |(_, n)| number(*n)))
    }))
}

/// A stock as the `goods` view: each plain good's units, `null` for none, and its Books as the
/// `books` list of `book` views (`docs/context/research.md`: Book), `null` for none.
pub(super) fn goods_view(stock: &Stock) -> Value {
    let fields = script_view("goods").map_or(&[][..], |v| v.fields);
    Value::frozen_fields(fields.iter().map(|f| {
        if f.name == "books" {
            return (f.name, books_list(stock.iter().map(|(g, n)| (*g, *n))));
        }
        let n = stock.iter().find(|(g, _)| g.book().is_none() && g.name() == f.name);
        (f.name, n.map_or(Value::Null, |(_, n)| number(*n)))
    }))
}

/// The Books among goods as a list of `book` views, `null` for none.
fn books_list(goods: impl Iterator<Item = (Good, f64)>) -> Value {
    let fields = script_view("book").map_or(&[][..], |v| v.fields);
    let books: Vec<Value> = goods
        .filter_map(|(g, n)| Some((g, g.book()?, n)))
        .map(|(g, b, n)| {
            Value::frozen_fields(fields.iter().map(|f| {
                let value = match f.name {
                    "good" => Value::string(&g.key()),
                    "topic" => Value::string(b.topic.name()),
                    "level" => number(f64::from(b.level)),
                    "units" => number(n),
                    _ => Value::Null,
                };
                (f.name, value)
            }))
        })
        .collect();
    if books.is_empty() {
        Value::Null
    } else {
        Value::frozen_list(books)
    }
}

/// A resident's slots as their `equipment` view: the good in each as the rules count it
/// (`CONTEXT.md`: Equipment), `null` for an empty slot.
pub(super) fn equipment_view(r: &Resident) -> Value {
    use crate::equipment::{equipped, Slot};
    let fields = script_view("equipment").map_or(&[][..], |v| v.fields);
    Value::frozen_fields(fields.iter().map(|f| {
        let slot = match f.name {
            "weapon" => Some(Slot::Weapon),
            "shield" => Some(Slot::Shield),
            "armour" => Some(Slot::Armour),
            _ => None,
        };
        let good = slot.and_then(|s| equipped(r, s));
        (f.name, good.map_or(Value::Null, |g| Value::string(good_name(g))))
    }))
}

/// The condition of a resident's equipped pieces and their Tools as their `condition` view
/// (`CONTEXT.md`: Wear, Tools), `null` for an empty slot or no Tools.
pub(super) fn condition_view(world: &WorldState, r: &Resident) -> Value {
    use crate::wear::{condition_name, gear_condition};
    let gear = gear_condition(world, r);
    let fields = script_view("condition").map_or(&[][..], |v| v.fields);
    Value::frozen_fields(fields.iter().map(|f| {
        let c = match f.name {
            "weapon" => gear.weapon,
            "shield" => gear.shield,
            "armour" => gear.armour,
            "tools" => gear.tools,
            _ => None,
        };
        (f.name, c.map_or(Value::Null, |c| Value::string(condition_name(c))))
    }))
}

/// Whether `side` carries `r`'s gear and so sees its condition (`CONTEXT.md`: Wear): a Player's
/// own resident, or a resident of the NPC city the side is.
pub(super) fn carries_gear_of(r: &Resident, side: Option<&str>) -> bool {
    side.is_some_and(|s| match &r.owner {
        Some(o) => o == s,
        None => r.city_id.as_deref() == Some(s),
    })
}

/// A resident's `stats` as their view: each stat's `base` and `trained`.
pub(super) fn stats_view(stats: &StatRecord<Stat>) -> Value {
    let stat = |s: &Stat| {
        let fields = script_view("stat").map_or(&[][..], |v| v.fields);
        Value::frozen_fields(fields.iter().map(|f| {
            let n = match f.name {
                "base" => number(s.base),
                "trained" => number(s.trained),
                _ => Value::Null,
            };
            (f.name, n)
        }))
    };
    let fields = script_view("stats").map_or(&[][..], |v| v.fields);
    Value::frozen_fields(fields.iter().map(|f| {
        let v = match f.name {
            "strength" => stat(&stats.strength),
            "endurance" => stat(&stats.endurance),
            "agility" => stat(&stats.agility),
            "intellect" => stat(&stats.intellect),
            _ => Value::Null,
        };
        (f.name, v)
    }))
}

/// A resident as `me` or an army's member sees itself (`asView` of its plain data, less its
/// `script`, with its `age`), built field by field from the struct rather than through the whole
/// resident as JSON: the same value, for a fraction of the cost (#1092). Its defence and Alarm
/// scripts show to its own side only, and `alarm` (what an alarm told it) when `alarm` is set.
pub(super) fn resident_view(
    world: &WorldState,
    r: &Resident,
    side: Option<&str>,
    alarm: bool,
    land: Option<&TileLand<'_>>,
) -> Value {
    let own = r.owner.as_deref() == side;
    let struck = r.struck.as_ref().filter(|s| resident_index(world, &s.by).is_some());
    let down_until = r.down_until.map_or(Value::Null, number);
    let fields = script_view("resident").map_or(&[][..], |v| v.fields);
    Value::frozen_fields(fields.iter().map(|f| {
        let value = match f.name {
            "id" => Value::string(&r.id),
            "name" => Value::string(&r.name),
            "owner" => text(r.owner.as_ref()),
            "cityId" => text(r.city_id.as_ref()),
            "x" => number(r.x),
            "y" => number(r.y),
            "health" => number(r.health),
            "hunger" => number(r.hunger),
            "down" => Value::Bool(!down_until.is_null()),
            "downUntil" => down_until.clone(),
            "struckBy" => struck.map_or(Value::Null, |s| Value::string(&s.by)),
            "struckAt" => struck.map_or(Value::Null, |s| number(s.tick)),
            "defenceScript" => match r.defence_script_id.filter(|_| own) {
                Some(id) => Value::Number(id as f64),
                None => Value::Null,
            },
            "alarmScript" => match r.alarm_script_id.as_ref().filter(|_| own) {
                Some(AlarmScriptId::Script(id)) => Value::Number(*id as f64),
                Some(AlarmScriptId::Off(_)) => Value::string("none"),
                None => Value::Null,
            },
            "alarm" => match r.script.as_ref().and_then(|s| s.alarm.as_ref()).filter(|_| alarm) {
                Some(a) => field_value(a, f.r#type),
                None => Value::Null,
            },
            "bornAt" => number(r.born_at),
            "age" => number(age_in_years(r.born_at, world.tick as f64)),
            "lifespan" => number(r.lifespan),
            "stats" => stats_view(&r.stats),
            "skills" => numbers_view("skills", &r.skills, SkillName::name),
            "carried" => goods_view(&r.carried),
            "equipped" => equipment_view(r),
            "condition" if carries_gear_of(r, side) => condition_view(world, r),
            "reach" => crate::queries::combat::shot_reach(world, r).map_or(Value::Null, number),
            "order" => order_value(r.order.as_ref(), f.r#type, land),
            "orderEnded" => field_value(&r.order_ended, f.r#type),
            "queue" => match &r.queue {
                Some(q) => field_value(&queue_view(q), f.r#type),
                None => Value::Null,
            },
            "pair" => field_value(&r.pair, f.r#type),
            "carrying" => field_value(&r.carrying, f.r#type),
            "riding" => text(r.riding.as_ref()),
            "aboard" => text(r.aboard.as_ref()),
            "up" => Value::Bool(r.up.is_some()),
            // `knownThief` is for others, and `script` is left out of `me`.
            _ => Value::Null,
        };
        (f.name, value)
    }))
}

/// A resident's plain data as `me` or an army's member shows it, before `asView`: without its
/// `script`, its defence and Alarm scripts for its own side only, what an alarm told it with
/// `alarm`, and its `age`. [`resident_view`] builds the same value without it.
pub(super) fn resident_data(
    world: &WorldState,
    r: &Resident,
    side: Option<&str>,
    alarm: bool,
) -> Map<String, Json> {
    let mut m = to_json(r);
    m.shift_remove("script");
    if r.owner.as_deref() != side {
        m.shift_remove("defenceScriptId");
        m.shift_remove("alarmScriptId");
    }
    if let Some(AlarmScriptId::Off(_)) = &r.alarm_script_id {
        if r.owner.as_deref() == side {
            m.insert("alarmScriptId".into(), json!("none"));
        }
    }
    if alarm {
        if let Some(a) = r.script.as_ref().and_then(|s| s.alarm.as_ref()) {
            m.insert("alarm".into(), serde_json::to_value(a).unwrap_or(Json::Null));
        }
    }
    m.insert("age".into(), json!(age_in_years(r.born_at, world.tick as f64)));
    // The slots as the rules count them, an empty one too (`CONTEXT.md`: Equipment).
    m.insert("equipped".into(), crate::equipment::equipment_json(r));
    let condition = carries_gear_of(r, side).then(|| crate::wear::condition_json(world, r));
    m.insert("condition".into(), condition.unwrap_or(Json::Null));
    m.insert("reach".into(), crate::queries::combat::reach_json(world, r));
    m
}

/// Who last struck any of `members` (`lastStruck`): the latest, if any was.
pub(super) fn last_struck<'r>(members: impl Iterator<Item = &'r Resident>) -> Option<&'r Struck> {
    let mut last: Option<&Struck> = None;
    for m in members {
        if let Some(s) = &m.struck {
            if last.is_none_or(|l| s.tick > l.tick) {
                last = Some(s);
            }
        }
    }
    last
}

/// Plain world data as a script value of `type`, built from its script view (`viewValue`, ADR
/// 0011): an object holds exactly its view's fields, each `null` that the data doesn't hold. A
/// value of the wrong kind for its type is `null`. Frozen, so the script can't change it.
pub fn view_value(data: &Json, ty: ScriptType) -> Value {
    view_value_in(data, ty, None)
}

/// What a tile view tells of the land (`CONTEXT.md`: Region): the region of a tile the Player
/// explored, by its name and kind.
#[derive(Clone, Copy)]
pub struct TileLand<'a> {
    pub regions: &'a Regions,
    pub explored: &'a dyn Fn(i32, i32) -> bool,
}

impl TileLand<'_> {
    /// The region of tile (x, y) if the Player explored it; none on water.
    pub fn region_at(&self, x: i32, y: i32) -> Option<&Region> {
        (self.explored)(x, y).then(|| self.regions.region_at(x, y)).flatten()
    }
}

/// A region kind as a script reads it: `"heartland"`, `"frontier"` or `"island"`.
pub fn region_kind_word(kind: RegionKind) -> &'static str {
    match kind {
        RegionKind::Heartland => "heartland",
        RegionKind::Frontier => "frontier",
        RegionKind::Island => "island",
    }
}

/// [`view_value`], with each tile view's `region` and `regionKind` from `land`: without it they
/// are `null`.
pub(super) fn view_value_in(data: &Json, ty: ScriptType, land: Option<&TileLand<'_>>) -> Value {
    match (data, ty) {
        (Json::Null, _) => Value::Null,
        (_, ScriptType::Any) => Value::from_json(data).freeze(),
        (Json::Number(n), ScriptType::Number) => Value::Number(n.as_f64().unwrap_or(f64::NAN)),
        (Json::String(s), ScriptType::String) => Value::string(s),
        (Json::Bool(b), ScriptType::Boolean) => Value::Bool(*b),
        (Json::Array(items), ScriptType::List(of)) => {
            // Each item comes out frozen already.
            Value::frozen_list(items.iter().map(|d| view_value_in(d, *of, land)).collect())
        }
        (Json::Object(record), ScriptType::View(view)) => {
            let fields = script_view(view).map_or(&[][..], |v| v.fields);
            let region = match (view, land) {
                ("tile", Some(land)) => {
                    let at = |k: &str| record.get(k).and_then(Json::as_f64).map(|n| n.floor());
                    match (at("x"), at("y")) {
                        (Some(x), Some(y)) => land.region_at(x as i32, y as i32),
                        _ => None,
                    }
                }
                _ => None,
            };
            Value::frozen_fields(fields.iter().map(|f| {
                let value = match (view, f.name) {
                    ("tile", "region") => region.map_or(Value::Null, |r| Value::string(&r.name)),
                    ("tile", "regionKind") => {
                        region.map_or(Value::Null, |r| Value::string(region_kind_word(r.kind)))
                    }
                    // Goods written out by name: their Books are the keys naming one.
                    ("goods", "books") => books_list(record.iter().filter_map(|(k, n)| {
                        Some((Good::parse(k).filter(|g| g.book().is_some())?, n.as_f64()?))
                    })),
                    _ => view_value_in(record.get(f.name).unwrap_or(&Json::Null), f.r#type, land),
                };
                (f.name, value)
            }))
        }
        _ => Value::Null,
    }
}
