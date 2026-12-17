//! The task order: a resident works a task by running its default script (`CONTEXT.md`: Default
//! script).

use crate::world_index::building_by_id;
use std::sync::Arc;

use csp_lang::script_params;
use csp_lang::ParamType;
use csp_shared::balance::{MAP_SIZE, WORKPLACE_MAX_WORKERS};
use csp_shared::terrain::TerrainMap;
use csp_shared::world::{BuildingKind, OrderRequest, Resident, ScriptMemory, Task, WorldState};
use serde_json::{json, Map, Value as Json};

use crate::default_scripts::task_of;
use crate::order_meta::{OrderMeta, StepGroup};
use crate::order_sender::{commands, realm_of, OrderSender};
use crate::orders::{order_kinds, OrderKind, OrderKinds};
use crate::queries::building::{
    build_at_problem, building_at, construction_at, line_to_build, road_line,
};
use crate::queries::horses::HorseOwner;
use crate::queries::names::kind_name;
use crate::queries::residents::can_work;
use crate::queue::field_str;
use crate::script_deps::kept_pair;
use crate::script_params::{
    param_target, set_start_params, start_params_problem, with_once_param, with_target_param,
};
use crate::scripts::RunnableScript;
use crate::workplace_settings::{
    start_work_by_settings, work_script_id, work_settings_of, WorkMemory, WorkSettingsHost,
};

use super::{num, ordered_index, running};

/// Where a task order finds the Player's version of a task's default script (`DefaultScriptHost`).
pub trait DefaultScriptHost {
    /// The id of the Player's version of the task's default script, made if they have none.
    fn default_script(&self, user_id: u64, task: Task) -> u64;
    /// The script's Player and active version, to check the param values a task gives against.
    fn script(&self, _script_id: u64) -> Option<RunnableScript> {
        None
    }
    /// Whether it can tell scripts at all (`host.script` in the TypeScript).
    fn has_scripts(&self) -> bool {
        false
    }
}

pub(super) struct AsWork<'h>(&'h dyn DefaultScriptHost);

impl WorkSettingsHost for AsWork<'_> {
    fn script(&self, id: u64) -> Option<RunnableScript> {
        self.0.script(id)
    }
    fn default_script(&self, user_id: u64, task: Task) -> u64 {
        self.0.default_script(user_id, task)
    }
}

/// The script a task runs for the Player (`taskScriptId`): Work at a workplace their realm keeps
/// settings for runs its work script, any other task the Player's version of its default script.
pub(super) fn task_script_id(
    host: &dyn DefaultScriptHost,
    world: &WorldState,
    sender: &OrderSender,
    task: Task,
    workplace: Option<&str>,
) -> u64 {
    let realm = if sender.npc_city_id.is_none() { realm_of(world, sender.user_id) } else { None };
    match (task, realm, workplace) {
        (Task::Work, Some(realm), Some(w)) if host.has_scripts() => {
            work_script_id(&AsWork(host), sender.user_id, work_settings_of(world, &realm.id, w))
        }
        _ => host.default_script(sender.user_id, task),
    }
}

pub(super) fn fields_of(order: &OrderRequest) -> &Map<String, Json> {
    &order.fields
}

/// The built-in order a task's request is checked as, for the resident (`asOrder`).
pub(super) fn as_order(o: &OrderRequest, task: Task) -> OrderRequest {
    let f = fields_of(o);
    let pick = |keys: &[(&str, &str)]| {
        let mut m = Map::new();
        if let Some(id) = f.get("residentId") {
            m.insert("residentId".into(), id.clone());
        }
        for (to, from) in keys {
            if let Some(v) = f.get(*from) {
                m.insert(to.to_string(), v.clone());
            }
        }
        m
    };
    let (kind, fields) = match task {
        // To a tile only; a supply line to an army stays the bare haul order's.
        Task::Haul => (
            "haul",
            pick(&[
                ("carriageId", "carriageId"),
                ("x", "x"),
                ("y", "y"),
                ("goods", "goods"),
                ("returnGoods", "returnGoods"),
                ("keepFood", "keepFood"),
            ]),
        ),
        Task::TearDown => ("tearDown", pick(&[("buildingId", "buildingId")])),
        Task::Repair => ("repair", pick(&[("buildingId", "buildingId")])),
        Task::Breed => ("breed", pick(&[("stableId", "stableId"), ("horseIds", "horseIds")])),
        Task::Build => ("build", pick(&[("building", "building"), ("material", "material")])),
        Task::Train => ("train", pick(&[("buildingId", "groundId")])),
        Task::Research => ("research", pick(&[("topic", "topic")])),
        // Work; `task_problem` answers the others before it asks for this order.
        Task::Work
        | Task::FeedStable
        | Task::Defend
        | Task::BuildLine
        | Task::Explore
        | Task::Alarm
        | Task::Gather => ("workAt", pick(&[("makes", "makes")])),
    };
    OrderRequest { kind: kind.into(), fields }
}

/// The task as the resident takes it up (`withKeptPair`): for Breed horses, a pair whose breeding
/// the stable keeps comes first, when the resident can breed it.
pub(super) fn with_kept_pair(
    world: &WorldState,
    o: &OrderRequest,
    task: Task,
    realm_id: Option<&str>,
) -> OrderRequest {
    let (Task::Breed, Some(realm_id)) = (task, realm_id) else { return o.clone() };
    let stable = field_str(o, "stableId").and_then(|id| building_by_id(world, id));
    let r = field_str(o, "residentId");
    let kept = stable.and_then(|s| kept_pair(world, s, HorseOwner::Realm(realm_id), r));
    match kept {
        Some([a, b]) => {
            let mut o = o.clone();
            o.fields.insert("horseIds".into(), json!([a, b]));
            o
        }
        None => o.clone(),
    }
}

/// The memory a task's default script starts from (`taskMemory`), for the resident at (x, y).
pub(super) fn task_memory(
    world: &WorldState,
    o: &OrderRequest,
    task: Task,
    (x, y): (f64, f64),
) -> ScriptMemory {
    let f = fields_of(o);
    let tile = |v: Option<&Json>| v.map(|t| json!({ "x": t.get("x"), "y": t.get("y") }));
    let mut m = Map::new();
    match task {
        Task::Work => {
            let id = field_str(o, "workplaceId").unwrap_or_default();
            m.insert("workplaceId".into(), json!(id));
            if let Some(makes) = f.get("makes") {
                m.insert("makes".into(), makes.clone());
            }
            if building_by_id(world, id).is_some_and(|b| b.site.is_some()) {
                m.insert("siteId".into(), json!(id));
            }
        }
        Task::Build => {
            m.insert("building".into(), f.get("building").cloned().unwrap_or(Json::Null));
            if let Some(material) = f.get("material").filter(|v| !v.is_null()) {
                m.insert("material".into(), material.clone());
            }
            m.insert("at".into(), tile(f.get("at")).unwrap_or_else(|| json!({ "x": x, "y": y })));
        }
        Task::BuildLine => {
            let mut line = json!({ "building": f.get("building"), "from": tile(f.get("from")), "to": tile(f.get("to")) });
            if let Some(material) = f.get("material").filter(|v| !v.is_null()) {
                line["material"] = material.clone();
            }
            m.insert("line".into(), line);
        }
        Task::Haul => {
            m.insert("carriageId".into(), f.get("carriageId").cloned().unwrap_or(Json::Null));
            m.insert("from".into(), json!({ "x": x, "y": y }));
            m.insert("to".into(), json!({ "x": f.get("x"), "y": f.get("y") }));
            m.insert("goods".into(), f.get("goods").cloned().unwrap_or(json!([])));
            m.insert(
                "returnGoods".into(),
                f.get("returnGoods").filter(|v| !v.is_null()).cloned().unwrap_or(json!([])),
            );
            m.insert("keepFood".into(), f.get("keepFood").cloned().unwrap_or(Json::Null));
        }
        Task::TearDown | Task::Repair => {
            m.insert("buildingId".into(), f.get("buildingId").cloned().unwrap_or(Json::Null));
        }
        Task::Breed => {
            m.insert("stableId".into(), f.get("stableId").cloned().unwrap_or(Json::Null));
            m.insert("horseIds".into(), f.get("horseIds").cloned().unwrap_or(json!([])));
        }
        Task::Train => {
            m.insert("groundId".into(), f.get("groundId").cloned().unwrap_or(Json::Null));
            if let Some(subject) = f.get("subject") {
                m.insert("subject".into(), subject.clone());
            }
        }
        Task::FeedStable => {
            m.insert("stableId".into(), f.get("stableId").cloned().unwrap_or(Json::Null));
        }
        Task::Research => {
            m.insert("academyId".into(), f.get("academyId").cloned().unwrap_or(Json::Null));
            if let Some(topic) = f.get("topic").filter(|v| !v.is_null()) {
                m.insert("topic".into(), topic.clone());
            }
        }
        Task::Explore | Task::Defend | Task::Alarm | Task::Gather => {}
    }
    m
}

/// The task's target as its default's target param holds it (`taskTarget`), while the realm may
/// name it.
pub(super) fn task_target(
    world: &WorldState,
    realm_id: Option<&str>,
    o: &OrderRequest,
    task: Task,
    at: (f64, f64),
) -> Option<String> {
    let (id, ty) = match task {
        Task::BuildLine | Task::Explore | Task::Defend | Task::Alarm | Task::Gather => return None,
        Task::Work => (field_str(o, "workplaceId").map(str::to_string), ParamType::Building),
        Task::TearDown | Task::Repair => {
            (field_str(o, "buildingId").map(str::to_string), ParamType::Building)
        }
        Task::Train => (field_str(o, "groundId").map(str::to_string), ParamType::Building),
        Task::Research => (field_str(o, "academyId").map(str::to_string), ParamType::Building),
        Task::Breed | Task::FeedStable => {
            (field_str(o, "stableId").map(str::to_string), ParamType::Storage)
        }
        Task::Haul => (field_str(o, "carriageId").map(str::to_string), ParamType::Storage),
        Task::Build => (build_site(world, o, at), ParamType::Building),
    };
    let id = id?;
    param_target(world, realm_id, ty, &id).map(|_| id)
}

pub(super) fn kind_of_name(name: &str) -> Option<BuildingKind> {
    serde_json::from_value(json!(name)).ok()
}

/// The unfinished site a Build task joins at `at` (or the resident's tile) (`buildSite`).
pub(super) fn build_site(
    world: &WorldState,
    o: &OrderRequest,
    (x, y): (f64, f64),
) -> Option<String> {
    let kind = field_str(o, "building").and_then(kind_of_name)?;
    let at = o.fields.get("at");
    let (ax, ay) = match at {
        Some(t) => (num(t.get("x")).unwrap_or(x), num(t.get("y")).unwrap_or(y)),
        None => (x, y),
    };
    let site = construction_at(world, ax as i32, ay as i32, kind)?;
    (site.site.is_some() && site.kind == kind).then(|| site.id.clone())
}

pub(super) fn is_tile(t: Option<&Json>) -> Option<(i32, i32)> {
    let t = t?.as_object()?;
    let whole = |v: Option<&Json>| num(v).filter(|n| n.fract() == 0.0).map(|n| n as i32);
    Some((whole(t.get("x"))?, whole(t.get("y"))?))
}

/// Whether a value names a stat or skill to train (`isTrainingSubject`).
pub(super) fn is_training_subject(v: &Json) -> bool {
    serde_json::from_value::<csp_shared::world::TrainingSubject>(v.clone()).is_ok()
}

/// The task order (`taskOrder`, `CONTEXT.md`: Order, Default script; ADR 0046): one of the
/// Player's residents runs the Player's version of the task's default script, from a memory
/// holding the task's target. It ends whatever the resident was doing.
pub struct TaskOrder {
    pub host: Arc<dyn DefaultScriptHost + Send + Sync>,
    /// The built-in order kinds a task is checked as (`orderKinds`).
    pub builtins: OrderKinds,
}

impl TaskOrder {
    pub fn new(host: Arc<dyn DefaultScriptHost + Send + Sync>) -> Self {
        TaskOrder { host, builtins: order_kinds() }
    }

    /// Why the resident can't be given the task on its target (`taskProblem`).
    pub(super) fn task_problem(
        &self,
        world: &WorldState,
        sender: &OrderSender,
        o: &OrderRequest,
        terrain: Option<&TerrainMap>,
    ) -> Option<String> {
        let raw = o.fields.get("task");
        match raw.and_then(Json::as_str) {
            Some("defend") => return Some("Defend runs when they are struck".into()),
            Some("alarm") => return Some("Alarm runs when an alarm reaches them".into()),
            _ => {}
        }
        let Some(task) = raw.and_then(task_of) else { return Some("no such task".into()) };
        let realm = realm_of(world, sender.user_id);
        let r = ordered_index(world, o).map(|i| &world.residents[i]);
        let Some(realm) = realm.filter(|realm| commands(world, &realm.id, r)) else {
            return Some("not one of your residents".into());
        };
        let r = r.expect("commanded");
        let size = terrain.map_or(MAP_SIZE, |t| t.size);
        let tick = world.tick as f64;
        if task == Task::Work {
            let here = building_at(world, r.x as i32, r.y as i32, size).map(|b| b.id.as_str());
            if field_str(o, "workplaceId").is_none() || here != field_str(o, "workplaceId") {
                return Some("not standing on that workplace".into());
            }
        }
        if task == Task::FeedStable {
            // No order of its own: they store and fetch, which children can't.
            let stable = building_at(world, r.x as i32, r.y as i32, size)
                .filter(|b| b.kind == BuildingKind::Stable && b.site.is_none());
            if stable.map(|b| b.id.as_str()) != field_str(o, "stableId") {
                return Some("not standing in that stable".into());
            }
            return (!can_work(r.born_at, tick))
                .then(|| "children can’t store or fetch goods".into());
        }
        if task == Task::BuildLine {
            return build_line_problem(world, r, o, terrain);
        }
        if task == Task::Explore {
            return (!can_work(r.born_at, tick)).then(|| "children can’t explore".into());
        }
        if task == Task::Gather {
            return (!can_work(r.born_at, tick)).then(|| "children can’t gather".into());
        }
        if task == Task::Build {
            if let Some(at) = o.fields.get("at") {
                let Some(at) = is_tile(Some(at)) else {
                    return Some("the target must be a tile".into());
                };
                let kind = field_str(o, "building").and_then(kind_of_name);
                return build_at_problem(world, r, kind, at, terrain);
            }
        }
        if task == Task::Train {
            if let Some(subject) = o.fields.get("subject") {
                if !is_training_subject(subject) {
                    return Some("train a stat or a skill".into());
                }
            }
        }
        if task == Task::Repair {
            // Given from the building's card, so maybe from afar: its default walks there first.
            if !can_work(r.born_at, tick) {
                return Some("children can’t repair buildings".into());
            }
            let id = field_str(o, "buildingId");
            let Some(b) = id.and_then(|id| building_by_id(world, id)) else {
                return Some("which building?".into());
            };
            return crate::repair::repair_problem(world, b.x as i32, b.y as i32, &b.id);
        }
        let built = work_site_order(world, o, task, r, size)
            .unwrap_or_else(|| as_order(&with_kept_pair(world, o, task, Some(&realm.id)), task));
        let kind = self.builtins.get(&built.kind)?;
        let problem = kind.validate(world, sender, &built, terrain);
        // Working there by a bare work-at order, as the starting residents do, they can still be
        // given the task; already running it there, they can't.
        match problem.as_deref() {
            Some("already working here") | Some("already training here") if r.script.is_none() => {
                None
            }
            _ => problem,
        }
    }
}

/// Work on a workplace still being built, checked as joining its site (`workSiteOrder`).
pub(super) fn work_site_order(
    world: &WorldState,
    o: &OrderRequest,
    task: Task,
    r: &Resident,
    size: i32,
) -> Option<OrderRequest> {
    if task != Task::Work {
        return None;
    }
    let here = building_at(world, r.x as i32, r.y as i32, size)?;
    if here.site.is_none() || WORKPLACE_MAX_WORKERS.get(kind_name(here.kind)).is_none() {
        return None;
    }
    let _ = o;
    let mut fields = Map::new();
    fields.insert("residentId".into(), json!(r.id));
    fields.insert("building".into(), json!(kind_name(here.kind)));
    Some(OrderRequest { kind: "build".into(), fields })
}

/// Why resident `r` can't be given Build line on its line (`buildLineProblem`).
pub(super) fn build_line_problem(
    world: &WorldState,
    r: &Resident,
    o: &OrderRequest,
    terrain: Option<&TerrainMap>,
) -> Option<String> {
    if !can_work(r.born_at, world.tick as f64) {
        return Some("children can’t build".into());
    }
    if r.carrying.is_some() {
        return Some(crate::queries::building::CARRYING_A_CHILD.into());
    }
    let building = match field_str(o, "building") {
        Some("road") => BuildingKind::Road,
        Some("wall") => BuildingKind::Wall,
        _ => return Some("a line is of road or wall".into()),
    };
    let (Some(from), Some(to)) = (is_tile(o.fields.get("from")), is_tile(o.fields.get("to")))
    else {
        return Some("the line must run between two tiles".into());
    };
    let size = terrain.map_or(MAP_SIZE, |t| t.size);
    if road_line(from, to, size).len() as f64 > csp_shared::balance::ROAD_LINE_MAX_TILES {
        return Some(format!(
            "a line covers at most {} tiles",
            csp_shared::balance::ROAD_LINE_MAX_TILES
        ));
    }
    let material = crate::building::material_field(o)
        .filter(|m| building == BuildingKind::Wall && *m == csp_shared::world::WallMaterial::Stone);
    let line = crate::queries::building::BuildLine { building, from, to, material };
    if line_to_build(world, &line, terrain).is_empty() {
        return Some(format!("no {} to build on that line", kind_name(building)));
    }
    None
}

impl OrderKind for TaskOrder {
    fn validate(
        &self,
        world: &WorldState,
        sender: &OrderSender,
        order: &OrderRequest,
        terrain: Option<&TerrainMap>,
    ) -> Option<String> {
        let problem = self.task_problem(world, sender, order, terrain);
        let params = order.fields.get("params");
        if problem.is_some() || params.is_none() {
            return problem;
        }
        if !self.host.has_scripts() {
            return Some("the task takes no params".into());
        }
        let realm = realm_of(world, sender.user_id).expect("checked in task_problem");
        let task = order.fields.get("task").and_then(task_of).expect("checked");
        let script_id = task_script_id(
            self.host.as_ref(),
            world,
            sender,
            task,
            field_str(order, "workplaceId"),
        );
        let source = self.host.script(script_id).map(|s| s.source);
        let Some(source) = source else {
            return Some("not one of your scripts with a version that can run".into());
        };
        start_params_problem(world, &realm.id, &script_params(&source), params)
    }

    fn apply(
        &self,
        world: &mut WorldState,
        sender: &OrderSender,
        order: &OrderRequest,
        _: Option<&TerrainMap>,
    ) {
        let Some(task) = order.fields.get("task").and_then(task_of) else { return };
        let realm_id = realm_of(world, sender.user_id).map(|r| r.id.clone());
        let o = with_kept_pair(world, order, task, realm_id.as_deref());
        let Some(i) = ordered_index(world, &o) else { return };
        let at = (world.residents[i].x, world.residents[i].y);
        let script_id =
            task_script_id(self.host.as_ref(), world, sender, task, field_str(&o, "workplaceId"));
        let memory = task_memory(world, &o, task, at);
        let target = task_target(world, realm_id.as_deref(), &o, task, at);
        let params = o.fields.get("params").and_then(Json::as_object).cloned();
        if task == Task::Work && realm_id.is_some() && sender.npc_city_id.is_none() {
            // Work at a workplace runs by its settings (`CONTEXT.md`: Workplace settings).
            let work = WorkMemory {
                workplace_id: memory
                    .get("workplaceId")
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string(),
                makes: memory.get("makes").and_then(Json::as_str).map(str::to_string),
                site_id: memory.get("siteId").and_then(Json::as_str).map(str::to_string),
            };
            start_work_by_settings(
                &mut world.residents[i],
                script_id,
                &work,
                params.as_ref(),
                target.as_deref(),
            );
            return;
        }
        let source = self.host.script(script_id).map(|s| s.source);
        let params = with_target_param(
            source.as_deref().map(|s| (s, Some(task))),
            params,
            target.as_deref(),
        );
        let params = with_once_param(source.as_deref().map(|s| (s, Some(task))), params);
        let r = &mut world.residents[i];
        r.order = None;
        r.script = Some(running(script_id, memory));
        set_start_params(r, script_id, params.as_ref());
        if task == Task::Explore {
            // Exploring by this script (`CONTEXT.md`: Explore): Food they bring back goes back.
            r.explore_food = Some(script_id);
        }
    }
}

pub static TASK_META: OrderMeta = OrderMeta::by_host("task").queue_step(StepGroup::Work);
