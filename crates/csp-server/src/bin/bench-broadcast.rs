//! ms per tick of the Broadcast phase with Players connected, one of them remembering every
//! building (T99.7):
//!
//! ```text
//! cargo run --release -p csp-server --bin bench-broadcast -- <village|villages|hq|save|large-<cities>> [clients] [ticks] [warm-up]
//! ```
//!
//! `save` reads the newest save of the database at `DB_PATH`, from a copy. `large-300`, `large-1000`
//! and so on are full-size worlds with that many cities (T134.1). `warm-up` ticks (a game hour for
//! those, else none) are stepped first and not counted. With `BENCH_DUMP` set to a
//! folder, the first Player's messages are written there, one file each.
use std::process::ExitCode;

use csp_server::bench::{bench_broadcast, scene, SceneName};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(name) = args.first().and_then(|a| SceneName::parse(a)) else {
        return usage();
    };
    let number = |i: usize| args.get(i).map(|a| a.parse::<usize>()).transpose();
    let (Ok(clients), Ok(ticks), Ok(warm_up)) = (number(1), number(2), number(3)) else {
        return usage();
    };
    let mut scene = match scene(name) {
        Ok(scene) => scene,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    scene.warm_up = warm_up.unwrap_or(scene.warm_up);
    let (clients, ticks) = (clients.unwrap_or(1), ticks.unwrap_or(100));
    bench_broadcast(name, scene, clients, ticks, &mut |line| println!("{line}"));
    ExitCode::SUCCESS
}

fn usage() -> ExitCode {
    eprintln!("usage: bench-broadcast <{}> [clients] [ticks] [warm-up]", SceneName::USAGE);
    ExitCode::from(2)
}
