//! A full town founds a village far off, which then feeds itself (`CONTEXT.md`: Founding).

use super::*;
use crate::npc_founding::daughter_min_distance;
use crate::queries::residents::is_armed;

#[test]
#[ignore = "15.8 s alone; see #1132"]
fn founds_a_village_480_tiles_away_within_a_few_game_weeks_which_then_feeds_itself() {
    let mut t = full_town(1300);
    let home = t.home();
    node(&mut t.world, &mut t.terrain, ResourceKind::Forest, home.x + 40.0, home.y);
    node(&mut t.world, &mut t.terrain, ResourceKind::Stone, home.x, home.y + 60.0);
    let mother = t.city.clone();
    let daughter = |w: &WorldState| {
        w.cities
            .iter()
            .find(|c| c.id != mother && c.realm_id.is_none() && c.trade_org.is_none())
            .map(|c| c.id.clone())
    };
    // Until the town hall stands and the party has moved to the daughter, the tick after.
    let moved = |w: &WorldState| {
        daughter(w).is_some_and(|d| w.residents.iter().any(|r| r.city_id.as_deref() == Some(&d)))
    };
    for _ in 0..40 {
        run(&mut t.world, &t.terrain, DAY as usize, &moved);
        if moved(&t.world) {
            break;
        }
        // Its soldiers stay single: which of a pair carries the child is chance, and a town whose
        // spare soldier does sends its party without an escort (`CONTEXT.md`: Escort, #1820).
        soldiers_stay_single(&mut t.world);
    }
    let village = daughter(&t.world).expect("a daughter");
    let v = t.world.cities.iter().find(|c| c.id == village).unwrap();
    assert!(CITY_NAMES.contains(&v.name.as_str()));
    let hall = town_hall_of(&t.world, v).unwrap();
    let mother_hall = town_hall_of(&t.world, t.city()).unwrap();
    // The usual distance runs from a city's town hall to the new village's middle
    // (`npcSiteFits`).
    let far = daughter_min_distance(t.terrain.size) - NPC_VILLAGE.size / 2.0;
    let at = |b: &Building| (b.x as i32, b.y as i32);
    assert!(wrap_distance(t.terrain.size, at(mother_hall), at(hall)) > far);
    let people: Vec<_> =
        t.world.residents.iter().filter(|r| r.city_id.as_deref() == Some(&village)).collect();
    assert!(people.len() as f64 >= NPC_VILLAGE.residents);
    assert!(people
        .iter()
        .any(|r| { held(&r.carried, Good::Spear) != 0.0 || held(&r.carried, Good::Sword) != 0.0 }));
    // A founding party takes no horses (`CONTEXT.md`: NPC horses).
    assert!(t.world.horses.iter().all(|h| h.city_id.as_deref() != Some(&village)));
    let standing = |of: &str, toward: &str| {
        t.world.standings.iter().find(|s| s.of == of && s.toward == toward).map_or(0.0, |s| s.value)
    };
    assert!(standing(&mother, &village) > NPC_FOUND_STANDING - 1.0);
    assert!(standing(&village, &mother) > NPC_FOUND_STANDING - 1.0);
    assert!(t.party().is_empty());

    // It builds its storage and a farm, and feeds itself from the farm.
    run(&mut t.world, &t.terrain, (20.0 * DAY) as usize, &|_| false);
    let has = |k: BuildingKind| {
        t.world
            .buildings
            .iter()
            .any(|b| b.kind == k && b.city_id.as_deref() == Some(&village) && b.site.is_none())
    };
    assert!(has(BuildingKind::Storage));
    assert!(has(BuildingKind::Farm));
    let alive: Vec<_> = t
        .world
        .residents
        .iter()
        .filter(|r| r.city_id.as_deref() == Some(&village) && r.health > 0.0)
        .collect();
    assert!(alive.len() as f64 >= NPC_VILLAGE.residents);
    let farm = t
        .world
        .buildings
        .iter()
        .find(|b| b.kind == BuildingKind::Farm && b.city_id.as_deref() == Some(&village))
        .unwrap();
    assert!(alive.iter().any(|r| {
        r.script.as_ref().and_then(|s| s.memory.get("workplaceId")) == Some(&json!(farm.id))
    }));
    let storage = npc_home(&t.world, &village).unwrap();
    assert!(storage.stock.as_ref().map_or(0.0, |s| held(s, Good::Food)) > 0.0);
}

/// Ends the pairs of the armed, on both sides: one left paired with somebody who isn't breaks
/// `pairs-hold-together`, and a resting city's people are not looked at to end it.
fn soldiers_stay_single(world: &mut WorldState) {
    let armed: Vec<String> =
        world.residents.iter().filter(|r| is_armed(r)).map(|r| r.id.clone()).collect();
    for r in &mut world.residents {
        let with = r.pair.as_ref().map(|p| &p.partner_id);
        if armed.contains(&r.id) || with.is_some_and(|id| armed.contains(id)) {
            r.pair = None;
        }
    }
}
