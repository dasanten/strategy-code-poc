//! ms per tick per phase (ADR 0030; `bench-ts.mts sim`):
//!
//! ```text
//! cargo run --release -p csp-server --bin bench-sim -- <village|villages|hq|save|large-<cities>> [ticks] [warm-up]
//! ```
//!
//! `save` reads the newest save of the database at `DB_PATH`, from a copy. `large-300`, `large-1000`
//! and so on are full-size worlds with that many cities (T134.1). `warm-up`
//! ticks (a game hour for those, else none) are stepped first and not counted.
use std::process::ExitCode;
use std::time::Instant;

use csp_server::bench::{bench_sim, scene, SceneName, DEFAULT_TICKS};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(name) = args.first().and_then(|a| SceneName::parse(a)) else {
        return usage();
    };
    let number = |i: usize| args.get(i).map(|a| a.parse::<usize>()).transpose();
    let (Ok(ticks), Ok(warm_up)) = (number(1), number(2)) else {
        return usage();
    };
    let from = Instant::now();
    let mut scene = match scene(name) {
        Ok(scene) => scene,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    println!("{} cities, built in {:.1} s", scene.world.cities.len(), from.elapsed().as_secs_f64());
    scene.warm_up = warm_up.unwrap_or(scene.warm_up);
    bench_sim(name, scene, ticks.unwrap_or(DEFAULT_TICKS), &mut |line| println!("{line}"));
    ExitCode::SUCCESS
}

fn usage() -> ExitCode {
    eprintln!("usage: bench-sim <{}> [ticks] [warm-up]", SceneName::USAGE);
    ExitCode::from(2)
}
