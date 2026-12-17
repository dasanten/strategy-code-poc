//! Research in a resting city (`docs/context/research.md`: Progress; T135.4): a city whose scholars
//! research rests, fares as played in full, and a topic finished at rest is known and logged once;
//! two cities of a realm on one topic add one Academy's research, resting or not.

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

/// Two starting cities of one realm on a Plains world, each with a house made an Academy on
/// Forestry (an improvement topic, with Smithing and its first level known), three scholars and goods for its first
/// levels on the pile: one topic in two Academies, as when a scholar takes it up at one while the
/// other's are away fetching. Returns the cities.
fn two_cities_on_one_topic() -> (WorldState, TerrainMap, [String; 2]) {
    let (mut world, terrain) = crate::test_world::two_realms_world(128);
    let realm = world.realms[0].id.clone();
    let other = world.realms.remove(1).id;
    for c in world.cities.iter_mut().filter(|c| c.realm_id.as_deref() == Some(other.as_str())) {
        c.realm_id = Some(realm.clone());
    }
    for r in world.residents.iter_mut().filter(|r| r.owner.as_deref() == Some(other.as_str())) {
        r.owner = Some(realm.clone());
    }
    let known = &mut world.research.entry(realm.clone()).or_default().known;
    // Its first level known, so the second, four days of three scholars' work, runs on.
    for t in [Topic::Mining, Topic::Smelting, Topic::Smithing, Topic::Forestry] {
        known.insert(t, 1);
    }
    let cities: Vec<String> = world.cities.iter().map(|c| c.id.clone()).collect();
    let tick = world.tick as f64;
    for city in &cities {
        let of_city = |b: &&mut csp_shared::world::Building| b.city_id.as_deref() == Some(city);
        let academy = world
            .buildings
            .iter_mut()
            .filter(of_city)
            .filter(|b| b.kind == BuildingKind::House)
            .last()
            .expect("a house");
        academy.kind = BuildingKind::Academy;
        academy.topic = Some(Topic::Forestry);
        let (id, x, y) = (academy.id.clone(), academy.x, academy.y);
        let goods = [("food", 200.0), ("wood", 200.0), ("tools", 40.0)];
        let goods = goods.iter().map(|(g, n)| (crate::queries::names::good_of(g).unwrap(), *n));
        world.piles.push(Pile { id: format!("{id}-pile"), x, y, goods: goods.collect() });
        let grown = world
            .residents
            .iter_mut()
            .filter(|r| r.city_id.as_deref() == Some(city.as_str()) && can_work(r.born_at, tick));
        for r in grown.take(3) {
            (r.x, r.y) = (x, y);
            r.script = None;
            let at = Tile { x, y };
            r.order = Some(ResidentOrder::Research(ResearchOrder { building_id: id.clone(), at }));
        }
    }
    let cities = [cities[0].clone(), cities[1].clone()];
    (world, terrain, cities)
}

/// The research gained in `days`, the world played rested (the city `watched` kept awake), and in
/// full; and how long both cities rested at once and each alone.
fn research_after(watched: Option<&str>, days: u64) -> (f64, f64, [u64; 2]) {
    let (world, terrain, cities) = two_cities_on_one_topic();
    let before = super::research::done(&world);
    let mut full = Play::new(world.clone(), &terrain, None, true);
    let mut rested = Play::new(world, &terrain, None, false);
    if let Some(city) = watched {
        rested.game.scratch.watched = [city.to_string()].into();
    }
    let mut resting = [0, 0];
    for _ in 0..days * DAY {
        full.tick();
        rested.tick();
        let rests =
            |c: &str| matches!(rested.game.world.city_rests.get(c), Some(CityRest::Resting(_)));
        let (a, b) = (rests(&cities[0]), rests(&cities[1]));
        resting[0] += u64::from(a && b);
        resting[1] += u64::from(a != b);
    }
    let done = super::research::done;
    (done(&rested.game.world) - before, done(&full.game.world) - before, resting)
}

/// Whether `rested` lies within `SHARE` of `full`, as goods are compared.
fn about(rested: f64, full: f64) -> bool {
    (rested - full).abs() <= 0.1 * full
}

#[test]
fn two_resting_cities_on_one_topic_add_one_academys_research() {
    let (rested, full, resting) = research_after(None, 3);
    assert!(resting[0] > DAY, "both cities rested at once for a day: {resting:?}");
    assert!(about(rested, full), "rested {rested:.0}, played in full {full:.0}");
}

#[test]
fn a_resting_and_an_awake_city_on_one_topic_add_one_academys_research() {
    let (_, _, cities) = two_cities_on_one_topic();
    let (rested, full, resting) = research_after(Some(&cities[1]), 3);
    assert!(resting[1] > DAY, "one city rested while the other was awake: {resting:?}");
    assert!(about(rested, full), "rested {rested:.0}, played in full {full:.0}");
}
