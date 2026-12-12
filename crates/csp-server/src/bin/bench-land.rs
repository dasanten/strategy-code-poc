//! A freshly generated full-size world played tick by tick as the live server plays it, with a
//! few Players watching their starting cities (T134.10, ADR 0049):
//!
//! ```text
//! cargo run --release -p csp-server --bin bench-land -- [game days] [Players] [seed]
//! ```
//!
//! A game week and five Players are the default; run it on an idle machine, in release.
//!
//! To look for what goes wrong in a long run (#1892): `BENCH_LAND_CHECKS=1` checks every invariant
//! after each game day, says the game's warnings by day and names each resident who starves;
//! `BENCH_LAND_SAVE_DIR=<folder>` saves the world there every `BENCH_LAND_SAVE_EVERY` days (10);
//! `BENCH_LAND_FROM=<day-NNN.db>` plays on from such a save, its Players as they were; and
//! `BENCH_LAND_SAMPLE=1` checks the game's share of the invariants every tick.
use std::process::ExitCode;

use csp_server::bench::bench_land;
use csp_shared::balance::MAP_SIZE;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, or: usize| args.get(i).map_or(Ok(or), |a| a.parse::<usize>());
    let (Ok(days), Ok(players), Ok(seed)) = (number(0, 7), number(1, 5), number(2, 1)) else {
        eprintln!("usage: bench-land [game days] [Players] [seed]");
        return ExitCode::from(2);
    };
    bench_land((MAP_SIZE, seed as i64), players, days, &mut |line| println!("{line}"));
    ExitCode::SUCCESS
}
