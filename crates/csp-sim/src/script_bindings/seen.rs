//! What a script sees and owns: the seen things, its own residents and buildings and their
//! extras.

use crate::world_index::{building_by_id, building_index, city_index, resident_by_id};
use std::collections::HashSet;
use std::sync::Arc;

use csp_lang::interpreter::CallError;
use csp_lang::Value;
use csp_shared::protocol::SeenEntity;
use csp_shared::terrain::terrain_at;
use csp_shared::world::{Building, BuildingKind, Remembered, Resident, ResidentOrder};
use serde_json::{json, Map, Value as Json};

use crate::crimes::known_thieves;
use crate::queries::building::{teacher_at, trainees_of};
use crate::queries::names::{good_name, kind_name};
use crate::queries::offers::{offers_at, seen_offer};
use crate::script_deps::occupation_ticks_left;
use crate::script_deps::{building_realm, free_stock, pile_at};
use crate::script_views::{script_view, ScriptType};
use crate::sight::Spot;
use crate::vein_stands::vein_seen_by;

use super::args::{field, tile};
use super::values::{
    as_view, field_value, merge, number, numbers_view, seen_is, text, to_json, untagged,
};
use super::ScriptBindings;

impl<'a> ScriptBindings<'a> {
    pub(super) fn seen(&self) -> &Arc<Vec<SeenEntity>> {
        self.seen.get_or_init(|| (self.ctx.seen)())
    }

    /// What in sight a building or a city is looked for in: the places in sight, whose buildings
    /// and cities are `seen`'s in the same order, or `seen` itself.
    pub(super) fn seen_places(&self) -> &Arc<Vec<SeenEntity>> {
        match self.ctx.places {
            Some(places) => self.places.get_or_init(places),
            None => self.seen(),
        }
    }

    /// Whether the side sees a tile (`inSight`).
    pub(super) fn in_sight(&self, (x, y): (i32, i32)) -> bool {
        self.side.is_some()
            && self
                .eyes
                .get_or_init(|| (self.ctx.eyes)())
                .sees(Spot { x: f64::from(x), y: f64::from(y) })
    }

    /// Fills in `pickedOver` on each tile view a query answers with, also within the views and
    /// lists it holds (`CONTEXT.md`: Patch): whether the tile's patch is gone, `false` for a tile
    /// with no patch; left null for a tile out of sight, which the side can't tell.
    pub(super) fn mark_picked_over(&self, data: &mut Json, ty: ScriptType) {
        match (data, ty) {
            (Json::Array(items), ScriptType::List(of)) => {
                for item in items {
                    self.mark_picked_over(item, *of);
                }
            }
            (Json::Object(record), ScriptType::View("tile")) => {
                let at = |k: &str| record.get(k).and_then(Json::as_f64).map(|n| n.floor() as i32);
                let (Some(x), Some(y)) = (at("x"), at("y")) else { return };
                let size = self.size();
                let (x, y) =
                    (csp_shared::terrain::wrap(x, size), csp_shared::terrain::wrap(y, size));
                if !self.in_sight((x, y)) {
                    return;
                }
                let has = crate::gathering::has_patch(terrain_at(self.ctx.terrain, x, y));
                let gone = has && crate::gathering::picked_over(self.world(), x, y);
                record.insert("pickedOver".into(), Json::Bool(gone));
            }
            (Json::Object(record), ScriptType::View(view)) => {
                for f in script_view(view).map_or(&[][..], |v| v.fields) {
                    if let Some(inner) = record.get_mut(f.name) {
                        self.mark_picked_over(inner, f.r#type);
                    }
                }
            }
            _ => {}
        }
    }

    /// Whether a resident is the side's own (`own`).
    pub(super) fn own(&self, r: &Resident) -> bool {
        let Some(side) = &self.side else { return false };
        if self.npc() {
            r.owner.is_none() && r.city_id.as_ref() == Some(side)
        } else {
            r.owner.as_ref() == Some(side)
        }
    }

    /// A building of one of the side's own cities, or an outpost storage of its realm
    /// (`ownBuilding`).
    pub(super) fn own_building(&self, b: &Building) -> bool {
        let Some(side) = &self.side else { return false };
        if self.npc() {
            b.city_id.as_ref() == Some(side)
        } else {
            building_realm(self.world(), b).as_ref() == Some(side)
        }
    }

    /// `{ script: { scriptId, memory } }` for one of the side's own residents running a script
    /// (`ownMemory`).
    pub(super) fn own_memory(&self, id: &str) -> Option<Map<String, Json>> {
        let r = resident_by_id(self.world(), id).filter(|r| self.own(r))?;
        let s = r.script.as_ref()?;
        let mut m = Map::new();
        m.insert("script".into(), json!({ "scriptId": s.script_id, "memory": s.memory }));
        Some(m)
    }

    pub(super) fn resident_extras(&self, id: &str) -> Map<String, Json> {
        let thieves = self.thieves.get_or_init(|| match &self.side {
            Some(side) => known_thieves(self.world(), side),
            None => HashSet::new(),
        });
        let mut m = self.own_memory(id).unwrap_or_default();
        m.insert("knownThief".into(), Json::Bool(thieves.contains(id)));
        // The slots as the rules count them, an empty one too (`CONTEXT.md`: Equipment).
        if let Some(r) = self.ctx.index.resident_by_id(self.world(), id) {
            m.insert("equipped".into(), crate::equipment::equipment_json(r));
            // The condition of the gear only for the side carrying it (`CONTEXT.md`: Wear).
            let condition = self.own(r).then(|| crate::wear::condition_json(self.world(), r));
            m.insert("condition".into(), condition.unwrap_or(Json::Null));
            m.insert("reach".into(), crate::queries::combat::reach_json(self.world(), r));
        }
        m
    }

    /// Who teaches what and who trains at a training ground (`teachingAt`).
    pub(super) fn teaching_at(&self, id: &str) -> Option<Map<String, Json>> {
        let world = self.world();
        let ground =
            building_by_id(world, id).filter(|b| b.kind == BuildingKind::TrainingGround)?;
        let teacher = teacher_at(ground, &world.residents, self.size());
        let trainees: Vec<Json> = trainees_of(ground, &world.residents, self.size())
            .iter()
            .map(|r| json!(r.id))
            .collect();
        let mut m = Map::new();
        if let Some(t) = teacher {
            if let Some(ResidentOrder::Teach(o)) = &t.order {
                m.insert("teacher".into(), json!(t.id));
                m.insert("subject".into(), json!(o.subject));
            }
        }
        m.insert("trainees".into(), Json::Array(trainees));
        Some(m)
    }

    /// Who researches at an Academy, and how far the side's realm has come on its topic
    /// (`docs/context/research.md`: Academy): the progress only for the side's own.
    pub(super) fn academy_at(&self, id: &str) -> Option<Map<String, Json>> {
        let world = self.world();
        let academy = building_by_id(world, id).filter(|b| b.kind == BuildingKind::Academy)?;
        let scholars: Vec<Json> = crate::research::scholars_of(world, academy)
            .iter()
            .map(|r| json!(r.id))
            .collect();
        let mut m = Map::new();
        m.insert("scholars".into(), Json::Array(scholars));
        let progress = match (academy.topic, self.side.as_deref()) {
            (Some(topic), Some(side)) if self.own_building(academy) => {
                crate::research::progress_share(world, side, topic)
            }
            _ => None,
        };
        m.insert("progress".into(), progress.map_or(Json::Null, |p| json!(p)));
        Some(m)
    }

    /// The realm's own Workplace settings for a building (`settingsAt`).
    pub(super) fn settings_at(&self, id: &str) -> Option<Map<String, Json>> {
        let side = self.side.as_ref().filter(|_| !self.npc())?;
        let settings = self.world().workplace_settings.get(side)?.get(id)?;
        let mut m = Map::new();
        m.insert("workSettings".into(), serde_json::to_value(settings).ok()?);
        Some(m)
    }

    /// How the vein under a workplace on a node stands, as the side sees it (`CONTEXT.md`: Running
    /// dry): only while its realm or an ally works it.
    pub(super) fn vein_word_at(&self, b: &Building) -> Option<csp_shared::world::VeinWord> {
        vein_seen_by(self.world(), b, self.side.as_ref()?)
    }

    /// `vein` of the workplace `id` (`vein_word_at`), left out where it is null.
    pub(super) fn vein_at(&self, id: &str) -> Option<Map<String, Json>> {
        let b = building_index(self.world(), id).map(|i| &self.world().buildings[i])?;
        let word = self.vein_word_at(b)?;
        let mut m = Map::new();
        m.insert("vein".into(), Json::String(word.name().into()));
        Some(m)
    }

    /// `condition` of a finished building that decays, in words (`CONTEXT.md`: Decay): seen by
    /// everyone who sees the building.
    pub(super) fn condition_at(b: &Building) -> Option<Map<String, Json>> {
        let word = crate::repair::condition_of(b)?;
        let mut m = Map::new();
        m.insert("condition".into(), Json::String(word.name().into()));
        Some(m)
    }

    /// At a storage, its offers, and at one of the side's own the goods it can take (`offersOf`).
    pub(super) fn offers_of(&self, b: &Building) -> Option<Map<String, Json>> {
        let world = self.world();
        if world.offers.is_empty() {
            return None;
        }
        let offers = offers_at(world, &b.id);
        if offers.is_empty() {
            return None;
        }
        let mut m = Map::new();
        m.insert(
            "offers".into(),
            Json::Array(
                offers
                    .into_iter()
                    .map(|o| serde_json::to_value(seen_offer(o)).unwrap_or(Json::Null))
                    .collect(),
            ),
        );
        if self.own_building(b) {
            m.insert(
                "stock".into(),
                serde_json::to_value(free_stock(world, b)).unwrap_or(Json::Null),
            );
        }
        Some(m)
    }

    pub(super) fn building_extras(&self, id: &str) -> Map<String, Json> {
        let mut m = self.teaching_at(id).unwrap_or_default();
        m = merge(m, self.academy_at(id));
        m = merge(m, self.settings_at(id));
        m = merge(m, self.vein_at(id));
        if !self.world().offers.is_empty() {
            if let Some(b) = building_index(self.world(), id).map(|i| &self.world().buildings[i]) {
                m = merge(m, self.offers_of(b));
            }
        }
        m
    }

    /// A building as `building(id)` gives it (`asSeenBuilding`): one of the side's own as it is,
    /// another's as the Player sees it; `None` when they don't.
    pub(super) fn as_seen_building(&self, b: &Building) -> Option<Json> {
        if self.own_building(b) {
            let m = merge(merge(to_json(b), self.settings_at(&b.id)), self.offers_of(b));
            let m = merge(m, self.academy_at(&b.id));
            let m = merge(merge(m, self.vein_at(&b.id)), Self::condition_at(b));
            return Some(Json::Object(m));
        }
        // What is in sight holds a building just when the eyes see its footprint (`places`):
        // one out of sight is nothing, without working out all that is in sight.
        self.side.as_ref()?;
        let eyes = self.eyes.get_or_init(|| (self.ctx.eyes)());
        if !eyes.building_seen(crate::queries::names::placed(b)) {
            return None;
        }
        let shown = match self.ctx.place {
            Some(place) => place(b)?,
            None => self
                .seen_places()
                .iter()
                .find(|e| matches!(e, SeenEntity::Building(sb) if sb.building.id == b.id))?
                .clone(),
        };
        let m = merge(untagged(&shown), Some(self.building_extras(&b.id)));
        Some(Json::Object(merge(m, Self::condition_at(b))))
    }

    /// One of the side's own buildings as `building(id)` gives it, built from the struct rather
    /// than through its plain data (#1092): the same value. `None` for one with offers, whose
    /// `stock` and `offers` come from them; that one goes through its plain data.
    pub(super) fn own_building_view(&self, b: &Building) -> Option<Value> {
        if self.offers_of(b).is_some() {
            return None;
        }
        let settings = self
            .side
            .as_ref()
            .filter(|_| !self.npc())
            .and_then(|side| self.world().workplace_settings.get(side)?.get(&b.id));
        let fields = script_view("building").map_or(&[][..], |v| v.fields);
        let academy = self.academy_at(&b.id).unwrap_or_default();
        Some(Value::frozen_fields(fields.iter().map(|f| {
            let value = match f.name {
                "id" => Value::string(&b.id),
                "kind" => Value::string(kind_name(b.kind)),
                "cityId" => text(b.city_id.as_ref()),
                "realmId" => text(b.realm_id.as_ref()),
                "x" => number(b.x),
                "y" => number(b.y),
                "stock" => {
                    b.stock.as_ref().map_or(Value::Null, |s| numbers_view("goods", s, good_name))
                }
                "site" => field_value(&b.site, f.r#type),
                "teardown" => b.teardown.map_or(Value::Null, number),
                "closed" => b.closed.map_or(Value::Null, Value::Bool),
                "damage" => b.damage.map_or(Value::Null, number),
                "workSettings" => settings.map_or(Value::Null, |s| field_value(s, f.r#type)),
                "topic" => b.topic.map_or(Value::Null, |t| Value::string(t.name())),
                "scholars" | "progress" => {
                    academy.get(f.name).map_or(Value::Null, |v| field_value(v, f.r#type))
                }
                "vein" => self.vein_word_at(b).map_or(Value::Null, |w| Value::string(w.name())),
                "condition" => {
                    crate::repair::condition_of(b).map_or(Value::Null, |c| Value::string(c.name()))
                }
                // A building's `prices` and `offers` come with its offers, `teacher`,
                // `subject` and `trainees` with another's.
                _ => Value::Null,
            };
            (f.name, value)
        })))
    }

    /// The queries answered straight as script values, without plain data in between (#1092):
    /// `building` of one of the side's own without offers, and `pileAt`. `None` for the rest.
    pub(super) fn direct_query(
        &self,
        name: &str,
        args: &[Value],
    ) -> Option<Result<Value, CallError>> {
        match name {
            "building" => {
                let Some(b) = self.building_by(args.first()) else { return Some(Ok(Value::Null)) };
                if !self.own_building(b) {
                    return None;
                }
                self.own_building_view(b).map(Ok)
            }
            "pileAt" => Some(tile(args.first(), args.get(1), "pileAt").map(|at| {
                if !self.in_sight(at) {
                    return Value::Null;
                }
                pile_at(self.world(), f64::from(at.0), f64::from(at.1), self.size())
                    .map_or(Value::Null, |p| numbers_view("goods", &p.goods, good_name))
            })),
            _ => None,
        }
    }

    /// The building as the Player remembers it (`lastSaw`); an NPC city has no memory.
    pub(super) fn last_saw(&self, b: &Building) -> Option<Json> {
        if self.npc() {
            return None;
        }
        let memory = self.world().last_seen.get(&self.ctx.sender.user_id)?;
        let remembered =
            memory.iter().find(|e| matches!(e, Remembered::Building(rb) if rb.id == b.id))?;
        Some(Json::Object(merge(to_json(remembered), self.settings_at(&b.id))))
    }

    /// Who occupies a seen city's town hall and the ticks left (`occupationSeen`).
    // Picks the seen cities: every other kind of seen thing, also one to come, is no city.
    #[allow(clippy::wildcard_enum_match_arm)]
    pub(super) fn occupation_seen(&self, id: &str) -> Map<String, Json> {
        let mut m = Map::new();
        let city = self.seen_places().iter().find_map(|e| match e {
            SeenEntity::City(c) if c.city.id == id => Some(c),
            _ => None,
        });
        let occupation = city.and_then(|c| {
            let o = c.city.occupation.as_ref()?;
            let world_city = city_index(self.world(), &c.city.id[..]).map(|i| &self.world().cities[i])?;
            Some(json!({ "realmId": o.realm_id, "ticksLeft": occupation_ticks_left(self.world(), world_city) }))
        });
        m.insert("occupation".into(), occupation.unwrap_or(Json::Null));
        m
    }

    /// What is seen of one kind, with extras by id (`seenOf`).
    pub(super) fn seen_of(
        &self,
        is: &str,
        add: impl Fn(&Self, &str) -> Option<Map<String, Json>>,
    ) -> Json {
        let items = self
            .seen()
            .iter()
            .filter(|e| seen_is(e) == is)
            .map(|e| {
                let rest = untagged(e);
                let id = rest.get("id").and_then(Json::as_str).unwrap_or_default().to_string();
                Json::Object(as_view(self.world(), merge(rest, add(self, &id))))
            })
            .collect();
        Json::Array(items)
    }

    /// A building by an id a query was given (`buildingById`).
    pub(super) fn building_by(&self, v: Option<&Value>) -> Option<&'a Building> {
        let id = v.and_then(Value::as_str)?;
        // The first with the id, as `find` gives it, by the index.
        self.ctx.index.building_by_id(self.world(), id)
    }

    /// The `id` of a thing a query was given, as a building.
    pub(super) fn building_of(&self, v: Option<&Value>) -> Option<&'a Building> {
        self.building_by(field(v, "id").as_ref())
    }

    pub(super) fn me(&self) -> &'a Resident {
        &self.world().residents[self.resident.expect("a resident's query")]
    }
}
