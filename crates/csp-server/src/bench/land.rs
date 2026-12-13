//! A freshly generated full-size world played as the live server plays it (T134.10, ADR 0049):
//! a few Players have their starting cities and watch them, nothing is put to rest by hand, and
//! every tick runs whole: orders, queues, scripts, the world, Sight, what goes to the Players, the
//! saves and the live game's share of the invariants.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_sim::explored::ExploredTerrain;
use csp_sim::resting::CityRestCounts;
use serde_json::json;

use super::*;
use crate::app::GameView;
use crate::config::LIVE_INVARIANT_SAMPLE_RATE;
use crate::monitoring::LogSink;
use crate::realtime::{Realtime, RealtimeOptions};
use crate::scripts::{game_defaults, sync_default_scripts};
use crate::server::{Game, TickSettings};

/// What the game said at warning level or above, each message counted.
#[derive(Clone, Default)]
struct Said(Arc<Mutex<BTreeMap<String, usize>>>);

impl LogSink for Said {
    fn log(&self, level: tracing::Level, _: serde_json::Value, message: &str) {
        if level <= tracing::Level::WARN {
            *self.0.lock().expect("the log").entry(message.to_owned()).or_default() += 1;
        }
    }
}

/// What a game day of `bench_land` came to.
pub struct LandDay {
    /// The whole ticks, in ms.
    pub ticks: Vec<f64>,
    /// The NPC cities at its end, the Trade Organization's left out.
    pub npc_cities: usize,
    pub rest: CityRestCounts,
    /// How many ticks each way looked for took to find.
    pub waits: Vec<f64>,
}

/// Generates the full-size world of `seed`, gives `players` Players their starting cities, each
/// watching their own, and plays it for `days` game days, a line for each. Last, what the world
/// weighs and what its invariants take, as `bench_sim` says them.
pub fn bench_land(
    (size, seed): (i32, i64),
    players: usize,
    days: usize,
    out: &mut Out<'_>,
) -> Vec<LandDay> {
    let from = Instant::now();
    let resumed = std::env::var_os("BENCH_LAND_FROM")
        .map(|p| save_from(std::path::Path::new(&p)).expect("the checkpoint"));
    let (terrain, mut world) = match resumed {
        Some(scene) => (scene.terrain, scene.world),
        None => {
            let terrain = generate_terrain(seed, size);
            let world = generate_world(&terrain, seed);
            (terrain, world)
        }
    };
    let start = (world.tick / TICKS_PER_GAME_DAY as u64) as usize;
    out(&format!(
        "land {size}x{size}, seed {seed}, {players} Players, made in {:.1} s: {}",
        from.elapsed().as_secs_f64(),
        machine_line()
    ));
    let db = with_accounts(players);
    for user in (1..=players).filter(|_| start == 0) {
        csp_sim::starting_city::found_starting_city(&mut world, &terrain, user as u64, None);
    }
    // The session `Realtime::attach` gives its sockets, or they are closed within a minute.
    db.execute(
        "INSERT INTO sessions (token_hash, user_id, expires_at) VALUES ('', 1, ?1)",
        [i64::MAX],
    )
    .expect("a session");
    sync_default_scripts(&db, game_defaults()).expect("the default scripts");
    csp_sim::cities::update_city_membership(&mut world, terrain.size);
    let explored = ExploredTerrain::new(terrain, &world.nodes);
    explored.map().regions(world.seed);
    let library = Arc::new(Mutex::new(db));
    let said = Said::default();
    let mut game = Game::new(world, explored, said.clone()).with_library(
        Arc::clone(&library),
        game_defaults(),
        None,
    );
    let realtime = Arc::new(Realtime::new(RealtimeOptions {
        db: library,
        origins: crate::config::Origins { allowed: Vec::new(), allow_missing: true },
        limits: crate::config::RealtimeLimits {
            max_payload_bytes: 1 << 20,
            message_burst: 20,
            messages_per_second: 10,
            connections_per_user: 5,
            pending_orders_per_realm: 50,
            compress_over_bytes: 8 * 1024,
        },
        sight_check: None,
        on_error: None,
        now: None,
    }));
    let mut sockets: Vec<_> =
        (1..=players as i64).map(|u| connect(&mut game, &realtime, u)).collect();
    game.realtime = Some(Arc::clone(&realtime));
    assert_eq!(realtime.watched_cities().len(), players, "each Player watches their city");
    let saves = with_accounts(players);
    let settings = TickSettings {
        invariant_sample_rate: std::env::var("BENCH_LAND_SAMPLE")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(LIVE_INVARIANT_SAMPLE_RATE),
        slow_tick_ms: f64::INFINITY,
        save_every_ticks: 30,
    };
    let mut phases: Vec<(TickPhase, Vec<f64>)> =
        TICK_PHASES.iter().map(|&p| (p, Vec::new())).collect();
    // Since when each resident waits for their way.
    let mut waiting: HashMap<String, u64> = HashMap::new();
    let mut all = Vec::with_capacity(days);
    let mut rows = Vec::with_capacity(days);
    let watch = Watch::from_env();
    let mut said_before: BTreeMap<String, usize> = BTreeMap::new();
    for day in 1..=days {
        let on = start + day;
        let mut ticks = Vec::with_capacity(TICKS_PER_GAME_DAY as usize);
        let mut waits = Vec::new();
        for _ in 0..TICKS_PER_GAME_DAY as usize {
            let starving = if watch.checks { starving(&game.world) } else { Vec::new() };
            let health = game.tick(&saves, settings).expect("the tick failed");
            for line in starved(&game.world, starving) {
                out(&format!("day {on} tick {}: starved {line}", game.world.tick));
            }
            ticks.push(health.duration_ms);
            for (p, xs) in &mut phases {
                xs.push(health.phases.get(*p));
            }
            let tick = game.world.tick;
            let mut still = HashMap::new();
            for id in game.walking.waiting_for_a_way() {
                still.insert(id.to_owned(), waiting.remove(id).unwrap_or(tick));
            }
            waits.extend(waiting.values().map(|since| (tick - since) as f64));
            waiting = still;
            for rx in &mut sockets {
                while rx.try_recv().is_ok() {}
            }
        }
        let done = LandDay {
            ticks,
            npc_cities: npc_cities(&game.world),
            rest: CityRestCounts::of(&game.world),
            waits,
        };
        if watch.checks {
            // With the ledger of the tick's defence, as the game checks them.
            let ledgers = csp_sim::invariants::Ledgers {
                soldiers_kept: Some(&game.scratch.soldiers_kept),
                ..Default::default()
            };
            let all = csp_sim::invariants::world_invariants();
            let found = csp_sim::invariants::check_invariants_with(
                &game.world,
                &game.terrain,
                &all,
                &ledgers,
            );
            for v in found {
                out(&format!("day {on} invariant {}: {}", v.invariant, v.message));
            }
            let now = said.0.lock().expect("the log").clone();
            for (message, times) in &now {
                let new = times - said_before.get(message).copied().unwrap_or(0);
                if new > 0 {
                    out(&format!("day {on} said {new} times: {message}"));
                }
            }
            said_before = now;
        }
        if let Some(dir) = &watch.save_dir {
            if on.is_multiple_of(watch.save_every) {
                let path = dir.join(format!("day-{on:03}.db"));
                let conn = open_db(&path, None).expect("a checkpoint");
                crate::saves::save_world(&conn, &game.world).expect("the checkpoint");
            }
        }
        rows.push(row(day, &game.world, &done));
        out(&rows[day - 1].join(" | "));
        all.push(done);
    }
    out("");
    let header = [
        "game day",
        "NPC cities",
        "residents",
        "rest",
        "mean ms",
        "p95 ms",
        "max ms",
        "ways waited for",
        "p95 ticks",
        "max ticks",
    ];
    table(&header, &rows, out);
    out("");
    let rows: Vec<_> = phases
        .iter()
        .map(|(p, xs)| vec![p.name().to_string(), fmt(mean(xs)), fmt(p95(xs)), fmt(most(xs))])
        .collect();
    table(&["phase, all days", "mean ms", "p95 ms", "max ms"], &rows, out);
    out("");
    for (message, times) in said.0.lock().expect("the log").iter() {
        out(&format!("said {times} times: {message}"));
    }
    weigh(&game.world, out);
    checks(&game.world, &game.terrain, out);
    all
}

/// A database with an account for each Player: users 1 to `players`.
fn with_accounts(players: usize) -> rusqlite::Connection {
    let db = open_db(":memory:", None).expect("a database");
    for user in 1..=players {
        let name = format!("player{user}");
        crate::auth::create_admin(&db, Some(&name), Some("not a real one")).expect("an account");
    }
    db
}

/// Connects Player `user` and has them watch their own city.
fn connect(
    game: &mut Game<Said>,
    realtime: &Realtime,
    user: i64,
) -> tokio::sync::mpsc::UnboundedReceiver<crate::realtime::Outgoing> {
    let (socket, rx) = realtime.attach(user);
    let city = game
        .world
        .realms
        .iter()
        .find(|r| r.user_id == user as u64)
        .and_then(|r| game.world.cities.iter().find(|c| c.realm_id.as_ref() == Some(&r.id)))
        .map(|c| c.id.clone())
        .expect("the starting city");
    let explored = Arc::clone(&game.explored);
    let mut g = GameView {
        world: &mut game.world,
        terrain: &game.terrain,
        explored: &mut explored.lock().expect("the explored terrain"),
        orders: &mut game.orders,
        sight: &mut game.sight,
        scratch: &mut game.scratch,
        territory: None,
    };
    let account = json!({ "name": format!("player{user}"), "isAdmin": false });
    realtime.connected(&mut g, socket, &account, user);
    let watch = json!({ "type": "watchCity", "cityId": city }).to_string();
    realtime.message(&mut g, socket, &account, user, &watch);
    rx
}

/// The NPC cities of a world, without the Trade Organization's.
fn npc_cities(world: &WorldState) -> usize {
    world.cities.iter().filter(|c| c.realm_id.is_none() && c.trade_org.is_none()).count()
}

fn row(day: usize, world: &WorldState, of: &LandDay) -> Vec<String> {
    vec![
        day.to_string(),
        of.npc_cities.to_string(),
        world.residents.len().to_string(),
        format!("{} of {}", of.rest.resting, world.cities.len()),
        fmt(mean(&of.ticks)),
        fmt(p95(&of.ticks)),
        fmt(most(&of.ticks)),
        of.waits.len().to_string(),
        fmt(p95(&of.waits)),
        fmt(most(&of.waits)),
    ]
}

/// What `bench_land` watches besides time, from the environment: `BENCH_LAND_CHECKS=1` runs every
/// invariant after each game day (with the defence's ledger), says new warnings by day and names each resident who starves;
/// `BENCH_LAND_SAVE_DIR` saves the world there every `BENCH_LAND_SAVE_EVERY` days (10), as a
/// database `bench-sim save` and `save_from` read.
struct Watch {
    checks: bool,
    save_dir: Option<PathBuf>,
    save_every: usize,
}

impl Watch {
    fn from_env() -> Self {
        let save_dir = std::env::var_os("BENCH_LAND_SAVE_DIR").map(PathBuf::from);
        if let Some(dir) = &save_dir {
            std::fs::create_dir_all(dir).expect("the checkpoint folder");
        }
        Self {
            checks: std::env::var("BENCH_LAND_CHECKS").is_ok_and(|v| v == "1"),
            save_dir,
            save_every: std::env::var("BENCH_LAND_SAVE_EVERY")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(10)
                .max(1),
        }
    }
}

/// The residents who are Down with nothing left of their hunger: who among them is gone after the
/// tick starved.
fn starving(world: &WorldState) -> Vec<(String, String)> {
    world
        .residents
        .iter()
        .filter(|r| r.down_until.is_some() && r.hunger <= 0.0)
        .map(|r| {
            let order = r.order.as_ref().map(|o| format!("{o:?}").chars().take(160).collect::<String>());
            let line = format!(
                "{} ({}) of {} at ({:.0}, {:.0}), owner {:?}, script {:?}, order {:?}, carried {:?}",
                r.id,
                r.name,
                r.city_id.as_deref().unwrap_or("no city"),
                r.x,
                r.y,
                r.owner,
                r.script.as_ref().map(|s| (s.script_id, s.task)),
                order,
                r.carried,
            );
            (r.id.clone(), line)
        })
        .collect()
}

fn starved(world: &WorldState, starving: Vec<(String, String)>) -> Vec<String> {
    if starving.is_empty() {
        return Vec::new();
    }
    let alive: std::collections::HashSet<&str> =
        world.residents.iter().map(|r| r.id.as_str()).collect();
    starving.into_iter().filter(|(id, _)| !alive.contains(id.as_str())).map(|(_, l)| l).collect()
}
