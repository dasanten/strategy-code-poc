//! A town of the fresh game year that went to rest five ticks after its plan's last pass (#1899):
//! its Food had sunk below its reserve in between, so the next pass would send its six woodcutters
//! to the farms. Rested on a day in which they cut Wood, it held 118 Wood five days on, where every
//! full play held 87, until a resting city woke for its plan's first pass
//! (`resting::wake_for_passes`).

use csp_shared::balance::MAP_SIZE;

use super::rested_meals::year_save;
use crate::resting::shortcut::sample;
use crate::terrain_gen::generate_terrain;

/// The year run's world on its 240th day, the town at rest: seed 2 on half the map, saved at format
/// 157.
const SAVE: &str = "tests/saves/game-year-day-240.v157.world.json.gz";

#[test]
#[ignore = "minutes in the slow profile"]
fn a_town_whose_plan_picks_anew_once_it_rests_fares_as_in_full() {
    let Some(world) = year_save(SAVE) else { return };
    let terrain = generate_terrain(2, MAP_SIZE / 2);
    let sample = sample(&world, &terrain, "city5606", &[1]);
    eprintln!("{sample}");
    assert!(sample.worst.of <= 1.0, "{sample}");
}
