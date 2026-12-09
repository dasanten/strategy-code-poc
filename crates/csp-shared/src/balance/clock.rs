//! The game clock: how fast the whole world runs (`CONTEXT.md`: Game time, ADR 0049).
//!
//! Everything counted in game time follows `GAME_CLOCK_SPEED`: numbers in game days by themselves
//! (`TICKS_PER_GAME_DAY`), numbers in ticks by `at_normal_speed`. Social and political timers keep
//! their real length: those in game days are `real_days`, those in ticks stand as they are.

balance! {
/// How many times faster the game clock runs than at its normal speed of a game day in 24 real
/// minutes, for the whole world alike (`CONTEXT.md`: Game time; Daniel, 2026-12-09). Four: a game
/// day takes six real minutes. A whole divisor of 60, so a game hour is a whole number of ticks.
pub const GAME_CLOCK_SPEED: f64 = 4.0;

/// How many fine steps a tick plays moving and fighting in (ADR 0049): as many as the clock runs
/// faster, so nobody moves more than a tile or strikes more than once in one, and whatever lies on
/// the way (a gate, a foe, a reach) is met at every tile. The map follows a token over as many
/// tiles between two states (`CONTEXT.md`: Motion on the map).
pub const FINE_STEPS: usize = GAME_CLOCK_SPEED as usize;
}

/// The ticks something counted in game time takes that takes `ticks` at the clock's normal speed.
pub(super) const fn at_normal_speed(ticks: f64) -> f64 {
    ticks / GAME_CLOCK_SPEED
}

/// The game days a social or political timer lasts that lasts `days` at the clock's normal speed:
/// more of them the faster the clock, so its real length stays (`CONTEXT.md`: Game time).
pub(super) const fn real_days(days: f64) -> f64 {
    days * GAME_CLOCK_SPEED
}

/// Checked while compiling.
///
/// Not exported: a check.
const _: () = assert!(GAME_CLOCK_SPEED >= 1.0 && 60.0 % GAME_CLOCK_SPEED == 0.0);
