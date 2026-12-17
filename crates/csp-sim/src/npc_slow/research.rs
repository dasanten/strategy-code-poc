//! NPC cities research (`docs/context/research.md`: NPC cities research; T135.9), its slow runs: a
//! village left alone with forest, stone and iron ore in reach researches Mining, Smelting and
//! Smithing, and never while its Food runs short; and a game season of a village and a town, the
//! topics each knows and its Food before and after. `--nocapture` shows the numbers.

use csp_shared::balance::{NpcCitySize, NPC_TOWN, NPC_VILLAGE};
use csp_shared::terrain::TerrainMap;
use csp_shared::time::{GAME_DAYS_PER_YEAR, TICKS_PER_GAME_DAY};
use csp_shared::world::{ResourceKind, Topic, WorldState};

use super::add_node;
use crate::invariants::check_all;
use crate::npc_behaviour::npc_home;
use crate::npc_cities::found_npc_city;
use crate::npc_plan::food_short;
use crate::npc_test_world::{plains, Runner};
use crate::queries::city::{city_residents, stored_food};
use crate::random::Mulberry32;
use crate::research::knowledge::known_topics;
use crate::research::knows;
use crate::world::create_world;
use crate::world_index::city_by_id;

/// A game season: a quarter of a game year.
const SEASON_DAYS: usize = (GAME_DAYS_PER_YEAR / 4.0) as usize;

/// A city of `size` alone on a Plains map, with a forest, a stone and an iron ore node 50 tiles out.
fn city_with_nodes(size: &NpcCitySize) -> (WorldState, TerrainMap, String) {
    let mut terrain = plains(240);
    let mut world = create_world(&terrain, 1);
    let mut m = Mulberry32::new(5.0);
    let city = found_npc_city(&mut world, &terrain, size, 60, 60, &mut || m.next(), None);
    let home = npc_home(&world, &city).expect("a home").clone();
    let (hx, hy) = (home.x, home.y);
    add_node(&mut world, &mut terrain, ResourceKind::Forest, hx + 50.0, hy);
    add_node(&mut world, &mut terrain, ResourceKind::Stone, hx, hy + 50.0);
    add_node(&mut world, &mut terrain, ResourceKind::IronOre, hx + 50.0, hy + 50.0);
    (world, terrain, city)
}

/// The scholars' work put in so far, over all its topics: what it knows and its progress.
fn research_done(world: &WorldState, city: &str) -> f64 {
    let Some(r) = world.research.get(city) else { return 0.0 };
    let known: f64 = r.known.keys().map(|&t| crate::research::level_cost(t, 1).0).sum();
    known + r.progress.values().map(|p| p.work).sum::<f64>()
}

/// What a run of a city came to.
struct Run {
    /// The game day each topic was first known, in the order learned.
    learned: Vec<(Topic, usize)>,
    /// Ticks it researched in although its Food ran short at the tick before.
    researched_short: usize,
    food_before: f64,
    food_after: f64,
    residents_before: usize,
    residents_after: usize,
    days: usize,
}

/// Runs the city for up to `days` game days, or until `done`, checking the invariants every day.
fn run(
    world: &mut WorldState,
    terrain: &TerrainMap,
    city: &str,
    days: usize,
    done: &dyn Fn(&WorldState) -> bool,
) -> Run {
    let c = city_by_id(world, city).expect("the city").clone();
    let mut out = Run {
        learned: Vec::new(),
        researched_short: 0,
        food_before: stored_food(world, &c),
        food_after: 0.0,
        residents_before: city_residents(world, city).len(),
        residents_after: 0,
        days: 0,
    };
    let mut runner = Runner::new(terrain);
    let mut short = food_short(world, &c);
    for day in 0..days {
        if done(world) {
            break;
        }
        for _ in 0..TICKS_PER_GAME_DAY as usize {
            let before = research_done(world, city);
            runner.step(world, terrain);
            if short && research_done(world, city) > before + 1e-9 {
                out.researched_short += 1;
            }
            let c = city_by_id(world, city).expect("the city");
            short = food_short(world, c);
            for (t, _) in known_topics(world, city) {
                if !out.learned.iter().any(|(k, _)| *k == t) {
                    out.learned.push((t, day + 1));
                }
            }
        }
        assert_eq!(check_all(world, terrain), []);
        out.days = day + 1;
    }
    let c = city_by_id(world, city).expect("the city");
    out.food_after = stored_food(world, c);
    out.residents_after = city_residents(world, city).len();
    out
}

fn report(name: &str, r: &Run) -> String {
    let learned: Vec<String> =
        r.learned.iter().map(|(t, d)| format!("{} (day {d})", t.spec().label)).collect();
    format!(
        "{name}: {} days, residents {} -> {}, Food held {:.0} -> {:.0}, {} topics known: {}\n",
        r.days,
        r.residents_before,
        r.residents_after,
        r.food_before,
        r.food_after,
        r.learned.len(),
        learned.join(", ")
    )
}

#[test]
#[ignore = "45 s alone"]
fn a_village_left_alone_researches_mining_smelting_and_smithing() {
    let (mut world, terrain, city) = city_with_nodes(&NPC_VILLAGE);
    let smithing = |w: &WorldState| knows(w, &city, Topic::Smithing);
    let r = run(&mut world, &terrain, &city, 250, &smithing);
    eprint!("{}", report("village", &r));
    assert!(smithing(&world), "{}", report("village", &r));
    let order: Vec<Topic> = r.learned.iter().map(|(t, _)| *t).collect();
    assert_eq!(&order[..3], [Topic::Mining, Topic::Smelting, Topic::Smithing]);
    assert_eq!(r.researched_short, 0);
}

#[test]
#[ignore = "57 s alone"]
fn a_season_of_research_by_city_size() {
    let mut text = String::new();
    for (name, size) in [("village", &NPC_VILLAGE), ("town", &NPC_TOWN)] {
        let (mut world, terrain, city) = city_with_nodes(size);
        let r = run(&mut world, &terrain, &city, SEASON_DAYS, &|_| false);
        assert_eq!(r.researched_short, 0);
        text += &report(name, &r);
    }
    eprint!("{text}");
}
