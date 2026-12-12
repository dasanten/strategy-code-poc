//! A trading post of the fresh game year that came out with 26 IronOre more rested than in every
//! full play (#1900). Nothing made them: a town's trader carried them there and sold them. That
//! town, city2020, rested into the first day and woke a day on, its IronOre reserve swinging
//! otherwise, and its plan sent a load it never sent played in full. Its own rest fared as in full.
//! So a city's rest is compared with every other city played in full in both plays
//! (`RestScratch::only`): what they do to it is then the same.

use csp_shared::balance::MAP_SIZE;

use super::rested_meals::read_save;
use crate::resting::shortcut::sample;
use crate::terrain_gen::generate_terrain;

/// The year run's world on its 150th day: seed 2 on half the map, saved at format 157. Later
/// formats that only add fields read it as their own; one that changes its shape does not.
const SAVE: &str = "tests/saves/game-year-day-150.v157.world.json.gz";

#[test]
#[ignore = "about three minutes in the slow profile"]
fn a_trading_post_fares_as_in_full_whatever_traders_resting_towns_send() {
    let Some(world) = read_save(SAVE) else { return };
    let terrain = generate_terrain(2, MAP_SIZE / 2);
    let sample = sample(&world, &terrain, "city884", &[1, 5]);
    eprintln!("{sample}");
    assert!(sample.worst.of <= 1.0, "{sample}");
}
