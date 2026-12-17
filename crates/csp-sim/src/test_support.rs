//! Test helpers for the rule tests: small worlds built by hand, and `world_with_city` as the
//! TypeScript built it (`foundStartingCity` on `cityTerrain`).

use csp_shared::terrain::{Terrain, TerrainMap};
use csp_shared::world::{Building, BuildingKind, City, Resident, Stat, StatRecord, WorldState};

use crate::random::Mulberry32;
use crate::residents::{new_resident, NewResident};

/// An open map of Plains, `size` tiles along each side (`plains`).
pub fn plains(size: i32) -> TerrainMap {
    TerrainMap { size, tiles: vec![Terrain::Plains as u8; (size * size) as usize] }
}

/// A resident of nobody, idle at (0, 0) with base stats of 10, for tests.
pub fn resident(id: &str) -> Resident {
    let mut m = Mulberry32::new(1.0);
    let fields = NewResident { id, owner: None, city_id: None, x: 0.0, y: 0.0, tick: 0.0 };
    let mut r = new_resident(&mut || m.next(), &fields, None);
    let stat = Stat { base: 10.0, trained: 0.0 };
    r.stats = StatRecord {
        strength: stat.clone(),
        endurance: stat.clone(),
        agility: stat.clone(),
        intellect: stat,
    };
    r
}

/// Adds a city with its town hall at (x, y) to a test world (`addCity`); the town hall's id is
/// `{id}-hall`.
pub fn add_city(world: &mut WorldState, id: &str, realm_id: Option<&str>, x: f64, y: f64) {
    let hall = building(&format!("{id}-hall"), BuildingKind::TownHall, Some(id), x, y);
    world.buildings.push(hall);
    world.cities.push(City {
        id: id.into(),
        name: "Ashford".into(),
        game_name: None,
        realm_id: realm_id.map(str::to_string),
        town_hall_id: format!("{id}-hall"),
        trade_org: None,
        workplace_ids: None,
        scouted: None,
        former_player: None,
        occupation: None,
        outsiders: None,
        alarmed_attackers: None,
        outweighed: None,
        threats: None,
        danger_places: None,
        stance: None,
        retaliating: None,
        temperament: None,
        layout: realm_id.is_none().then_some(csp_shared::world::CityLayout::Grid),
    });
}

/// A finished building of a city.
pub fn building(id: &str, kind: BuildingKind, city_id: Option<&str>, x: f64, y: f64) -> Building {
    Building {
        id: id.into(),
        kind,
        city_id: city_id.map(str::to_string),
        realm_id: None,
        x,
        y,
        stock: None,
        site: None,
        teardown: None,
        closed: None,
        damage: None,
        breedings: None,
        decay: None,
        ruined_at: None,
        repair: None,
        material: None,
        topic: None,
    }
}

/// A fresh world on `cityTerrain` where Player 1 has founded their starting city
/// (`worldWithCity`), with its terrain.
pub fn world_with_city() -> (WorldState, TerrainMap) {
    (crate::test_world::world_with_city(), crate::test_world::city_terrain().clone())
}

/// The seed-1 map of 1536 tiles as today's generator makes it: a mainland with its regions and
/// islands (ADR 0035), unlike `cityTerrain`, which is the TypeScript's. Made once.
pub fn new_land() -> &'static TerrainMap {
    static TERRAIN: std::sync::OnceLock<TerrainMap> = std::sync::OnceLock::new();
    TERRAIN.get_or_init(|| crate::terrain_gen::generate_terrain(1, 1536))
}

/// A generated world on `new_land` where Player 1 has founded their starting city
/// (`worldWithPost`), with its terrain. The world is generated once and cloned for each test.
pub fn world_with_post() -> (WorldState, TerrainMap) {
    static WORLD: std::sync::OnceLock<WorldState> = std::sync::OnceLock::new();
    let terrain = new_land();
    let world = WORLD.get_or_init(|| {
        let mut world = crate::world::generate_world(terrain, 1);
        crate::starting_city::found_starting_city(&mut world, terrain, 1, None);
        world
    });
    (world.clone(), terrain.clone())
}

/// A JSON value with every number as an `f64`, so a Rust `1.0` and a TypeScript `1` compare equal.
pub fn as_numbers(v: &serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match v {
        Value::Number(n) => n.as_f64().map_or(Value::Null, |f| serde_json::json!(f)),
        Value::Array(a) => Value::Array(a.iter().map(as_numbers).collect()),
        Value::Object(o) => {
            Value::Object(o.iter().map(|(k, v)| (k.clone(), as_numbers(v))).collect())
        }
        other @ (Value::Null | Value::Bool(_) | Value::String(_)) => other.clone(),
    }
}

/// Whether a Rust value serialises to what the TypeScript wrote, numbers compared as `f64`.
pub fn same_json<T: serde::Serialize>(rust: &T, typescript: &serde_json::Value) -> bool {
    as_numbers(&serde_json::to_value(rust).expect("serialisable")) == as_numbers(typescript)
}

/// The city rests with these residents and its buildings, on a day that adds nothing.
pub fn rest_city(world: &mut WorldState, city: &str, residents: &[String]) {
    let at = |id: &String| {
        let r = world.residents.iter().find(|r| r.id == *id).expect("a resident");
        (id.clone(), csp_shared::world::Tile { x: r.x, y: r.y })
    };
    let rest = csp_shared::world::Resting {
        since: world.tick,
        days: 0,
        until: u64::MAX,
        day: csp_shared::world::MeasuredDay {
            jobs: Default::default(),
            until: 0,
            from: 0,
            to: csp_shared::time::TICKS_PER_GAME_DAY as u64,
            adds: Default::default(),
            least: Default::default(),
            food_peak: 0.0,
            loads: Vec::new(),
            standing: 0,
            sites: 0,
            stood: residents.iter().map(at).collect(),
        },
        buildings: crate::world_index::city_buildings(world, city).map(|b| b.id.clone()).collect(),
        piles: Vec::new(),
        horses: Vec::new(),
        carriages: Vec::new(),
    };
    world.city_rests.insert(city.to_string(), csp_shared::world::CityRest::Resting(rest));
    world.rest_changes += 1;
    // As a city goes to rest: its NPC plan, if it has one, passed in the step just done (#1899).
    if let Some(plan) = world.city_plans.get_mut(city) {
        plan.planned_at = world.tick as f64 - 1.0;
    }
}
