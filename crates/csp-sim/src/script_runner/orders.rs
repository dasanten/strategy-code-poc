//! The orders that start a script, set a defence or alarm script, or run an army's script
//! (`CONTEXT.md`: Running a script).

use std::sync::Arc;

use csp_shared::terrain::TerrainMap;
use csp_shared::world::{AlarmScriptId, OrderRequest, Task, WorldState};
use serde_json::{json, Map, Value as Json};

use crate::order_meta::{OrderMeta, StepGroup};
use crate::order_sender::{commands, realm_of, OrderSender};
use crate::orders::{OrderKind, OrderKinds};
use crate::queue::field_str;
use crate::script_params::{set_start_params, with_once_param, with_target_param};

use super::{bad_script, params_problem, resident_index, running, script_id_of, ScriptHost};

/// The run-script order (`runScriptOrder`): one of the Player's residents runs one of the
/// Player's scripts, from a fresh memory, with the param values it gives set first; a default
/// script's target param is cleared unless it gives one.
pub struct RunScriptOrder {
    pub host: Arc<dyn ScriptHost + Send + Sync>,
}

impl OrderKind for RunScriptOrder {
    fn validate(
        &self,
        world: &WorldState,
        sender: &OrderSender,
        order: &OrderRequest,
        _: Option<&TerrainMap>,
    ) -> Option<String> {
        let realm = realm_of(world, sender.user_id);
        let r = resident_index(world, order).map(|i| &world.residents[i]);
        let Some(realm) = realm.filter(|realm| commands(world, &realm.id, r)) else {
            return Some("not one of your residents".into());
        };
        let f = &order.fields;
        bad_script(self.host.as_ref(), sender, f.get("scriptId")).or_else(|| {
            params_problem(self.host.as_ref(), world, &realm.id, f.get("scriptId"), f.get("params"))
        })
    }

    fn apply(
        &self,
        world: &mut WorldState,
        _: &OrderSender,
        order: &OrderRequest,
        _: Option<&TerrainMap>,
    ) {
        let Some(i) = resident_index(world, order) else { return };
        let script_id = script_id_of(order.fields.get("scriptId")).unwrap_or(0);
        let script = self.host.script(script_id);
        let params = order.fields.get("params").and_then(Json::as_object).cloned();
        let params =
            with_target_param(script.as_ref().map(|s| (s.source.as_str(), s.task)), params, None);
        let params = with_once_param(script.as_ref().map(|s| (s.source.as_str(), s.task)), params);
        let r = &mut world.residents[i];
        r.order = None;
        r.script = Some(running(script_id, Map::new()));
        set_start_params(r, script_id, params.as_ref());
    }
}

pub static RUN_SCRIPT_META: OrderMeta =
    OrderMeta::by_host("runScript").queue_step(StepGroup::Scripts).keeps_script();

/// The set-defence-script order (`setDefenceScriptOrder`, `CONTEXT.md`: Defence script).
pub struct SetDefenceScriptOrder {
    pub host: Arc<dyn ScriptHost + Send + Sync>,
}

impl OrderKind for SetDefenceScriptOrder {
    fn validate(
        &self,
        world: &WorldState,
        sender: &OrderSender,
        order: &OrderRequest,
        _: Option<&TerrainMap>,
    ) -> Option<String> {
        let realm = realm_of(world, sender.user_id);
        let r = resident_index(world, order).map(|i| &world.residents[i]);
        let Some(realm) =
            realm.filter(|realm| r.is_some_and(|r| r.owner.as_ref() == Some(&realm.id)))
        else {
            return Some("not one of your residents".into());
        };
        let f = &order.fields;
        if f.get("scriptId").is_some_and(Json::is_null) {
            return f.get("params").is_some().then(|| "Defend takes no params".into());
        }
        bad_script(self.host.as_ref(), sender, f.get("scriptId")).or_else(|| {
            params_problem(self.host.as_ref(), world, &realm.id, f.get("scriptId"), f.get("params"))
        })
    }

    fn apply(
        &self,
        world: &mut WorldState,
        _: &OrderSender,
        order: &OrderRequest,
        _: Option<&TerrainMap>,
    ) {
        let Some(i) = resident_index(world, order) else { return };
        let script_id = script_id_of(order.fields.get("scriptId"));
        let defend = script_id
            .and_then(|id| self.host.script(id))
            .is_some_and(|s| s.task == Some(Task::Defend));
        let r = &mut world.residents[i];
        match script_id {
            Some(id) if !defend => {
                r.defence_script_id = Some(id);
                set_start_params(r, id, order.fields.get("params").and_then(Json::as_object));
            }
            _ => r.defence_script_id = None,
        }
    }
}

pub static SET_DEFENCE_SCRIPT_META: OrderMeta =
    OrderMeta::by_host("setDefenceScript").keeps_script();

/// The set-alarm-script order (`setAlarmScriptOrder`, `CONTEXT.md`: Alarm script).
pub struct SetAlarmScriptOrder {
    pub host: Arc<dyn ScriptHost + Send + Sync>,
}

impl OrderKind for SetAlarmScriptOrder {
    fn validate(
        &self,
        world: &WorldState,
        sender: &OrderSender,
        order: &OrderRequest,
        _: Option<&TerrainMap>,
    ) -> Option<String> {
        let realm = realm_of(world, sender.user_id);
        let r = resident_index(world, order).map(|i| &world.residents[i]);
        let Some(realm) =
            realm.filter(|realm| r.is_some_and(|r| r.owner.as_ref() == Some(&realm.id)))
        else {
            return Some("not one of your residents".into());
        };
        let f = &order.fields;
        let id = f.get("scriptId");
        if id.is_some_and(Json::is_null) || id.and_then(Json::as_str) == Some("none") {
            return f.get("params").is_some().then(|| "that takes no params".into());
        }
        bad_script(self.host.as_ref(), sender, id)
            .or_else(|| params_problem(self.host.as_ref(), world, &realm.id, id, f.get("params")))
    }

    fn apply(
        &self,
        world: &mut WorldState,
        _: &OrderSender,
        order: &OrderRequest,
        _: Option<&TerrainMap>,
    ) {
        let Some(i) = resident_index(world, order) else { return };
        let raw = order.fields.get("scriptId");
        let none = raw.and_then(Json::as_str) == Some("none");
        let script_id = script_id_of(raw);
        let alarm = script_id
            .and_then(|id| self.host.script(id))
            .is_some_and(|s| s.task == Some(Task::Alarm));
        let r = &mut world.residents[i];
        if none {
            r.alarm_script_id = Some(serde_json::from_value(json!("none")).expect("none"));
        } else if let Some(id) = script_id.filter(|_| !alarm) {
            r.alarm_script_id = Some(AlarmScriptId::Script(id));
            set_start_params(r, id, order.fields.get("params").and_then(Json::as_object));
        } else {
            r.alarm_script_id = None;
        }
    }
}

pub static SET_ALARM_SCRIPT_META: OrderMeta = OrderMeta::by_host("setAlarmScript").keeps_script();

/// The run-script order for an army (`armyRunScriptOrder`): one of the Player's armies runs one of
/// the Player's scripts, from a fresh memory. It ends the army's order, as any army order does.
pub struct ArmyRunScriptOrder {
    pub host: Arc<dyn ScriptHost + Send + Sync>,
    /// Where `armyStop` is found (`orderKinds.armyStop`).
    pub builtins: OrderKinds,
}

impl OrderKind for ArmyRunScriptOrder {
    fn validate(
        &self,
        world: &WorldState,
        sender: &OrderSender,
        order: &OrderRequest,
        _: Option<&TerrainMap>,
    ) -> Option<String> {
        let realm = realm_of(world, sender.user_id);
        let army =
            field_str(order, "armyId").and_then(|id| world.armies.iter().find(|a| a.id == id));
        match (army, realm) {
            (Some(a), Some(realm)) if a.realm_id == realm.id => {
                bad_script(self.host.as_ref(), sender, order.fields.get("scriptId"))
            }
            _ => Some("not one of your armies".into()),
        }
    }

    fn apply(
        &self,
        world: &mut WorldState,
        sender: &OrderSender,
        order: &OrderRequest,
        terrain: Option<&TerrainMap>,
    ) {
        let Some(army_id) = field_str(order, "armyId").map(str::to_string) else { return };
        if !world.armies.iter().any(|a| a.id == army_id) {
            return;
        }
        if let Some(stop) = self.builtins.get("armyStop") {
            let mut fields = Map::new();
            fields.insert("armyId".into(), json!(army_id));
            stop.apply(world, sender, &OrderRequest { kind: "armyStop".into(), fields }, terrain);
        }
        let script_id = script_id_of(order.fields.get("scriptId")).unwrap_or(0);
        if let Some(a) = world.armies.iter_mut().find(|a| a.id == army_id) {
            a.script = Some(running(script_id, Map::new()));
        }
    }
}

pub static ARMY_RUN_SCRIPT_META: OrderMeta = OrderMeta::by_host("armyRunScript").to_army();
