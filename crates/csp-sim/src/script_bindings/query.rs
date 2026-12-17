//! The queries of the game API (`Is::Query`).

use std::collections::HashSet;

use csp_lang::interpreter::CallError;
use csp_lang::js::number_to_string;
use csp_lang::Value;
use csp_shared::balance::{RECIPES, ROAD_LINE_MAX_TILES};
use csp_shared::protocol::SeenEntity;
use csp_shared::terrain::{terrain_at, wrap_distance};
use csp_shared::world::{Building, BuildingKind};
use serde_json::{json, Value as Json};

use crate::directive::directives_for;
use crate::queries::building::{
    building_at, construction_at, line_tile, materials_needed, road_line, workplace_good,
};
use crate::queries::city_area::{city_ids_at, in_city_area};
use crate::queries::names::{good_name, kind_name};
use crate::queries::offers::seen_offer;
use crate::queries::standing::organization_label;
use crate::script_deps::last_seen_out_of_sight;
use crate::script_deps::{building_realm, demands_for, pile_at};
use crate::sight::buildings_around;
use crate::waypoints::waypoints_of;
use crate::world_index::{buildings_of_city, city_by_id, residents_of};

use super::args::{field, js_stringify, plain, spot, tile};
use super::values::{as_view, host_error, merge, script_error, terrain_name, to_json, untagged};
use super::ScriptBindings;

impl<'a> ScriptBindings<'a> {
    /// The data a query answers, before its view (`queries[name]`).
    pub(super) fn query(&self, name: &str, args: &[Value]) -> Result<Json, CallError> {
        let world = self.world();
        let size = self.size();
        let arg = |i: usize| args.get(i);
        let none = Json::Null;
        Ok(match name {
            "residents" => self.seen_of("resident", |s, id| Some(s.resident_extras(id))),
            "buildings" => self.seen_of("building", |s, id| Some(s.building_extras(id))),
            "cities" => self.seen_of("city", |s, id| Some(s.occupation_seen(id))),
            "horses" => self.seen_of("horse", |_, _| None),
            "carriages" => self.seen_of("carriage", |_, _| None),
            "vessels" => self.seen_of("vessel", |_, _| None),
            "machines" => self.seen_of("machine", |_, _| None),
            "traders" => self.seen_of("trader", |_, _| None),
            "piles" => self.seen_of("pile", |_, _| None),
            "nodes" => Json::Array(
                world
                    .nodes
                    .iter()
                    .filter(|n| (self.ctx.explored)(n.x as i32, n.y as i32))
                    // A node that came into being since they explored there is not known yet
                    // (`CONTEXT.md`: Running dry).
                    .filter(|n| {
                        !crate::new_veins::vein_unseen_by(world, &n.id, self.ctx.sender.user_id)
                    })
                    .map(node_view)
                    .collect(),
            ),
            "nodesInSight" => {
                let kind = arg(0).filter(|v| !v.is_null());
                let wanted = match kind {
                    None => None,
                    Some(Value::String(k))
                        if csp_shared::chunks::NODE_KINDS.contains(&k.as_ref()) =>
                    {
                        Some(k.to_string())
                    }
                    Some(other) => {
                        return Err(script_error(format!(
                            "\"nodesInSight\" needs a node kind, not {}",
                            csp_lang::interpreter::describe(other)
                        )))
                    }
                };
                Json::Array(
                    world
                        .nodes
                        .iter()
                        .filter(|n| {
                            let k = serde_json::to_value(n.kind).ok();
                            wanted.as_ref().is_none_or(|w| {
                                k.as_ref().and_then(Json::as_str) == Some(w.as_str())
                            }) && self.in_sight((n.x as i32, n.y as i32))
                        })
                        .map(node_view)
                        .collect(),
                )
            }
            "lastSeen" => {
                if self.npc() {
                    Json::Array(vec![])
                } else {
                    serde_json::to_value(last_seen_out_of_sight(
                        world,
                        self.ctx.index,
                        self.ctx.sender.user_id,
                    ))
                    .unwrap_or(Json::Null)
                }
            }
            "offers" => {
                if world.offers.is_empty() {
                    return Ok(Json::Array(vec![]));
                }
                let known: HashSet<&str> = self
                    .seen()
                    .iter()
                    .filter_map(|e| {
                        let SeenEntity::Building(b) = e else { return None };
                        Some(b.building.id.as_str())
                    })
                    .collect();
                let side = self.side.as_deref();
                Json::Array(
                    world
                        .offers
                        .iter()
                        .filter(|o| {
                            side.is_some() && Some(o.realm_id.as_str()) == side
                                || o.direct.as_ref().is_some_and(|d| Some(d.to_id.as_str()) == side)
                                || (known.contains(o.storage_id.as_str())
                                    && !o.direct.as_ref().is_some_and(|d| d.carried.is_some()))
                        })
                        .map(|o| serde_json::to_value(seen_offer(o)).unwrap_or(Json::Null))
                        .collect(),
                )
            }
            "directives" => {
                serde_json::to_value(directives_for(world, |org| organization_label(world, org)))
                    .unwrap_or(none)
            }
            "withMemory" => {
                let Some(Value::String(key)) = arg(0) else {
                    return Err(script_error("\"withMemory\" needs a key"));
                };
                let wanted = js_stringify(&plain(arg(1))?.unwrap_or(Json::Null));
                Json::Array(
                    residents_of(world, self.side.as_deref().unwrap_or(""))
                        .iter()
                        .map(|&i| &world.residents[i as usize])
                        .filter(|r| {
                            self.own(r)
                                && r.script.as_ref().is_some_and(|s| {
                                    js_stringify(s.memory.get(key.as_ref()).unwrap_or(&Json::Null))
                                        == wanted
                                })
                        })
                        .map(|r| {
                            let mut m = to_json(r);
                            m.insert("equipped".into(), crate::equipment::equipment_json(r));
                            m.insert("condition".into(), crate::wear::condition_json(world, r));
                            m.insert("reach".into(), crate::queries::combat::reach_json(world, r));
                            let s = r.script.as_ref().expect("filtered");
                            m.insert(
                                "script".into(),
                                json!({ "scriptId": s.script_id, "memory": s.memory }),
                            );
                            Json::Object(as_view(world, m))
                        })
                        .collect(),
                )
            }
            "building" => {
                self.building_by(arg(0)).and_then(|b| self.as_seen_building(b)).unwrap_or(none)
            }
            "buildingAt" => {
                let at = tile(arg(0), arg(1), "buildingAt")?;
                match building_at(world, at.0, at.1, size) {
                    Some(b) if self.own_building(b) || self.in_sight(at) => {
                        self.as_seen_building(b).unwrap_or(none)
                    }
                    _ => none,
                }
            }
            "inCityArea" => {
                let at = tile(arg(1), arg(2), "inCityArea")?;
                let city = arg(0).and_then(Value::as_str).and_then(|id| city_by_id(world, id));
                let Some(city) = city else { return Ok(Json::Bool(false)) };
                let ours = self.side.is_some()
                    && (if self.npc() { Some(&city.id) } else { city.realm_id.as_ref() })
                        == self.side.as_ref();
                Json::Bool(
                    (ours || self.in_sight(at))
                        && in_city_area(world, &city.id, f64::from(at.0), f64::from(at.1), size),
                )
            }
            "cityAreaAt" => {
                let at = tile(arg(0), arg(1), "cityAreaAt")?;
                let here = city_ids_at(world, f64::from(at.0), f64::from(at.1), size);
                let ours = here.iter().find(|id| {
                    world.cities.iter().find(|c| &&c.id == id).is_some_and(|city| {
                        self.side.is_some()
                            && (if self.npc() { Some(&city.id) } else { city.realm_id.as_ref() })
                                == self.side.as_ref()
                    })
                });
                match (ours, here.first()) {
                    (Some(id), _) => json!(id),
                    (None, Some(id)) if self.in_sight(at) => json!(id),
                    _ => none,
                }
            }
            "outsidersIn" => {
                let city = arg(0).and_then(Value::as_str).and_then(|id| city_by_id(world, id));
                let Some(ids) = city.and_then(|c| c.outsiders.as_ref()) else {
                    return Ok(Json::Array(vec![]));
                };
                let ids: HashSet<&String> = ids.iter().collect();
                Json::Array(
                    self.seen()
                        .iter()
                        .filter(|e| matches!(e, SeenEntity::Resident(r) if ids.contains(&r.id)))
                        .map(|e| {
                            let rest = untagged(e);
                            let id = rest
                                .get("id")
                                .and_then(Json::as_str)
                                .unwrap_or_default()
                                .to_string();
                            // The same resident as `residents()` gives, `equipped` and all (#1888).
                            let extras = self.resident_extras(&id);
                            Json::Object(as_view(world, merge(rest, Some(extras))))
                        })
                        .collect(),
                )
            }
            "pileAt" => {
                let at = tile(arg(0), arg(1), "pileAt")?;
                if !self.in_sight(at) {
                    return Ok(none);
                }
                pile_at(world, f64::from(at.0), f64::from(at.1), size)
                    .map_or(none, |p| serde_json::to_value(&p.goods).unwrap_or(Json::Null))
            }
            "outputOf" => {
                let Some(b) = self.building_of(arg(0)) else { return Ok(Json::Array(vec![])) };
                if !(self.own_building(b)
                    || self.in_sight((b.x as i32, b.y as i32))
                    || self.last_saw(b).is_some())
                {
                    return Ok(Json::Array(vec![]));
                }
                let goods: Vec<Json> = match RECIPES.get(kind_name(b.kind)) {
                    Some(recipes) => {
                        let mut out: Vec<&str> = Vec::new();
                        for r in recipes {
                            for (g, _) in r.output.0 {
                                if !out.contains(g) {
                                    out.push(g);
                                }
                            }
                        }
                        out.into_iter().map(|g| json!(g)).collect()
                    }
                    None => workplace_good(world, b, None)
                        .into_iter()
                        .map(|g| json!(good_name(g)))
                        .collect(),
                };
                Json::Array(goods)
            }
            "wornBuildings" => {
                let city = arg(0).and_then(Value::as_str).and_then(|id| city_by_id(world, id));
                let ours = city.is_some_and(|c| {
                    self.side.is_some()
                        && (if self.npc() { Some(&c.id) } else { c.realm_id.as_ref() })
                            == self.side.as_ref()
                });
                let Some(city) = city.filter(|_| ours) else { return Ok(Json::Array(vec![])) };
                let near = self.resident.map(|_| (self.me().x as i32, self.me().y as i32));
                let of_city = buildings_of_city(world, &city.id).map(|(_, b)| (b.x, b.y));
                let mut worn: Vec<&Building> = buildings_around(world, of_city, size)
                    .into_iter()
                    .map(|i| &world.buildings[i])
                    .filter(|b| {
                        crate::repair::decays(b)
                            && crate::repair::repairable(b)
                            && (self.own_building(b)
                                || (b.city_id.is_none() && building_realm(world, b).is_none()))
                            && in_city_area(world, &city.id, b.x, b.y, size)
                    })
                    .collect();
                let away = |b: &Building| {
                    near.map_or(0.0, |at| wrap_distance(size, at, (b.x as i32, b.y as i32)))
                };
                worn.sort_by(|a, b| {
                    let lost = |x: &Building| x.decay.unwrap_or(0.0);
                    lost(b)
                        .total_cmp(&lost(a))
                        .then_with(|| away(a).total_cmp(&away(b)))
                        .then_with(|| a.id.cmp(&b.id))
                });
                Json::Array(worn.into_iter().filter_map(|b| self.as_seen_building(b)).collect())
            }
            "materialsNeeded" => {
                let Some(b) = self.building_of(arg(0)).filter(|b| b.site.is_some()) else {
                    return Ok(Json::Array(vec![]));
                };
                if !(self.own_building(b) || self.in_sight((b.x as i32, b.y as i32))) {
                    return Ok(Json::Array(vec![]));
                }
                Json::Array(
                    materials_needed(b)
                        .iter()
                        .map(|(g, u)| json!({ "good": good_name(*g), "units": u }))
                        .collect(),
                )
            }
            "repairNeeded" => {
                let b = self.building_of(arg(0)).filter(|b| crate::repair::repairable(b));
                let Some(b) = b else { return Ok(Json::Array(vec![])) };
                if !(self.own_building(b) || self.in_sight((b.x as i32, b.y as i32))) {
                    return Ok(Json::Array(vec![]));
                }
                Json::Array(
                    crate::repair::repair_materials_needed(b)
                        .iter()
                        .map(|(g, u)| json!({ "good": good_name(*g), "units": u }))
                        .collect(),
                )
            }
            "terrainAt" => {
                let at = tile(arg(0), arg(1), "terrainAt")?;
                if !(self.ctx.explored)(at.0, at.1) {
                    return Ok(none);
                }
                terrain_name(terrain_at(self.ctx.terrain, at.0, at.1)).map_or(none, |n| json!(n))
            }
            "distance" => {
                json!(wrap_distance(size, spot(arg(0), "distance")?, spot(arg(1), "distance")?))
            }
            "lineTiles" => self.line_tiles(arg(0), arg(1))?,
            "demands" => {
                if self.side.is_none() || self.npc() {
                    Json::Array(vec![])
                } else {
                    Json::Array(demands_for(world, self.side.as_deref().expect("checked")))
                }
            }
            "realm" => {
                // My own realm without an id; only it shows its heir (`CONTEXT.md`: Heir).
                let id = arg(0).and_then(Value::as_str).or(self.side.as_deref());
                match id.and_then(|id| world.realms.iter().find(|r| r.id == id)) {
                    Some(r) => json!({
                        "id": r.id,
                        "heir": r.heir_id.as_ref().filter(|_| self.side.as_deref() == Some(&r.id)),
                    }),
                    None => none,
                }
            }
            "knownTopics" => {
                // My realm's, or my NPC city's (`docs/context/research.md`: Knowing a topic).
                let knower = self.side.as_deref();
                let known = knower.map(|k| crate::research::knowledge::known_topics(world, k));
                Json::Array(
                    known
                        .unwrap_or_default()
                        .into_iter()
                        .map(|(t, level)| {
                            let gain = crate::research::effects::topic_gain(t, level);
                            json!({ "topic": t.name(), "level": level, "gain": gain })
                        })
                        .collect(),
                )
            }
            "waypoints" => {
                if self.npc() {
                    Json::Array(vec![])
                } else {
                    serde_json::to_value(waypoints_of(world, self.ctx.sender.user_id))
                        .unwrap_or(none)
                }
            }
            _ if self.resident.is_some() => self.resident_query(name, args)?,
            _ => return Err(host_error(format!("the script binding {name} is not implemented"))),
        })
    }

    /// `lineTiles(line, from)`: the line's tiles still to build, nearest `from` first.
    pub(super) fn line_tiles(
        &self,
        line: Option<&Value>,
        from: Option<&Value>,
    ) -> Result<Json, CallError> {
        let world = self.world();
        let size = self.size();
        let building = match field(line, "building").as_ref().and_then(Value::as_str) {
            Some("road") => BuildingKind::Road,
            Some("wall") => BuildingKind::Wall,
            _ => {
                return Err(script_error(
                    "\"lineTiles\" needs a line: {building: \"road\" or \"wall\", from, to}",
                ))
            }
        };
        let material = (building == BuildingKind::Wall
            && field(line, "material").as_ref().and_then(Value::as_str) == Some("stone"))
        .then_some(csp_shared::world::WallMaterial::Stone);
        let start = spot(field(line, "from").as_ref(), "lineTiles")?;
        let to = spot(field(line, "to").as_ref(), "lineTiles")?;
        let tiles = road_line(start, to, size);
        if tiles.len() as f64 > ROAD_LINE_MAX_TILES {
            return Err(script_error(format!(
                "\"lineTiles\" covers at most {} tiles",
                number_to_string(ROAD_LINE_MAX_TILES)
            )));
        }
        let mut out: Vec<(i32, i32, Option<String>, BuildingKind)> = Vec::new();
        for (x, y) in tiles {
            if self.in_sight((x, y)) {
                let terrain =
                    Some(self.ctx.terrain as &dyn crate::queries::building::TerrainLookup);
                if let Some(t) = line_tile(world, building, material, x, y, terrain) {
                    out.push((t.x, t.y, t.site_id, t.building));
                }
                continue;
            }
            let site = construction_at(world, x, y, building);
            let own_site =
                site.filter(|s| s.site.is_some() && s.kind == building && self.own_building(s));
            out.push((x, y, own_site.map(|s| s.id.clone()), building));
        }
        if from.is_some_and(|f| !f.is_null()) {
            let near = spot(from, "lineTiles")?;
            out.sort_by(|a, b| {
                wrap_distance(size, near, (a.0, a.1)).total_cmp(&wrap_distance(
                    size,
                    near,
                    (b.0, b.1),
                ))
            });
        }
        Ok(Json::Array(
            out.into_iter()
                .map(
                    |(x, y, s, b)| json!({ "x": x, "y": y, "siteId": s, "building": kind_name(b) }),
                )
                .collect(),
        ))
    }
}

/// A node as a script sees it (the `node` view): every field, `richness` too while it is normal,
/// which a save leaves out.
pub(super) fn node_view(n: &csp_shared::world::ResourceNode) -> Json {
    let mut v = serde_json::to_value(n).unwrap_or(Json::Null);
    if let Json::Object(m) = &mut v {
        m.insert("richness".into(), serde_json::to_value(n.richness).unwrap_or(Json::Null));
        // How a vein stands is never a number (`CONTEXT.md`: Running dry).
        m.remove("stock");
    }
    v
}
