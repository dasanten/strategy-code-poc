//! The long random run (T125.4, ADR 0048): fresh seeds on the generator's world
//! ([`generated_world`]) for about ten minutes. Ignored for time, it runs each night in
//! `pnpm test:ignored` (`scripts/nightly-ignored.mjs`), which puts its seeds and what it found in
//! the nightly report; `pnpm test:random [seed]` runs it alone, and with a seed plays that one.
//!
//! Its seeds come from the clock, one after another. A seed that breaks is a finding, not the end
//! of the run: the first seed of each way of breaking is shrunk to a replay file (for at most
//! [`SHRINK_FOR`]), later ones that break the same way keep only their seed. Once the time is up
//! the test fails if any broke, naming them. What it did is written to a summary file after every
//! seed, so a run killed on a hang still names the seed it hung on.

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use super::replay::out_dir;
use super::shrink::shrunk_report;
use super::world::{generated_world, GENERATED_SIZE};
use super::{random_run, summary, Broken, Failure};
use crate::queries::trade_org::trade_org_hq;

/// How long the run starts fresh seeds, in minutes (`RANDOM_ORDERS_MINUTES` sets another).
const MINUTES: f64 = 10.0;
/// Ticks per seed: on the generated world about 60–100 ms each, so a seed takes 10–15 s.
const TICKS: u64 = 150;
/// How long the shrinking of one failure may take: each try plays the run again for seconds.
const SHRINK_FOR: Duration = Duration::from_secs(120);

/// What the run did, as the nightly report reads it (`scripts/random-orders-report.mjs`).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    world: &'static str,
    size: i32,
    ticks: u64,
    minutes: f64,
    /// The seeds run to the end, in order.
    seeds: Vec<u64>,
    /// The seed running now; once the run is over, `None`. A summary left with one names the seed
    /// a killed run hung on.
    running: Option<u64>,
    failures: Vec<Finding>,
    finished: bool,
}

/// A seed that broke.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Finding {
    seed: u64,
    /// The tick of the world it broke at.
    tick: u64,
    broke: Broken,
    /// The earlier seed of this run that broke the same way, whose replay file is the one to file.
    same_as: Option<u64>,
    /// The shrunk replay file; none for a seed that broke as an earlier one did.
    replay: Option<String>,
    /// The replay's note, as when its shrinking stopped at its time limit.
    note: Option<String>,
    /// The shrunk order list, `tick <t> player <id>: <order>` each.
    orders: Vec<String>,
}

/// Where the summary is written: `RANDOM_ORDERS_SUMMARY` (the nightly script's), else
/// `random-orders/long-run.json` in the target directory.
fn summary_path() -> PathBuf {
    std::env::var_os("RANDOM_ORDERS_SUMMARY")
        .map(PathBuf::from)
        .unwrap_or_else(|| out_dir().join("long-run.json"))
}

fn write(path: &PathBuf, s: &Summary) {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).expect("the summary's directory is writable");
    }
    let text = serde_json::to_string_pretty(s).expect("a summary is data");
    std::fs::write(path, text + "\n").expect("the summary is written");
}

/// The finding of `failure`: shrunk (until `deadline`) unless an earlier finding broke the same
/// way, its report printed.
fn finding(failure: &Failure, earlier: &[Finding], deadline: Option<Instant>) -> Finding {
    let broke = Broken::of(failure);
    let same_as = earlier.iter().find(|e| e.same_as.is_none() && e.broke.is_broken_by(failure));
    let mut f = Finding {
        seed: failure.seed,
        tick: failure.tick,
        broke,
        same_as: same_as.map(|e| e.seed),
        replay: None,
        note: None,
        orders: Vec::new(),
    };
    if let Some(e) = same_as {
        eprintln!("seed {} broke as seed {} did:\n{failure}", failure.seed, e.seed);
        return f;
    }
    let (replay, path, text) =
        shrunk_report(failure, "generated", GENERATED_SIZE, &mut |_| {}, deadline);
    eprintln!("{text}");
    f.replay = Some(path.display().to_string());
    f.note = replay.note;
    f.orders = replay
        .orders
        .iter()
        .map(|o| format!("tick {} player {}: {}", o.tick, o.user_id, o.order))
        .collect();
    f
}

/// The first seed of a run: the clock's milliseconds, so every night's seeds are new.
fn clock_seed() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).expect("after 1970");
    since.as_millis() as u64
}

fn env_number<T: std::str::FromStr>(name: &str) -> Option<T> {
    let text = std::env::var(name).ok()?;
    Some(text.trim().parse().unwrap_or_else(|_| panic!("{name} is a number, not {text:?}")))
}

#[test]
#[ignore = "about ten minutes: nightly in pnpm test:ignored, alone with pnpm test:random"]
fn fresh_seeds_keep_the_invariants() {
    let one: Option<u64> = env_number("RANDOM_ORDERS_SEED");
    let minutes: f64 = env_number("RANDOM_ORDERS_MINUTES").unwrap_or(MINUTES);
    let (world, terrain) = generated_world();
    assert!(trade_org_hq(&world).is_some(), "the generated world has the Trade Org HQ");
    assert!(
        world.cities.iter().any(|c| c.realm_id.is_none() && c.trade_org.is_none()),
        "the generated world has an NPC city"
    );
    assert_eq!(world.realms.len(), 2, "Players 1 and 2 have their starting cities");

    let path = summary_path();
    let until = Instant::now() + Duration::from_secs_f64(minutes * 60.0);
    let mut s = Summary {
        world: "generated",
        size: GENERATED_SIZE,
        ticks: TICKS,
        minutes,
        seeds: Vec::new(),
        running: None,
        failures: Vec::new(),
        finished: false,
    };
    let mut seed = one.unwrap_or_else(clock_seed);
    loop {
        s.running = Some(seed);
        write(&path, &s);
        let started = Instant::now();
        match random_run(&mut world.clone(), terrain.clone(), seed, TICKS) {
            Ok(o) => eprintln!("{} in {:.1?}", summary(&o), started.elapsed()),
            Err(f) => {
                // By hand (one seed) it shrinks as far as it goes.
                let deadline = one.is_none().then(|| Instant::now() + SHRINK_FOR);
                let found = finding(&f, &s.failures, deadline);
                s.failures.push(found);
            }
        }
        s.seeds.push(seed);
        if one.is_some() || Instant::now() >= until {
            break;
        }
        seed += 1;
    }
    s.running = None;
    s.finished = true;
    write(&path, &s);
    eprintln!("seeds {:?}; summary: {}", s.seeds, path.display());

    let broke: Vec<String> = s
        .failures
        .iter()
        .map(|f| match (&f.same_as, &f.replay) {
            (Some(e), _) => format!("seed {} broke as seed {e} did", f.seed),
            (None, r) => format!(
                "seed {} broke {:?}: replay {}",
                f.seed,
                f.broke,
                r.as_deref().unwrap_or("-")
            ),
        })
        .collect();
    assert!(
        broke.is_empty(),
        "{} of {} seeds broke (file each way of breaking as a bug, docs/recipes.md):\n{}",
        broke.len(),
        s.seeds.len(),
        broke.join("\n")
    );
}

/// A seed that breaks as an earlier seed of the night did is not shrunk again: it names that seed.
#[test]
fn a_seed_that_breaks_as_one_before_names_it() {
    use super::{Broke, Given};
    use crate::invariants::InvariantViolation;
    let broke = |message: &str| {
        Broke::Invariants(vec![InvariantViolation {
            invariant: "down-do-nothing".into(),
            message: message.into(),
            entity_ids: vec![],
        }])
    };
    let given = vec![Given { tick: 3, user_id: 1, order: serde_json::json!({}), refused: None }];
    let first = Failure { seed: 7, tick: 9, broke: broke("r1 walks"), given: given.clone() };
    let earlier = vec![Finding {
        seed: 7,
        tick: 9,
        broke: Broken::of(&first),
        same_as: None,
        replay: Some("seed-7.json".into()),
        note: None,
        orders: vec!["tick 3 player 1: {}".into()],
    }];
    let later = Failure { seed: 8, tick: 12, broke: broke("r2 walks"), given };
    let f = finding(&later, &earlier, None);
    assert_eq!((f.seed, f.same_as, f.replay.as_deref()), (8, Some(7), None));
    assert!(f.orders.is_empty());
    let json = serde_json::to_value(&f).expect("data");
    assert_eq!(json["sameAs"], 7, "the nightly report reads it as sameAs: {json}");
}
