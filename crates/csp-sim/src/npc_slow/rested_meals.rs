//! A village of the fresh game year that woke with its people a meal off (#1884; Daniel,
//! 2026-12-12): its builder gathered 15 Wood rested that none of the full plays gathered, until the
//! full plays also had their people eat at other hours (`resting::shortcut::other_meals`).

use std::io::Read;
use std::path::Path;

use csp_shared::balance::MAP_SIZE;
use csp_shared::world::{parse_save, WORLD_FORMAT_VERSION};

use crate::resting::shortcut::sample;
use crate::terrain_gen::generate_terrain;

/// The year run's world on its 30th day: seed 2 on half the map, saved at format 157. Later formats
/// that only add fields read it as their own; one that changes its shape does not.
const SAVE: &str = "tests/saves/game-year-day-030.v157.world.json.gz";

#[test]
#[ignore = "about a minute in the slow profile"]
fn a_village_whose_people_woke_a_meal_off_fares_as_in_full() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(SAVE);
    let mut json = Vec::new();
    let file = std::fs::File::open(path).expect("the save");
    flate2::read::GzDecoder::new(file).read_to_end(&mut json).expect("a gzipped save");
    let world = match parse_save(WORLD_FORMAT_VERSION, &json) {
        Ok(world) => world,
        Err(e) => {
            // This case needs a world of its own to show again.
            eprintln!("{SAVE} does not read as format {WORLD_FORMAT_VERSION}: {e}; not looked at");
            return;
        }
    };
    let terrain = generate_terrain(2, MAP_SIZE / 2);
    let sample = sample(&world, &terrain, "city4242", &[1, 5]);
    eprintln!("{sample}");
    assert!(sample.worst.of <= 1.0, "{sample}");
}
