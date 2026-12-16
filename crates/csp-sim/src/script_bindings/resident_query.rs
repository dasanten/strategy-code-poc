//! The queries about one resident: `me`, a member of the realm or a seen one.

use csp_lang::interpreter::CallError;
use csp_lang::Value;
use csp_shared::terrain::{is_passable_terrain, terrain_at};
use csp_shared::world::{Building, BuildingKind, Good};
use serde_json::{json, Value as Json};

use crate::explored_edge::{compass, explored_edge, EdgeSearch};
use crate::queries::building::{carriage_can_go_to, input_to_fetch, recipe_for};
use crate::queries::horses::HorseOwner;
use crate::queries::names::{good_name, good_of};
use crate::script_deps::breeding_pair;
use crate::script_deps::{crew_tile, free_stock, units_that_fit};
use crate::walk_time::{walk_time, way_food};
use crate::world_index::buildings_of_kinds;

use super::args::{plain, spot};
use super::values::{host_error, merge, script_error, to_json};
use super::ScriptBindings;

impl<'a> ScriptBindings<'a> {
    /// The queries only a resident's script has.
    pub(super) fn resident_query(&self, name: &str, args: &[Value]) -> Result<Json, CallError> {
        let world = self.world();
        let size = self.size();
        let r = self.me();
        let arg = |i: usize| args.get(i);
        let time = |a: (i32, i32), b: (i32, i32)| {
            walk_time(world, self.ctx.terrain, self.ctx.explored, r, a, b)
        };
        Ok(match name {
            "fits" => {
                let good = arg(0).and_then(Value::as_str).and_then(good_of);
                let Some(good) = good else {
                    return Err(script_error(format!(
                        "\"fits\" needs a good, not {}",
                        arg(0).map_or("undefined".to_string(), csp_lang::interpreter::describe)
                    )));
                };
                json!(units_that_fit(r, good, world.tick as f64))
            }
            "inputToFetch" => {
                let Some(b) = self.building_of(arg(0)).filter(|b| b.site.is_none()) else {
                    return Ok(Json::Array(vec![]));
                };
                if !(self.own_building(b) || self.in_sight((b.x as i32, b.y as i32))) {
                    return Ok(Json::Array(vec![]));
                }
                let makes = arg(1).and_then(Value::as_str);
                let load = if b.kind == BuildingKind::Academy {
                    // What its topic lacks (`docs/context/research.md`: Fetching for an Academy).
                    crate::research::input_to_fetch(world, b, r)
                } else if makes == Some(crate::mending::MEND) {
                    crate::mending::mend_input_to_fetch(world, b)
                } else {
                    let Some(recipe) = recipe_for(b.kind, makes) else {
                        return Ok(Json::Array(vec![]));
                    };
                    input_to_fetch(world, b, recipe, r)
                };
                Json::Array(
                    load.iter()
                        .map(|(g, u)| json!({ "good": good_name(*g), "units": u }))
                        .collect(),
                )
            }
            "breedingPair" => {
                let Some(b) = self.building_of(arg(0)).filter(|b| b.kind == BuildingKind::Stable)
                else {
                    return Ok(Json::Null);
                };
                let Some(side) = &self.side else { return Ok(Json::Null) };
                if !(self.own_building(b) || self.in_sight((b.x as i32, b.y as i32))) {
                    return Ok(Json::Null);
                }
                let owner =
                    if self.npc() { HorseOwner::City(side) } else { HorseOwner::Realm(side) };
                breeding_pair(world, b, owner, Some(&r.id))
                    .map_or(Json::Null, |[a, b]| json!([a.id, b.id]))
            }
            "walkTime" => json!(time(spot(arg(0), "walkTime")?, spot(arg(1), "walkTime")?)),
            "wayFood" => json!(way_food(
                world,
                self.ctx.terrain,
                self.ctx.explored,
                r,
                spot(arg(0), "wayFood")?,
                spot(arg(1), "wayFood")?
            )),
            "exploredEdge" => {
                let toward = arg(1).filter(|v| !v.is_null());
                let toward = match toward {
                    None => None,
                    Some(Value::String(t)) if compass(t).is_some() => Some(t.to_string()),
                    Some(other) => {
                        return Err(script_error(format!(
                            "\"exploredEdge\" needs a compass direction, not {}",
                            csp_lang::interpreter::describe(other)
                        )))
                    }
                };
                let skips: Vec<(i32, i32)> = match arg(2).filter(|v| !v.is_null()) {
                    None => Vec::new(),
                    Some(Value::List(l)) => {
                        let items = l.borrow().items.clone();
                        items
                            .iter()
                            .map(|s| spot(Some(s), "exploredEdge"))
                            .collect::<Result<_, _>>()?
                    }
                    Some(_) => return Err(script_error("\"exploredEdge\" skips a list")),
                };
                let terrain = self.ctx.terrain;
                let riding = r.riding.is_some();
                let can_enter = move |x: i32, y: i32| {
                    if riding {
                        carriage_can_go_to(world, terrain, x, y)
                    } else {
                        is_passable_terrain(terrain_at(terrain, x, y))
                    }
                };
                let edge = match self.ctx.edge {
                    Some(edge) => edge(&can_enter, &skips),
                    None => explored_edge(&EdgeSearch {
                        size,
                        explored: self.ctx.explored,
                        can_enter: &can_enter,
                        from: spot(arg(0), "exploredEdge")?,
                        toward: toward.as_deref(),
                        skip: &skips,
                    }),
                };
                edge.map_or(Json::Null, |(x, y)| json!({ "x": x, "y": y }))
            }
            "gatherTile" => {
                let good = match arg(0) {
                    Some(Value::String(g)) => good_of(g)
                        .filter(|g| crate::gathering::gathered_on(*g).is_some())
                        .ok_or_else(|| {
                            script_error("\"gatherTile\" needs \"wood\", \"stone\" or \"food\"")
                        })?,
                    _ => {
                        return Err(script_error(
                            "\"gatherTile\" needs \"wood\", \"stone\" or \"food\"",
                        ))
                    }
                };
                let from = spot(arg(1), "gatherTile")?;
                let skip: Vec<(i32, i32)> = match arg(2).filter(|v| !v.is_null()) {
                    None => Vec::new(),
                    Some(Value::List(l)) => {
                        let items = l.borrow().items.clone();
                        items
                            .iter()
                            .map(|s| spot(Some(s), "gatherTile"))
                            .collect::<Result<_, _>>()?
                    }
                    Some(_) => return Err(script_error("\"gatherTile\" skips a list")),
                };
                let in_sight = |x: i32, y: i32| self.in_sight((x, y));
                let search = crate::gathering::TileSearch {
                    good,
                    from,
                    skip: &skip,
                    explored: self.ctx.explored,
                    in_sight: &in_sight,
                    user_id: (!self.npc()).then_some(self.ctx.sender.user_id),
                };
                crate::gathering::gather_tile(world, self.ctx.terrain, &search)
                    .map_or(Json::Null, |(x, y)| json!({ "x": x, "y": y }))
            }
            "crewTile" => {
                let Some(b) = self.building_of(arg(0)) else { return Ok(Json::Null) };
                if !(self.own_building(b) || self.in_sight((b.x as i32, b.y as i32))) {
                    return Ok(Json::Null);
                }
                let (x, y) = crew_tile(world, b, r, &|x| self.own(x), size);
                json!({ "x": x, "y": y })
            }
            "storages" => {
                let wanted = plain(arg(1))?;
                let wanted: Option<Vec<Good>> =
                    match wanted {
                        None => None,
                        Some(Json::Array(goods)) => {
                            let parsed: Option<Vec<Good>> =
                                goods.iter().map(|g| g.as_str().and_then(good_of)).collect();
                            Some(parsed.ok_or_else(|| {
                                script_error("\"storages\" needs a list of goods")
                            })?)
                        }
                        Some(_) => return Err(script_error("\"storages\" needs a list of goods")),
                    };
                let holds = |b: &Building| {
                    let free = free_stock(world, b);
                    wanted
                        .as_ref()
                        .is_none_or(|w| w.iter().any(|g| free.get(g).copied().unwrap_or(0.0) > 0.0))
                };
                // A Trade Org city's warehouses hold its goods (`CONTEXT.md`: Warehouse).
                let kinds: &[BuildingKind] = if wanted.is_some() && self.npc() {
                    &[BuildingKind::Storage, BuildingKind::Warehouse]
                } else {
                    &[BuildingKind::Storage]
                };
                // A daughter whose storage doesn't stand yet fetches from its supplying mother's
                // (`CONTEXT.md`: Founding; Daniel, 2026-11-19, #1379).
                let mother = self
                    .side
                    .as_deref()
                    .filter(|_| self.npc())
                    .and_then(|side| crate::npc_founding::supplying_mother(world, side))
                    .map(|c| c.id.clone());
                let mothers = |b: &Building| {
                    b.kind == BuildingKind::Storage
                        && mother.is_some()
                        && b.city_id.as_ref() == mother.as_ref()
                };
                let mut found: Vec<(usize, &Building)> = buildings_of_kinds(world, kinds)
                    .filter(|(_, b)| {
                        b.site.is_none() && (self.own_building(b) || mothers(b)) && holds(b)
                    })
                    .collect();
                // In the world's order, whatever their kinds.
                found.sort_unstable_by_key(|(i, _)| *i);
                let mut storages: Vec<&Building> = found.into_iter().map(|(_, b)| b).collect();
                if arg(0).is_some_and(|v| !v.is_null()) {
                    let at = spot(arg(0), "storages")?;
                    let by: Vec<f64> =
                        storages.iter().map(|b| time(at, (b.x as i32, b.y as i32))).collect();
                    let mut order: Vec<usize> = (0..storages.len()).collect();
                    order.sort_by(|&a, &b| by[a].total_cmp(&by[b]));
                    storages = order.into_iter().map(|i| storages[i]).collect();
                }
                Json::Array(
                    storages
                        .into_iter()
                        .map(|b| Json::Object(merge(to_json(b), self.offers_of(b))))
                        .collect(),
                )
            }
            _ => return Err(host_error(format!("the script binding {name} is not implemented"))),
        })
    }
}
