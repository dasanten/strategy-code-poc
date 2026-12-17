//! Research in a resting city (`docs/context/research.md`: Progress; T135.4): a city whose scholars
//! research rests, fares as played in full, and a topic finished at rest is known and logged once.

use csp_shared::terrain::TerrainMap;
use csp_shared::world::{
    BuildingKind, Pile, RealmEventWhat, ResearchOrder, ResidentOrder, Tile, Topic, WorldState,
};

use super::shortcut::{Play, FEW};
use super::shortcut_tests::compare;
use super::*;
use crate::queries::residents::can_work;
use crate::research::{knows, level_of};
use crate::test_support::world_with_city;

/// A Player's starting city whose last house is an Academy researching Mining, with three of its
/// grown residents its scholars and the goods for the whole topic on its pile. Returns the realm.
fn city_with_scholars() -> (WorldState, TerrainMap, String) {
    let (mut world, terrain) = world_with_city();
    let tick = world.tick as f64;
    let i = world.buildings.iter().rposition(|b| b.kind == BuildingKind::House).expect("a house");
    let academy = &mut world.buildings[i];
    academy.kind = BuildingKind::Academy;
    academy.topic = Some(Topic::Mining);
    let (id, x, y) = (academy.id.clone(), academy.x, academy.y);
    let goods = [("food", 30.0), ("wood", 20.0), ("stone", 20.0)];
    let goods = goods.iter().map(|(g, n)| (crate::queries::names::good_of(g).unwrap(), *n));
    world.piles.push(Pile { id: "academy-pile".into(), x, y, goods: goods.collect() });
    let mut realm = String::new();
    let grown =
        world.residents.iter_mut().filter(|r| r.owner.is_some() && can_work(r.born_at, tick));
    for r in grown.take(3) {
        (r.x, r.y) = (x, y);
        r.script = None;
        r.order = Some(ResidentOrder::Research(ResearchOrder {
            building_id: id.clone(),
            at: Tile { x, y },
        }));
        realm = r.owner.clone().unwrap();
    }
    (world, terrain, realm)
}

#[test]
fn a_city_whose_scholars_research_rests_and_fares_as_played_in_full() {
    let (world, terrain, _) = city_with_scholars();
    // At rest for most of its first day: research keeps no city awake by itself.
    assert!(compare(world, &terrain, 0, &[1], FEW) >= 0.5);
}

#[test]
fn a_topic_finished_at_rest_is_known_by_the_realm_and_logged_once() {
    let (world, terrain, realm) = city_with_scholars();
    let mut play = Play::new(world, &terrain, None, false);
    let mut rested = false;
    while !knows(&play.game.world, &realm, Topic::Mining) {
        play.tick();
        rested |= play.rests();
        assert!(play.game.world.tick < 10 * DAY, "Mining never finished");
    }
    assert!(rested, "the city rested while its scholars researched");
    let world = &play.game.world;
    assert_eq!(level_of(world, &realm, Topic::Mining), 1);
    let learned = |w: &WorldState| {
        w.events.iter().filter(|e| matches!(&e.what, RealmEventWhat::TopicLearned(_))).count()
    };
    assert_eq!(learned(world), 1);
    // Days on, still once, and the city goes on resting.
    for _ in 0..2 * DAY {
        play.tick();
    }
    assert_eq!(learned(&play.game.world), 1);
}
