//! A daughter's builders stop fetching from their mother the tick their storage stands
//! (`CONTEXT.md`: Founding; #1860).

use csp_shared::world::{
    BuildOrder, ConstructionSite, FetchOrder, FetchPhase, GoodsPlace, RunningScript, Task,
};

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
