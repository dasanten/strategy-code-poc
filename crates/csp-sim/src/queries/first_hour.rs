//! What the first-hour card's steps read from the world (`CONTEXT.md`: First hour): each step is
//! seen done here, from the game's own state, and the server ticks it on the Player's card.
//! Nothing here changes the world.

use csp_shared::balance::WORKPLACE_MAX_WORKERS;
use csp_shared::world::{RealmEventWhat, ResourceKind, WorldState};

use crate::queries::city::has_food_surplus;
use crate::queries::city_area::in_city_area;
use crate::queries::names::kind_name;

/// Which of the first-hour steps the world shows done for a realm and its Player, now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FirstHourSeen {
    /// A Stone node lies on ground the Player has explored.
    pub find_stone: bool,
    /// The realm laid out a site of a workplace outside its cities' areas (`away_workplace`).
    pub build_away: bool,
    /// Two of the realm's residents are paired (`CONTEXT.md`: Pairing).
    pub pair: bool,
    /// The Leader's city has a Food surplus (`CONTEXT.md`: Food surplus), so drifters may come.
    pub food_surplus: bool,
    /// A resident or army of the realm runs a script of the Player's own, not a task's.
    pub own_script: bool,
    /// The Player traded: bought, sold, swapped or traded a horse (`traded`).
    pub trade: bool,
}

/// The first-hour steps the world shows done now. `explored` tells whether the Player has
/// explored a tile; `size` is the map's.
pub fn first_hour_seen(
    world: &WorldState,
    realm_id: &str,
    user_id: u64,
    explored: impl Fn(i32, i32) -> bool,
    size: i32,
) -> FirstHourSeen {
    FirstHourSeen {
        find_stone: found_stone(world, explored),
        build_away: away_workplace(world, realm_id, size),
        pair: has_pair(world, realm_id),
        food_surplus: food_surplus(world, realm_id),
        own_script: runs_own_script(world, realm_id),
        trade: traded(world, user_id),
    }
}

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

/// Whether a resident or army of the realm runs a script of the Player's own: one with no task,
/// so not a task's default nor its copy.
pub fn runs_own_script(world: &WorldState, realm_id: &str) -> bool {
    let own =
        |s: &Option<csp_shared::world::RunningScript>| s.as_ref().is_some_and(|s| s.task.is_none());
    world.residents.iter().any(|r| r.owner.as_deref() == Some(realm_id) && own(&r.script))
        || world.armies.iter().any(|a| a.realm_id == realm_id && own(&a.script))
}

/// Whether the Player's realm log shows a trade that went through: goods bought or sold, a swap,
/// or a horse bought or sold (`CONTEXT.md`: Trading with an NPC city, Trading with the Trade
/// Organization, Swap, Horse market).
pub fn traded(world: &WorldState, user_id: u64) -> bool {
    world.events.iter().filter(|e| e.user_id == user_id).any(|e| match &e.what {
        RealmEventWhat::Traded { units, .. } | RealmEventWhat::Swapped { units, .. } => {
            *units > 0.0
        }
        RealmEventWhat::HorseBought { problem, .. } | RealmEventWhat::HorseSold { problem, .. } => {
            problem.is_none()
        }
        _ => false,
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
        assert_eq!(first_hour_seen(&w, "r", 7, |_, _| true, SIZE), FirstHourSeen::default());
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
    fn only_a_script_with_no_task_is_the_players_own() {
        let mut w = world();
        let script = |task: Option<&str>| -> RunningScript {
            serde_json::from_value(serde_json::json!({ "scriptId": 3, "task": task, "memory": {} }))
                .unwrap()
        };
        let lead = w.residents.iter().position(|r| r.id == "lead").unwrap();
        w.residents[lead].script = Some(script(Some("work")));
        assert!(!runs_own_script(&w, "r"));
        w.residents[lead].script = Some(script(None));
        assert!(runs_own_script(&w, "r"));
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
