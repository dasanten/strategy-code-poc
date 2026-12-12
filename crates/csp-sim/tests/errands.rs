//! Errands (`CONTEXT.md`: Errand; Daniel, 2026-12-12): a Fetch given from a single resident's card
//! returns the resident to what they were doing once it is done; a plain Fetch, a script's and a
//! queue's leave them as before.

mod build_common;
mod scripts_common;

use std::sync::Arc;

use build_common::*;
use csp_shared::balance::OWN_FOOD;
use csp_shared::terrain::TerrainMap;
use csp_shared::world::{BuildingKind, Good, ResidentOrder, Stock, Task, WorldState};
use csp_sim::order_sender::OrderSender;
use csp_sim::orders::{OrderQueue, OrderReply};
use csp_sim::queues::QueueRunner;
use csp_sim::tick::Scratch;
use csp_sim::walking::Walking;
use csp_sim::world::{create_world, step_world};
use scripts_common::{default_script_id, default_scripts, DefaultScripts};
use serde_json::{json, Value};

const SIZE: i32 = 32;

fn me() -> OrderSender {
    player(7)
}

/// Player 7's version of the Work default.
fn work() -> u64 {
    default_script_id(7, Task::Work)
}

struct Setup {
    world: WorldState,
    terrain: TerrainMap,
    scripts: DefaultScripts,
    orders: OrderQueue,
    queues: QueueRunner,
    walking: Walking,
    scratch: Scratch,
}

/// Realm r1 (Player 7) with city c1: resident w1 standing on farm f1 at (6, 6), a second farm f2
/// at (6, 14), a storage s1 at (12, 6) with Food, and resident w2 on an empty tile (20, 20).
fn setup() -> Setup {
    let terrain = plains(SIZE);
    let mut world = create_world(&terrain, 1);
    world.realms.push(realm("r1", 7, "w1"));
    add_city(&mut world, "c1", Some("r1"), 9.0, 3.0);
    for (id, kind, x, y) in
        [("f1", BuildingKind::Farm, 6.0, 6.0), ("f2", BuildingKind::Farm, 6.0, 14.0)]
    {
        let mut b = building(id, kind, x, y);
        b.city_id = Some("c1".into());
        world.buildings.push(b);
    }
    let mut s1 = building("s1", BuildingKind::Storage, 12.0, 6.0);
    s1.city_id = Some("c1".into());
    s1.stock = Some(Stock::from([(Good::Food, 50.0), (Good::Tools, 2.0)]));
    world.buildings.push(s1);
    for (id, x, y) in [("w1", 6.0, 6.0), ("w2", 20.0, 20.0)] {
        let mut r = new_resident(id, Some("r1"), x, y);
        r.city_id = Some("c1".into());
        r.carried = Stock::from([(Good::Food, OWN_FOOD)]);
        world.residents.push(r);
    }
    let scripts = default_scripts(&terrain, vec![me()]);
    let t = Arc::new(terrain.clone());
    let orders = OrderQueue::new(scripts.kinds.clone(), Some(t.clone()));
    let queues = scripts.queue_runner();
    let walking = Walking::without_budget(t);
    Setup { world, terrain, scripts, orders, queues, walking, scratch: Scratch::default() }
}

impl Setup {
    /// One tick as the game runs it: orders, queues, scripts (with invariants), the world steps.
    fn tick(&mut self) {
        for r in &mut self.world.residents {
            r.hunger = 100.0;
        }
        self.orders.apply_all(&mut self.world);
        self.queues.run_all(&mut self.world, &mut self.scratch);
        let broken = self.scripts.run_all(&mut self.world, &mut self.scratch);
        assert!(broken.is_empty(), "{broken:?}");
        step_world(
            &mut self.world,
            &self.terrain,
            &mut self.scratch,
            Some(&mut self.walking),
            None,
        );
    }

    fn give(&mut self, order: Value) {
        self.give_to("w1", order);
    }

    fn give_to(&mut self, resident_id: &str, mut order: Value) {
        order["residentId"] = json!(resident_id);
        let answer = self.orders.receive(&self.world, &me(), &json!("q"), &order);
        assert!(matches!(answer, OrderReply::Ack { .. }), "{answer:?}");
    }

    fn r(&self, id: &str) -> &csp_shared::world::Resident {
        self.world.residents.iter().find(|r| r.id == id).unwrap()
    }


    fn working_on(&self, id: &str) -> Option<String> {
        match &self.r(id).order {
            Some(ResidentOrder::WorkAt(o)) => Some(o.building_id.clone()),
            _ => None,
        }
    }

    fn memory(&self, id: &str) -> Value {
        Value::Object(self.r(id).script.as_ref().unwrap().memory.clone())
    }
}

impl Setup {
    /// Ticks until `done` holds, at most `most` ticks; whether it did.
    fn until(&mut self, most: usize, done: impl Fn(&Self) -> bool) -> bool {
        for _ in 0..most {
            if done(self) {
                return true;
            }
            self.tick();
        }
        done(self)
    }

    fn tools(&self, id: &str) -> f64 {
        self.r(id).carried.get(&Good::Tools).copied().unwrap_or(0.0)
    }
}

/// w1 at work on farm f1.
fn at_work() -> Setup {
    let mut s = setup();
    s.give(json!({ "kind": "runScript", "scriptId": work() }));
    s.tick();
    assert_eq!(s.working_on("w1").as_deref(), Some("f1"));
    s
}

#[test]
fn a_fetch_from_the_card_takes_the_worker_back_to_work_with_the_script_s_memory() {
    let mut s = at_work();
    let script_before = s.r("w1").script.as_ref().unwrap().script_id;
    s.give(json!({ "kind": "fetch", "goods": ["tools"], "from": "s1", "errand": true }));
    s.tick();
    assert!(matches!(s.r("w1").order, Some(ResidentOrder::Fetch(_))));
    assert!(s.r("w1").errand.is_some(), "what they did is kept aside");
    assert!(s.r("w1").script.is_none());
    // They fetch the Tools, and go back to the farm under the same script.
    assert!(s.until(200, |s| s.tools("w1") > 0.0), "fetched the Tools");
    assert!(s.until(200, |s| s.working_on("w1").as_deref() == Some("f1")), "back at work");
    assert!(s.r("w1").errand.is_none());
    assert_eq!(s.r("w1").script.as_ref().unwrap().script_id, script_before);
    assert_eq!(s.memory("w1")["workplaceId"], "f1");
    assert!(csp_sim::errands::errand_sound(&s.world).is_empty());
}

#[test]
fn a_plain_fetch_leaves_the_worker_idle_as_before() {
    let mut s = at_work();
    s.give(json!({ "kind": "fetch", "goods": ["tools"], "from": "s1" }));
    s.tick();
    assert!(s.r("w1").errand.is_none());
    assert!(s.until(200, |s| s.tools("w1") > 0.0));
    for _ in 0..20 {
        s.tick();
    }
    assert!(s.r("w1").script.is_none());
    assert!(s.r("w1").order.is_none(), "idle after a plain fetch");
}

#[test]
fn another_order_on_the_way_drops_the_errand() {
    let mut s = at_work();
    s.give(json!({ "kind": "fetch", "goods": ["tools"], "from": "s1", "errand": true }));
    s.tick();
    s.give(json!({ "kind": "walkTo", "x": 20, "y": 6 }));
    s.tick();
    assert!(s.r("w1").errand.is_none());
    assert!(s.until(200, |s| s.r("w1").order.is_none()), "walked there");
    for _ in 0..5 {
        s.tick();
    }
    assert!(s.r("w1").script.is_none(), "the walk replaced the errand and the work");
}

#[test]
fn an_idle_resident_s_errand_keeps_nothing() {
    let mut s = setup();
    s.give_to("w2", json!({ "kind": "fetch", "goods": ["tools"], "from": "s1", "errand": true }));
    s.tick();
    assert!(s.r("w2").errand.is_none());
}
