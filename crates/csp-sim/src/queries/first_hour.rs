//! What the first-hour card's steps read from the world (`CONTEXT.md`: First hour): each step is
//! seen done here, from the game's own state, and the server ticks it on the Player's card.
//! Nothing here changes the world.

use csp_shared::balance::{STORAGE_BESIDE_TILES, WORKPLACE_MAX_WORKERS};
use csp_shared::world::{BuildingKind, RealmEventWhat, ResourceKind, WorldState};

use crate::queries::city::has_food_surplus;
use crate::queries::city_area::in_city_area;
use crate::queries::names::kind_name;
use crate::research::{academy_holder, is_academy};

/// Whether a Stone node lies on a tile the Player has explored.
pub fn found_stone(world: &WorldState, explored: impl Fn(i32, i32) -> bool) -> bool {
    world
        .nodes
        .iter()
        .any(|n| n.kind == ResourceKind::Stone && explored(n.x.floor() as i32, n.y.floor() as i32))
}

/// Whether the realm has laid out a site of a workplace (`WORKPLACE_MAX_WORKERS`) outside the
/// area of every city of its own. Ticked when laid out: a finished workplace belongs to nobody
/// (`CONTEXT.md`: Workplace), so the world no longer says who built it.
pub fn away_workplace(world: &WorldState, realm_id: &str, size: i32) -> bool {
    let own: Vec<&str> = world
        .cities
        .iter()
        .filter(|c| c.realm_id.as_deref() == Some(realm_id))
        .map(|c| c.id.as_str())
        .collect();
    world.buildings.iter().any(|b| {
        b.site.is_some()
            && b.realm_id.as_deref() == Some(realm_id)
            && WORKPLACE_MAX_WORKERS.get(kind_name(b.kind)).is_some()
            && !own.iter().any(|c| in_city_area(world, c, b.x, b.y, size))
    })
}

/// Whether the realm has a storage outside the area of every city of its own, laid out or
/// finished (`CONTEXT.md`: Outpost storage), within `STORAGE_BESIDE_TILES` of a workplace or a
/// site of one that also lies outside them: its workers and builders no longer walk home for each
/// load and meal.
pub fn storage_beside_far_workplace(world: &WorldState, realm_id: &str, size: i32) -> bool {
    let own: Vec<&str> = world
        .cities
        .iter()
        .filter(|c| c.realm_id.as_deref() == Some(realm_id))
        .map(|c| c.id.as_str())
        .collect();
    let away = |x: f64, y: f64| !own.iter().any(|c| in_city_area(world, c, x, y, size));
    let workplaces: Vec<(f64, f64)> = world
        .buildings
        .iter()
        .filter(|b| WORKPLACE_MAX_WORKERS.get(kind_name(b.kind)).is_some() && away(b.x, b.y))
        .map(|b| (b.x, b.y))
        .collect();
    world.buildings.iter().any(|b| {
        b.kind == BuildingKind::Storage
            && b.realm_id.as_deref() == Some(realm_id)
            && away(b.x, b.y)
            && workplaces.iter().any(|(x, y)| (x - b.x).hypot(y - b.y) <= STORAGE_BESIDE_TILES)
    })
}

/// Whether two of the realm's residents are paired.
pub fn has_pair(world: &WorldState, realm_id: &str) -> bool {
    world.residents.iter().any(|r| r.owner.as_deref() == Some(realm_id) && r.pair.is_some())
}

/// Whether the city of the realm's Leader has a Food surplus (`has_food_surplus`), the one the
/// drifters come to (`CONTEXT.md`: Drifter).
pub fn food_surplus(world: &WorldState, realm_id: &str) -> bool {
    let Some(realm) = world.realms.iter().find(|r| r.id == realm_id) else { return false };
    crate::drifters::leader_city(world, realm)
        .is_some_and(|ci| has_food_surplus(world, &world.cities[ci]))
}

/// Whether the realm has an Academy (`docs/context/research.md`: Academy): a site it laid out, or a
/// finished one of its cities or with its scholars in it. A finished Academy belongs to nobody, so
/// the site is what usually tells; the server looks often enough to see it.
pub fn has_academy(world: &WorldState, realm_id: &str) -> bool {
    let own = |city: &Option<String>| {
        city.as_deref().is_some_and(|c| {
            world.cities.iter().any(|x| x.id == c && x.realm_id.as_deref() == Some(realm_id))
        })
    };
    world.buildings.iter().filter(|b| b.kind == BuildingKind::Academy).any(|b| {
        (b.site.is_some() && b.realm_id.as_deref() == Some(realm_id))
            || (is_academy(b)
                && (own(&b.city_id) || academy_holder(world, b).as_deref() == Some(realm_id)))
    })
}

/// Whether the realm has begun a topic (`docs/context/research.md`: Progress, Knowing a topic): its
/// scholars put work into one, or it knows one.
pub fn began_research(world: &WorldState, realm_id: &str) -> bool {
    world.research.get(realm_id).is_some_and(|r| !r.progress.is_empty() || !r.known.is_empty())
}

/// Whether a resident or army of the realm runs a script of the Player's own: one with no task,
/// The library scripts the realm's residents and armies run now, by id, each once: whether one
/// is the Player's own and not their version of a task's default, only their script library
/// says (the server's `scripts` table). A task's default as the game gives it (id 0) is none.
pub fn running_script_ids(world: &WorldState, realm_id: &str) -> Vec<u64> {
    let residents = world.residents.iter().filter(|r| r.owner.as_deref() == Some(realm_id));
    let armies = world.armies.iter().filter(|a| a.realm_id == realm_id);
    let mut ids: Vec<u64> = residents
        .filter_map(|r| r.script.as_ref())
        .chain(armies.filter_map(|a| a.script.as_ref()))
        .map(|s| s.script_id)
        .filter(|id| *id != 0)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Whether the Player's realm log shows a trade that went through: goods bought or sold, a swap,
/// or a horse bought or sold (`CONTEXT.md`: Trading with an NPC city, Trading with the Trade
/// Organization, Swap, Horse market).
pub fn traded(world: &WorldState, user_id: u64) -> bool {
    world.events.iter().filter(|e| e.user_id == user_id).any(|e| {
        matches!(&e.what, RealmEventWhat::Traded { units, .. }
            | RealmEventWhat::Swapped { units, .. } if *units > 0.0)
            || matches!(&e.what, RealmEventWhat::HorseBought { problem, .. }
                | RealmEventWhat::HorseSold { problem, .. } if problem.is_none())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_world::{add_city, building, empty_world, realm, resident};
    use csp_shared::world::{BuildingKind, ConstructionSite, Pair, ResourceNode, RunningScript};

    const SIZE: i32 = 256;

    /// A realm "r" of Player 7 with its city "c" at (50, 50), its Leader "lead" living there.
    fn world() -> WorldState {
        let mut w = empty_world();
        add_city(&mut w, "c", Some("r"), 50.0, 50.0, None);
        let i = resident(&mut w, "lead", Some("r"), 50.0, 51.0);
        w.residents[i].city_id = Some("c".into());
        realm(&mut w, "r", 7, "lead");
        w
    }

    #[test]
    fn a_fresh_realm_has_done_none_of_the_steps() {
        let w = world();
        assert!(!found_stone(&w, |_, _| true));
        assert!(!away_workplace(&w, "r", SIZE));
        assert!(!storage_beside_far_workplace(&w, "r", SIZE));
        assert!(!has_pair(&w, "r"));
        assert!(!food_surplus(&w, "r"));
        assert!(running_script_ids(&w, "r").is_empty());
        assert!(!traded(&w, 7));
        assert!(!has_academy(&w, "r"));
        assert!(!began_research(&w, "r"));
    }

    #[test]
    fn an_academy_counts_laid_out_by_the_realm_or_finished_in_its_city() {
        let mut w = world();
        let a = building(&mut w, "a", BuildingKind::Academy, None, 140.0, 50.0);
        assert!(!has_academy(&w, "r"), "nobody's, in no city of the realm");
        w.buildings[a].realm_id = Some("x".into());
        w.buildings[a].site = Some(ConstructionSite { delivered: Default::default(), work: 0.0 });
        assert!(!has_academy(&w, "r"), "another realm's site");
        w.buildings[a].realm_id = Some("r".into());
        assert!(has_academy(&w, "r"));
        building(&mut w, "b", BuildingKind::Academy, Some("c"), 60.0, 50.0);
        w.buildings.remove(a);
        assert!(has_academy(&w, "r"), "finished in the realm's city");
        let b = w.buildings.iter().position(|x| x.id == "b").unwrap();
        w.buildings[b].city_id = None;
        assert!(!has_academy(&w, "r"));
    }

    #[test]
    fn research_is_begun_once_work_went_into_a_topic_or_one_is_known() {
        use csp_shared::world::{Research, Topic, TopicProgress};
        let mut w = world();
        w.research.insert("r".into(), Research::default());
        assert!(!began_research(&w, "r"));
        let progress = TopicProgress { work: 1.0, used: Default::default() };
        w.research.get_mut("r").unwrap().progress.insert(Topic::Mining, progress);
        assert!(began_research(&w, "r"));
        let mut known = Research::default();
        known.known.insert(Topic::Mining, 1);
        w.research.insert("r".into(), known);
        assert!(began_research(&w, "r"));
    }

    #[test]
    fn stone_is_found_once_its_node_lies_on_explored_ground() {
        let mut w = world();
        w.nodes.push(ResourceNode::new("n1", ResourceKind::Forest, 10.0, 10.0));
        w.nodes.push(ResourceNode::new("n2", ResourceKind::Stone, 140.0, 20.0));
        assert!(!found_stone(&w, |x, _| x < 100));
        assert!(found_stone(&w, |x, y| (x, y) == (140, 20)));
    }

    #[test]
    fn a_workplace_site_counts_only_away_from_the_realms_cities_and_its_own() {
        let mut w = world();
        let site = |w: &mut WorldState, id: &str, kind, x, realm: &str| {
            let b = building(w, id, kind, None, x, 50.0);
            w.buildings[b].realm_id = Some(realm.into());
            w.buildings[b].site =
                Some(ConstructionSite { delivered: Default::default(), work: 0.0 });
        };
        // Beside the town hall, in the city's area.
        site(&mut w, "near", BuildingKind::Quarry, 52.0, "r");
        // Away, but no workplace.
        site(&mut w, "house", BuildingKind::House, 150.0, "r");
        // Away, another realm's.
        site(&mut w, "theirs", BuildingKind::Quarry, 160.0, "x");
        assert!(!away_workplace(&w, "r", SIZE));
        site(&mut w, "quarry", BuildingKind::Quarry, 140.0, "r");
        assert!(away_workplace(&w, "r", SIZE));
    }

    #[test]
    fn a_pair_counts_only_in_the_realm() {
        let mut w = world();
        let other = resident(&mut w, "o", Some("x"), 0.0, 0.0);
        w.residents[other].pair = Some(Pair { partner_id: "p".into(), since: 0.0 });
        assert!(!has_pair(&w, "r"));
        let lead = w.residents.iter().position(|r| r.id == "lead").unwrap();
        w.residents[lead].pair = Some(Pair { partner_id: "p".into(), since: 0.0 });
        assert!(has_pair(&w, "r"));
    }

    #[test]
    fn a_food_surplus_is_the_leaders_citys() {
        let mut w = world();
        let s = building(&mut w, "store", BuildingKind::Storage, Some("c"), 47.0, 47.0);
        assert!(!food_surplus(&w, "r"));
        w.buildings[s].stock =
            Some(serde_json::from_value(serde_json::json!({ "food": 1000 })).unwrap());
        assert!(food_surplus(&w, "r"));
    }

    #[test]
    fn the_library_scripts_running_are_named_once_and_a_games_default_is_none() {
        let mut w = world();
        let script = |id: u64, task: Option<&str>| -> RunningScript {
            serde_json::from_value(
                serde_json::json!({ "scriptId": id, "task": task, "memory": {} }),
            )
            .unwrap()
        };
        let lead = w.residents.iter().position(|r| r.id == "lead").unwrap();
        w.residents[lead].script = Some(script(0, Some("work")));
        assert!(running_script_ids(&w, "r").is_empty());
        w.residents[lead].script = Some(script(7, None));
        assert_eq!(running_script_ids(&w, "r"), vec![7]);
    }

    #[test]
    fn a_storage_counts_only_away_from_the_realms_cities_and_beside_a_workplace_there() {
        let mut w = world();
        let own = |w: &mut WorldState, id: &str, kind, x: f64, realm: &str| {
            let b = building(w, id, kind, None, x, 50.0);
            w.buildings[b].realm_id = Some(realm.into());
        };
        own(&mut w, "quarry", BuildingKind::Quarry, 140.0, "r");
        // In the city's area; away but far from the quarry; another realm's beside it.
        own(&mut w, "home", BuildingKind::Storage, 52.0, "r");
        own(&mut w, "lone", BuildingKind::Storage, 200.0, "r");
        own(&mut w, "theirs", BuildingKind::Storage, 143.0, "x");
        assert!(!storage_beside_far_workplace(&w, "r", SIZE));
        own(&mut w, "beside", BuildingKind::Storage, 140.0 + STORAGE_BESIDE_TILES, "r");
        assert!(storage_beside_far_workplace(&w, "r", SIZE));
    }

    #[test]
    fn a_trade_counts_once_goods_changed_hands() {
        let mut w = world();
        let trade = |units: f64| RealmEventWhat::Traded {
            resident_id: "lead".into(),
            name: "lead".into(),
            side: csp_shared::world::TradeSide::Buy,
            good: csp_shared::world::Good::Food,
            units,
            wanted: 10.0,
            coins: 0.0,
            x: 0.0,
            y: 0.0,
            with_trader: None,
            at_storage: Some(true),
            standing: None,
        };
        crate::events::record_player_event(&mut w, 7, trade(0.0));
        crate::events::record_player_event(&mut w, 8, trade(5.0));
        assert!(!traded(&w, 7));
        crate::events::record_player_event(&mut w, 7, trade(5.0));
        assert!(traded(&w, 7));
    }
}
