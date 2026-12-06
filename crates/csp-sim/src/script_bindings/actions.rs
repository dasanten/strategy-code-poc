//! The actions of the game API: each requests the order the UI would send.

use std::collections::HashSet;

use csp_lang::interpreter::CallError;
use csp_lang::Value;
use csp_shared::world::{OrderRequest, Waypoint};
use serde_json::{Map, Value as Json};

use crate::script_actions::{script_action, Given, Request};
use crate::waypoints::{add_waypoint_problem, remove_waypoint_problem, waypoints_of};

use super::args::{place_id, place_or_null, plain};
use super::values::host_error;
use super::{army_script_order, ScriptBindings};

impl<'a> ScriptBindings<'a> {
    /// Asks for an order for `me`, checked exactly as one from the UI (`request`).
    pub(super) fn request(
        &mut self,
        kind: &str,
        input: Vec<(&str, Option<Json>)>,
    ) -> Result<Value, CallError> {
        let mut fields = Map::new();
        fields.insert(self.for_me.0.to_string(), Json::String(self.for_me.1.clone()));
        for (k, v) in input {
            if let Some(v) = v {
                fields.insert(k.to_string(), v);
            }
        }
        let order = OrderRequest { kind: kind.to_string(), fields };
        let Some(order_kind) = self.ctx.kinds.get(kind) else {
            return Err(host_error(format!("no order kind {kind} for the script action")));
        };
        if let Some(reason) =
            order_kind.validate(self.world(), self.ctx.sender, &order, Some(self.ctx.terrain))
        {
            return Ok(Value::string(&reason));
        }
        self.requests.push(order);
        Ok(Value::Null)
    }

    /// The actions (`actions[name]`).
    pub(super) fn action(&mut self, name: &str, args: &[Value]) -> Result<Value, CallError> {
        let p = |i: usize| plain(args.get(i));
        if self.ctx.army_id.is_some() {
            return match name {
                "walkTo" | "guard" => {
                    let kind = army_script_order(name).expect("an army action");
                    self.request(kind, vec![("x", p(0)?), ("y", p(1)?)])
                }
                "attack" | "follow" => {
                    let kind = army_script_order(name).expect("an army action");
                    self.request(kind, vec![("targetId", p(0)?)])
                }
                "stop" => self.request("armyStop", vec![]),
                "addWaypoint" | "removeWaypoint" => self.waypoint_action(name, args),
                _ => Err(host_error(format!("the script binding {name} is not implemented"))),
            };
        }
        let Some((kind, action)) = script_action(name) else {
            return self.own_action(name, args);
        };
        match action.request {
            Request::Fields(params) => {
                let mut fields = Vec::with_capacity(params.len());
                for (i, param) in params.iter().enumerate() {
                    let value = match param.given {
                        Given::Plain => p(i)?,
                        Given::Place => place_or_null(args.get(i))?,
                        Given::PlaceIfAny => match args.get(i).filter(|v| !v.is_null()) {
                            None => None,
                            Some(v) => place_id(v)?,
                        },
                    };
                    fields.push((param.field, value));
                }
                self.request(kind, fields)
            }
            Request::ByHand(_) => self.irregular_action(name, kind, args),
        }
    }

    /// The Player's waypoints' actions, for residents' and armies' scripts alike. Requests are
    /// applied only after the run, so the cap counts the waypoints the run added, and one it
    /// removed can't be removed again.
    pub(super) fn waypoint_action(
        &mut self,
        name: &str,
        args: &[Value],
    ) -> Result<Value, CallError> {
        let world = self.world();
        let user = self.ctx.sender.user_id;
        if name == "addWaypoint" {
            let (x, y, n) = (plain(args.first())?, plain(args.get(1))?, plain(args.get(2))?);
            let added = self.requests.iter().filter(|r| r.kind == "addWaypoint").count();
            let mut held: Vec<Waypoint> = waypoints_of(world, user).to_vec();
            held.extend((0..added).map(|_| Waypoint {
                id: String::new(),
                name: String::new(),
                x: 0.0,
                y: 0.0,
            }));
            if let Some(problem) =
                add_waypoint_problem(&held, x.as_ref(), y.as_ref(), n.as_ref(), self.size())
            {
                return Ok(Value::string(&problem));
            }
            return self.request("addWaypoint", vec![("x", x), ("y", y), ("name", n)]);
        }
        let id = match args.first().filter(|v| !v.is_null()) {
            None => Some(Json::Null),
            Some(v) => place_id(v)?,
        };
        let removed: HashSet<String> = self
            .requests
            .iter()
            .filter(|r| r.kind == "removeWaypoint")
            .filter_map(|r| r.fields.get("waypointId").and_then(Json::as_str).map(str::to_string))
            .collect();
        let held: Vec<Waypoint> = waypoints_of(world, user)
            .iter()
            .filter(|w| !removed.contains(&w.id))
            .cloned()
            .collect();
        if let Some(problem) = remove_waypoint_problem(&held, id.as_ref()) {
            return Ok(Value::string(&problem));
        }
        self.request("removeWaypoint", vec![("waypointId", id)])
    }
}
