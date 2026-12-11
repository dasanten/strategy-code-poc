//! The benchmarks build their worlds and step them (`bench-world`, `bench-sim`; T87.8).
use csp_server::bench::{
    bench_broadcast, bench_land, bench_sim, bench_world, fill, hq, save_from, village, villages,
    Scene, SceneName,
};
use csp_server::db::open_db;
use csp_server::saves::{save_terrain, save_world};
use csp_shared::terrain::wrap_distance;
use csp_shared::world::{City, TradeOrgCity};
use csp_sim::invariants::check_all;
use csp_sim::terrain_gen::generate_terrain;
use csp_sim::tick::TICK_PHASES;
use csp_sim::world::{create_world, generate_world};

fn lines(run: impl FnOnce(&mut dyn FnMut(&str))) -> Vec<String> {
    let mut lines = Vec::new();
    run(&mut |l: &str| lines.push(l.to_string()));
    lines
}

#[test]
fn bench_world_times_every_stage_and_prints_both_tables() {
    let mut made = None;
    let out = lines(|out| made = Some(bench_world(64, 1, out)));
    let made = made.unwrap();
    fn stages(s: &[(&'static str, f64)]) -> Vec<&'static str> {
        s.iter().map(|(n, _)| *n).collect()
    }
    assert_eq!(
        stages(&made.terrain_stages),
        ["mainland", "lakes", "islands", "relief", "forest", "groves", "joining", "regions"]
    );
    assert_eq!(
        stages(&made.world_stages),
        [
            "nodes",
            "regions",
            "starting sites",
            "land",
            "HQ",
            "trading posts",
            "NPC cities",
            "caravans"
        ]
    );
    assert!(out[0].starts_with("world 64x64, seed 1: "), "{}", out[0]);
    assert!(out.iter().any(|l| l.starts_with("| generateTerrain stage |")));
    assert!(out.iter().any(|l| l.starts_with("| generateWorld stage ")));
    assert!(out.last().unwrap().starts_with(&format!("made: {} nodes, ", made.world.nodes.len())));
}

/// Steps a scene a few ticks and checks the table `bench_sim` prints.
fn steps_a_few_ticks(name: SceneName, scene: Scene) {
    let size = scene.terrain.size;
    let start = scene.world.tick;
    assert!(!scene.world.cities.is_empty(), "the {} scene has its cities", name.name());
    let mut ran = None;
    let out = lines(|out| ran = Some(bench_sim(name, scene, 3, out)));
    let ran = ran.unwrap();
    assert_eq!(ran.totals.len(), 3);
    assert_eq!(ran.phases.len(), TICK_PHASES.len());
    assert!(ran.phases.iter().all(|(_, xs)| xs.len() == 3));
    let head = format!("sim {}, 3 ticks, invariants off, {size}x{size} map, ", name.name());
    assert!(out[0].starts_with(&head), "{}", out[0]);
    // One row per phase, the total, the header and the rule.
    let rows = out.iter().filter(|l| l.starts_with('|')).count();
    assert_eq!(rows, TICK_PHASES.len() + 3);
    assert!(out.iter().any(|l| l.starts_with("| tick (total) |")));
    assert_eq!(start, 0);
}

// bench-ts.test.ts: sim village 10 runs and prints every phase
#[test]
fn the_village_scene_builds_and_steps_a_few_ticks() {
    steps_a_few_ticks(SceneName::Village, village());
}

/// Four villages rather than the bench's 60, which take too long in a debug build.
#[test]
fn the_villages_scene_builds_and_steps_a_few_ticks() {
    let scene = villages(4);
    assert_eq!(scene.world.cities.len(), 4);
    steps_a_few_ticks(SceneName::Villages, scene);
}

#[test]
fn the_hq_scene_builds_and_steps_a_few_ticks() {
    steps_a_few_ticks(SceneName::Hq, hq());
}

/// The large scenes (T134.1) in small: a generated world 1,152 across with six cities added, where
/// the bench fills the full-size one.
fn a_small_large_scene() -> (usize, Scene) {
    let terrain = generate_terrain(1, 1152);
    let world = generate_world(&terrain, 1);
    let before = world.cities.len();
    let scene = fill(Scene { world, terrain, warm_up: 1 }, before + 6);
    assert_eq!(scene.world.cities.len(), before + 6);
    (before, scene)
}

#[test]
fn a_large_scene_fills_the_land_with_sound_cities_and_caravans_on_the_road() {
    let (before, scene) = a_small_large_scene();
    let world = &scene.world;
    for city in &world.cities[before..] {
        assert!(world.residents.iter().any(|r| r.city_id.as_ref() == Some(&city.id)));
        assert!(world.buildings.iter().any(|b| b.id == city.town_hall_id));
    }
    assert_eq!(check_all(world, &scene.terrain), []);
    // The first added city is a trading post, with a caravan between it and the HQ.
    let hall = |id: &str| {
        let city = world.cities.iter().find(|c| c.id == id).unwrap();
        let b = world.buildings.iter().find(|b| b.id == city.town_hall_id).unwrap();
        (b.x as i32, b.y as i32)
    };
    let hq = world.cities.iter().find(|c| c.trade_org == Some(TradeOrgCity::Hq)).unwrap();
    let post = &world.cities[before].id;
    let caravan = world.caravans.iter().find(|c| c.post_id == *post).unwrap();
    let at = world.carriages.iter().find(|k| k.id == caravan.carriage_id).unwrap();
    for end in [hall(&hq.id), hall(post)] {
        assert!(wrap_distance(scene.terrain.size, end, (at.x as i32, at.y as i32)) > 5.0);
    }
    steps_a_few_ticks(SceneName::Large(before + 6), scene);
}

/// More cities than its open Plains hold stand on levelled Forest and Hills, never on each other.
#[test]
fn a_large_scene_levels_land_when_the_open_plains_run_out() {
    let terrain = generate_terrain(1, 1152);
    let world = generate_world(&terrain, 1);
    let before = terrain.tiles.clone();
    let scene = fill(Scene { world, terrain, warm_up: 0 }, 70);
    assert_eq!(scene.world.cities.len(), 70);
    assert!(scene.terrain.tiles != before, "some land was levelled");
    assert_eq!(check_all(&scene.world, &scene.terrain), []);
}

#[test]
fn the_first_player_holds_cities_in_a_large_scene() {
    let (_, scene) = a_small_large_scene();
    let free = |c: &&City| c.realm_id.is_none() && c.trade_org.is_none();
    let npc = scene.world.cities.iter().filter(free).count();
    let mut ran = None;
    let out =
        lines(|out| ran = Some(bench_broadcast(SceneName::Large(6), scene, 1, 2, false, out)));
    // Their starting city and every NPC city: fewer than the 20 a large world gives them.
    assert_eq!(ran.unwrap().holds, 1 + npc);
    assert!(out[0].starts_with("broadcast large-6, 2 ticks, 1 clients, the first holding "));
    assert!(out.iter().any(|l| l.starts_with("| sight ")));
}

#[test]
fn scene_names_read_back() {
    for name in ["village", "villages", "hq", "save", "large-3000"] {
        assert_eq!(SceneName::parse(name).unwrap().name(), name);
    }
    assert!(SceneName::parse("large-").is_none() && SceneName::parse("many").is_none());
}

#[test]
fn the_save_scene_reads_the_newest_save_from_a_copy() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("world.db");
    let conn = open_db(&path, None).unwrap();
    let terrain = generate_terrain(5, 64);
    save_terrain(&conn, 5, &terrain).unwrap();
    let mut world = create_world(&terrain, 5);
    world.tick = 42;
    save_world(&conn, &world).unwrap();
    drop(conn);
    let before = std::fs::read(&path).unwrap();

    let scene = save_from(&path).unwrap();
    assert_eq!(scene.world.tick, 42);
    assert_eq!(scene.terrain.size, 64);
    assert_eq!(std::fs::read(&path).unwrap(), before, "the original is left alone");
    let ran = bench_sim(SceneName::Save, scene, 2, &mut |_| {});
    assert_eq!(ran.totals.len(), 2);
}

/// The generated land played as the live server plays it (T134.10), in small: every Player keeps
/// watching, nothing fails, and every tick is counted.
#[test]
fn the_land_is_played_a_game_day_with_players_watching() {
    let mut ran = None;
    let out = lines(|out| ran = Some(bench_land((1152, 1), 2, 1, out)));
    let days = ran.unwrap();
    assert_eq!(days.len(), 1);
    assert_eq!(days[0].ticks.len(), csp_shared::time::TICKS_PER_GAME_DAY as usize);
    assert!(days[0].npc_cities > 0);
    assert!(out[0].starts_with("land 1152x1152, seed 1, 2 Players, made in "), "{}", out[0]);
    assert!(out.iter().any(|l| l.starts_with("| game day | NPC cities ")), "{out:?}");
    assert!(!out.iter().any(|l| l.starts_with("said ")), "{out:?}");
}
