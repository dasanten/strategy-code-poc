//! A daughter's builders stop fetching from their mother the tick their storage stands
//! (`CONTEXT.md`: Founding; #1860), and go there for Food while they still have what the walk eats
//! (#1933).

use csp_shared::balance::{road_crew_food, NPC_NODE_REACH};
use csp_shared::world::{
    BuildOrder, ConstructionSite, FetchOrder, FetchPhase, GoodsPlace, RunningScript, Task,
};
use serde_json::Value;

use super::*;
use crate::npc_behaviour::default_script;
use crate::npc_founding::mother_fetch_sound;
use crate::queries::building::{build_materials, work_of};

/// A daughter's storage, its site holding all it takes and `work_left` ticks or so of work short
/// of done, with one of its people building it and another on the way to the mother's storage for
/// Wood. Steps the world once; returns it with who fetches and the storage's id.
fn stepped_once(work_left: f64) -> (Town, usize, String) {
    let mut t = full_for(110, npc_full_days(110.0));
    t.plan_city();
    let at = t.plan().founding_site.expect("a site");
    let (_, daughter) = hall_and_city(&mut t.world, at.x, at.y);
    let city = t.city.clone();
    assert_eq!(found_daughter(&mut t.world, &city), Some(daughter.clone()));
    let mothers = t.home().id;

    let at = Tile { x: at.x + 4.0, y: at.y };
    let (id, kind) = ("dstore".to_string(), BuildingKind::Storage);
    let mut storage = crate::test_support::building(&id, kind, Some(&daughter), at.x, at.y);
    storage.site = Some(ConstructionSite { delivered: build_materials(kind), work: 0.0 });
    let work = work_of(&storage) - work_left;
    storage.site.as_mut().expect("a site").work = work;
    t.world.buildings.push(storage);

    let people: Vec<usize> = (0..t.world.residents.len())
        .filter(|&i| t.world.residents[i].city_id.as_deref() == Some(&daughter))
        .collect();
    let (builds, fetches) = (people[0], people[1]);
    let script = |more: serde_json::Value| -> Option<RunningScript> {
        let mut memory = json!({ "building": "storage", "at": { "x": at.x, "y": at.y } });
        memory["siteId"] = json!(id);
        memory["fetch"] = more;
        Some(default_script(Task::Build, memory))
    };
    let r = &mut t.world.residents[builds];
    (r.x, r.y, r.carried) = (at.x, at.y, Stock::from([(Good::Food, 10.0)]));
    r.script = script(json!(null));
    r.order = Some(ResidentOrder::Build(BuildOrder {
        building: kind,
        at,
        site_id: Some(id.clone()),
        material: None,
    }));
    let r = &mut t.world.residents[fetches];
    (r.x, r.y, r.carried) = (at.x, at.y + 20.0, Stock::from([(Good::Food, 10.0)]));
    r.script = script(json!({ "storageId": mothers, "goods": { "wood": 20 } }));
    r.order = Some(ResidentOrder::Fetch(FetchOrder {
        goods: [(Good::Wood, Some(20.0))].into_iter().collect(),
        from: GoodsPlace::Storage { storage_id: mothers },
        phase: FetchPhase::Walking,
        path: None,
        progress: 0.0,
    }));
    assert_eq!(mother_fetch_sound(&t.world), []);
    Runner::new(&t.terrain).step(&mut t.world, &t.terrain);
    (t, fetches, id)
}

fn stands(t: &Town, id: &str) -> bool {
    t.world.buildings.iter().any(|b| b.id == id && b.site.is_none())
}

#[test]
fn a_fetch_under_way_ends_the_tick_the_daughters_storage_is_finished() {
    let (t, fetches, storage) = stepped_once(0.001);
    assert!(stands(&t, &storage));
    assert_eq!(mother_fetch_sound(&t.world), []);
    let r = &t.world.residents[fetches];
    assert_eq!((&r.order, &r.script), (&None, &None));
    assert_eq!(held(&r.carried, Good::Wood), 0.0);
}

#[test]
fn a_fetch_under_way_goes_on_while_the_daughters_storage_is_a_site() {
    let (t, fetches, storage) = stepped_once(500.0);
    assert!(!stands(&t, &storage));
    assert!(matches!(t.world.residents[fetches].order, Some(ResidentOrder::Fetch(_))));
    assert_eq!(mother_fetch_sound(&t.world), []);
}

/// Bug #1933: Larkspur IV stood some 850 tiles from its mother's storage, its own storage still a
/// site. Its builders went there for Food on their last unit, as if it were near, and four of them
/// went Down on the way. Building it, they go while they still have the Food for the walk: with a
/// unit on them, before they set out on their last.
#[test]
fn a_daughters_builder_far_from_its_mothers_storage_goes_for_food_in_time() {
    let mut t = full_for(110, npc_full_days(110.0));
    t.plan_city();
    let site = t.plan().founding_site.expect("a site");
    let (_, daughter) = hall_and_city(&mut t.world, site.x, site.y);
    let city = t.city.clone();
    assert_eq!(found_daughter(&mut t.world, &city), Some(daughter.clone()));
    let mothers = t.home();
    let at = Tile { x: site.x + 4.0, y: site.y };
    let size = t.terrain.size;
    let far = wrap_distance(size, (mothers.x as i32, mothers.y as i32), (at.x as i32, at.y as i32));
    assert!(far > NPC_NODE_REACH, "{far}");

    // Its storage a site holding all it takes, with one of its people building it.
    let (id, kind) = ("dstore".to_string(), BuildingKind::Storage);
    let mut storage = crate::test_support::building(&id, kind, Some(&daughter), at.x, at.y);
    storage.site = Some(ConstructionSite { delivered: build_materials(kind), work: 0.0 });
    t.world.buildings.push(storage);
    let b = (0..t.world.residents.len())
        .find(|&i| t.world.residents[i].city_id.as_deref() == Some(&daughter))
        .expect("a daughter's resident");
    let mut memory = json!({ "building": "storage", "at": { "x": at.x, "y": at.y } });
    memory["siteId"] = json!(id);
    let r = &mut t.world.residents[b];
    (r.x, r.y, r.carried) = (at.x, at.y, Stock::from([(Good::Food, 1.0)]));
    r.script = Some(default_script(Task::Build, memory));
    r.order = Some(ResidentOrder::Build(BuildOrder {
        building: kind,
        at,
        site_id: Some(id),
        material: None,
    }));

    let mut runner = Runner::new(&t.terrain);
    runner.step(&mut t.world, &t.terrain);
    let food_at = t.world.residents[b]
        .script
        .as_ref()
        .and_then(|s| s.memory.get("foodAt"))
        .and_then(Value::as_f64)
        .expect("Food for the walk to the mother's storage");
    // At least what the walk on plains eats, over the unit they would go at near home.
    assert!(food_at >= road_crew_food(far * WALK_TICKS_PER_TILE), "{food_at}");
    assert!(food_at > 1.0, "{food_at}: near home they would go on their last unit");
    // Their default sets off for it on its next runs, with the unit still on them (the walk itself
    // is the Fetch order's, which on this staged map finds no way there).
    let set_off = |w: &WorldState| {
        let memory = w.residents[b].script.as_ref().map(|s| &s.memory);
        memory.and_then(|m| m.get("food")).is_some_and(|f| !f.is_null())
    };
    for _ in 0..30 {
        if set_off(&t.world) {
            break;
        }
        runner.step(&mut t.world, &t.terrain);
    }
    assert!(set_off(&t.world), "{:?}", t.world.residents[b].script);
    assert_eq!(held(&t.world.residents[b].carried, Good::Food), 1.0);
    assert_eq!(check_all(&t.world, &t.terrain), []);
}
