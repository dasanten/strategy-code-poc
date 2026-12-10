//! The benchmarks (ADR 0030): `bench-world` (world generation by stage) and `bench-sim` (ms per
//! tick per phase), T84.7. Results go under `## Measurements` in `docs/proposals/rust-rewrite.md`.
//!
//! `bench-broadcast` (T99.7, no twin) times the Broadcast phase with Players connected, one of
//! them remembering every building; its results go under ADR 0034's Measurements.
//!
//! The `large-<cities>` scenes (T134.1) are worlds many times the live one; their results go under
//! ADR 0049's Measurements.

mod large;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use csp_shared::balance::{MAP_SIZE, NPC_VILLAGE};
use csp_shared::terrain::{tile_index, Terrain, TerrainMap};
use csp_shared::world::{ResourceKind, ResourceNode, WorldState};
use csp_sim::caravans::place_caravans;
use csp_sim::land_sites::{
    place_npc_cities_on, place_trade_org_hq_on, place_trading_posts_on, starting_site_middles,
    LandSites,
};
use csp_sim::regions::Regions;
use csp_sim::sight::InvariantViolation;
use csp_sim::starting_sites::place_starting_sites_on;
use csp_sim::terrain_gen::{generate_terrain, generate_terrain_timed};
use csp_sim::tick::{
    run_tick, Scratch, ScriptErrorWhere, TickHealth, TickOptions, TickPhase, TickReporter,
    TICK_PHASES,
};
use csp_sim::trade_org::found_trade_org_hq;
use csp_sim::traders::place_traders;
use csp_sim::walking::Walking;
use csp_sim::world::{create_world, generate_world};

use crate::db::open_db;
use crate::saves::{gzip, load_or_create_world};

pub use large::{fill, large, LARGE_WARM_UP};

/// Where a benchmark's lines go: stdout in the binaries, a `Vec` in the tests.
pub type Out<'a> = dyn FnMut(&str) + 'a;

/// The machine and the day, for the line above every table (`machineLine`).
pub fn machine_line() -> String {
    let mut sys = sysinfo::System::new();
    sys.refresh_cpu_list(sysinfo::CpuRefreshKind::nothing());
    sys.refresh_memory();
    let cpu = sys.cpus().first().map(|c| c.brand().trim().to_string()).filter(|b| !b.is_empty());
    let threads = std::thread::available_parallelism().map_or(0, |n| n.get());
    let gib = (sys.total_memory() as f64 / 2f64.powi(30)).round();
    let build = if cfg!(debug_assertions) { "debug" } else { "release" };
    format!(
        "{}, {}, {threads} threads, {gib} GiB, rust {build}",
        today(),
        cpu.as_deref().unwrap_or("unknown CPU"),
    )
}

/// Today as `YYYY-MM-DD` (UTC, as `toISOString`).
fn today() -> String {
    let days = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400);
    let (y, m, d) = civil_from_days(days as i64);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The calendar date of a day number since 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// A Markdown table, the first column left-aligned and the rest right-aligned (`table`).
pub fn table(header: &[&str], rows: &[Vec<String>], out: &mut Out<'_>) {
    let widths: Vec<usize> = header
        .iter()
        .enumerate()
        .map(|(i, h)| rows.iter().map(|r| r[i].chars().count()).fold(h.chars().count(), usize::max))
        .collect();
    let line = |cells: &[&str]| {
        let padded: Vec<String> = cells
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let pad = " ".repeat(widths[i].saturating_sub(c.chars().count()));
                if i == 0 {
                    format!("{c}{pad}")
                } else {
                    format!("{pad}{c}")
                }
            })
            .collect();
        format!("| {} |", padded.join(" | "))
    };
    out(&line(header));
    let rule: Vec<String> = widths
        .iter()
        .enumerate()
        .map(|(i, w)| {
            if i == 0 {
                format!(":{}", "-".repeat(w + 1))
            } else {
                format!("{}:", "-".repeat(w + 1))
            }
        })
        .collect();
    out(&format!("|{}|", rule.join("|")));
    for r in rows {
        let cells: Vec<&str> = r.iter().map(String::as_str).collect();
        out(&line(&cells));
    }
}

/// A time in ms as the tables print it (`fmt`): whole from 100, two places from 1, else three.
pub fn fmt(ms: f64) -> String {
    if ms >= 100.0 {
        format!("{ms:.0}")
    } else if ms >= 1.0 {
        format!("{ms:.2}")
    } else {
        format!("{ms:.3}")
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

// ---------------------------------------------------------------------------------------- world

/// What `bench_world` made, for its tests.
pub struct WorldBench {
    pub terrain_stages: Vec<(&'static str, f64)>,
    pub world_stages: Vec<(&'static str, f64)>,
    pub world: WorldState,
}

/// Times `generate_terrain` and `generate_world` by stage and prints both tables (`benchWorld`).
pub fn bench_world(size: i32, seed: i64, out: &mut Out<'_>) -> WorldBench {
    let mut terrain_stages = Vec::new();
    let mut world_stages = Vec::new();
    out(&format!("world {size}x{size}, seed {seed}: {}", machine_line()));
    let t0 = Instant::now();
    let terrain = generate_terrain_timed(seed, size, &mut |stage, took| {
        terrain_stages.push((stage, ms(took)))
    });
    let terrain_ms = ms(t0.elapsed());
    // `generateWorld`'s stages, each timed as `generateWorld`'s `time` does.
    let mut time = |stage: &'static str, run: &mut dyn FnMut()| {
        let t = Instant::now();
        run();
        world_stages.push((stage, ms(t.elapsed())));
    };
    let mut world = create_world(&terrain, 0);
    time("nodes", &mut || world = create_world(&terrain, seed));
    // Worked out once for the starting sites and the land, as `generate_world` does.
    let mut regions = None;
    time("regions", &mut || regions = Some(Regions::of(seed, &terrain)));
    time("starting sites", &mut || {
        place_starting_sites_on(&mut world, &terrain, regions.as_ref().expect("the regions"));
    });
    let mut land = None;
    time("land", &mut || {
        let regions = regions.take().expect("the regions");
        land = Some(LandSites::new(regions, starting_site_middles(&world)));
    });
    let land = land.expect("the land");
    time("HQ", &mut || drop(place_trade_org_hq_on(&mut world, &terrain, &land)));
    time("trading posts", &mut || drop(place_trading_posts_on(&mut world, &terrain, &land)));
    time("NPC cities", &mut || drop(place_npc_cities_on(&mut world, &terrain, &land)));
    time("caravans", &mut || {
        place_caravans(&mut world);
        place_traders(&mut world, terrain.size);
    });
    let world_ms = world_stages.iter().map(|(_, ms)| ms).sum();
    let rows = |stages: &[(&str, f64)], total: f64| -> Vec<Vec<String>> {
        let mut rows: Vec<Vec<String>> = stages
            .iter()
            .map(|(s, ms)| vec![s.to_string(), fmt(*ms), format!("{:.1}%", ms / total * 100.0)])
            .collect();
        rows.push(vec!["total".into(), fmt(total), "100.0%".into()]);
        rows
    };
    out("");
    table(&["generateTerrain stage", "ms", "share"], &rows(&terrain_stages, terrain_ms), out);
    out("");
    table(&["generateWorld stage", "ms", "share"], &rows(&world_stages, world_ms), out);
    out("");
    out(&format!(
        "made: {} nodes, {} cities, {} residents, {} caravans, {} traders",
        world.nodes.len(),
        world.cities.len(),
        world.residents.len(),
        world.caravans.len(),
        world.traders.len()
    ));
    WorldBench { terrain_stages, world_stages, world }
}

// ----------------------------------------------------------------------------------------- sim

/// A world to step and its terrain.
pub struct Scene {
    pub world: WorldState,
    pub terrain: TerrainMap,
    /// Ticks to step before anything is counted.
    pub warm_up: usize,
}

/// The scenes `bench-sim` steps (`SCENES`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneName {
    Village,
    Villages,
    Hq,
    Save,
    /// A full-size world with this many cities (T134.1).
    Large(usize),
    /// The same with every city at rest that is left alone (T134.8).
    Resting(usize),
}

impl SceneName {
    /// The scenes as a usage line names them.
    pub const USAGE: &'static str = "village|villages|hq|save|large-<cities>|resting-<cities>";

    pub fn name(self) -> String {
        match self {
            SceneName::Village => "village".into(),
            SceneName::Villages => "villages".into(),
            SceneName::Hq => "hq".into(),
            SceneName::Save => "save".into(),
            SceneName::Large(cities) => format!("large-{cities}"),
            SceneName::Resting(cities) => format!("resting-{cities}"),
        }
    }

    pub fn parse(name: &str) -> Option<SceneName> {
        match name {
            "village" => Some(SceneName::Village),
            "villages" => Some(SceneName::Villages),
            "hq" => Some(SceneName::Hq),
            "save" => Some(SceneName::Save),
            _ => {
                let (kind, cities) = name.split_once('-')?;
                let cities = cities.parse().ok()?;
                match kind {
                    "large" => Some(SceneName::Large(cities)),
                    "resting" => Some(SceneName::Resting(cities)),
                    _ => None,
                }
            }
        }
    }
}

/// Ticks `bench-sim` steps unless told otherwise (`DEFAULT_TICKS`).
pub const DEFAULT_TICKS: usize = 600;

fn plains(size: i32) -> TerrainMap {
    TerrainMap { size, tiles: vec![Terrain::Plains as u8; (size * size) as usize] }
}

/// Founds an NPC city of `kind` with its top-left corner at (x, y) (`foundNpcCity`).
fn found_npc_city(
    world: &mut WorldState,
    terrain: &TerrainMap,
    kind: csp_shared::balance::NpcCitySize,
    x: i32,
    y: i32,
    rand: &mut dyn FnMut() -> f64,
) {
    csp_sim::npc_cities::found_npc_city(world, terrain, &kind, x, y, rand, None);
}

fn mulberry(seed: u32) -> impl FnMut() -> f64 {
    let mut rng = csp_sim::random::Mulberry32::new(f64::from(seed));
    move || rng.next()
}

fn node(id: &str, kind: ResourceKind, x: i32, y: i32) -> ResourceNode {
    ResourceNode {
        id: id.into(),
        kind,
        x: f64::from(x),
        y: f64::from(y),
        richness: Default::default(),
        stock: None,
    }
}

/// `village()` of `npc-growth.fixture.ts`: one village on a Plains map with a forest east of it.
pub fn village() -> Scene {
    let mut terrain = plains(200);
    let mut world = create_world(&terrain, 1);
    found_npc_city(&mut world, &terrain, NPC_VILLAGE, 20, 20, &mut mulberry(7));
    world.nodes.push(node("forest", ResourceKind::Forest, 34 + 40, 34));
    terrain.tiles[tile_index(terrain.size, 34 + 40, 34)] = Terrain::Forest as u8;
    Scene { world, terrain, warm_up: 0 }
}

/// `villages(n)` of `npc-plan.test.ts`: `n` villages in a grid on a Plains map.
pub fn villages(n: usize) -> Scene {
    let side = (n as f64).sqrt().ceil() as i32;
    let step = NPC_VILLAGE.size as i32 + 20;
    let terrain = plains(side * step + 40);
    let mut world = create_world(&terrain, 1);
    let mut rand = mulberry(11);
    for i in 0..n as i32 {
        let (x, y) = (20 + (i % side) * step, 20 + (i / side) * step);
        found_npc_city(&mut world, &terrain, NPC_VILLAGE, x, y, &mut rand);
    }
    Scene { world, terrain, warm_up: 0 }
}

/// `hq()` of `trade-org.test.ts`: the Trade Org HQ alone on a Plains map 640 across, four nodes.
pub fn hq() -> Scene {
    let mid = 320;
    let mut terrain = plains(640);
    let nodes = [
        (ResourceKind::Forest, mid + 80, mid),
        (ResourceKind::Stone, mid + 80, mid + 12),
        (ResourceKind::IronOre, mid + 88, mid - 12),
        (ResourceKind::GoldOre, mid + 96, mid),
    ];
    for (kind, x, y) in nodes {
        let t = if kind == ResourceKind::Forest { Terrain::Forest } else { Terrain::Hills };
        terrain.tiles[tile_index(terrain.size, x, y)] = t as u8;
    }
    let mut world = create_world(&terrain, 1);
    world.nodes =
        nodes.iter().enumerate().map(|(i, &(k, x, y))| node(&format!("n{i}"), k, x, y)).collect();
    found_trade_org_hq(&mut world, &terrain, mid, mid, &mut mulberry(7));
    Scene { world, terrain, warm_up: 0 }
}

/// The newest save of the database at `source`, read from a copy so the original is left alone.
pub fn save_from(source: &Path) -> Result<Scene, String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let copy = dir.path().join("world.db");
    for suffix in ["", "-wal", "-shm"] {
        let from = PathBuf::from(format!("{}{suffix}", source.display()));
        if from.exists() {
            let to = PathBuf::from(format!("{}{suffix}", copy.display()));
            std::fs::copy(&from, &to).map_err(|e| format!("{}: {e}", from.display()))?;
        }
    }
    let conn = open_db(&copy, None).map_err(|e| e.to_string())?;
    let (world, terrain) =
        load_or_create_world(&conn, |seed| generate_terrain(seed, MAP_SIZE), generate_world, 1)
            .map_err(|e| e.to_string())?;
    Ok(Scene { world, terrain, warm_up: 0 })
}

/// The newest save of the database at `DB_PATH` (`save`).
fn save() -> Result<Scene, String> {
    let source = std::env::var_os("DB_PATH")
        .ok_or("sim save needs DB_PATH, the database to read the newest save from")?;
    save_from(Path::new(&source))
}

/// The scene by name.
pub fn scene(name: SceneName) -> Result<Scene, String> {
    Ok(match name {
        SceneName::Village => village(),
        SceneName::Villages => villages(60),
        SceneName::Hq => hq(),
        SceneName::Save => save()?,
        SceneName::Large(cities) | SceneName::Resting(cities) => large(cities),
    })
}

/// A reporter that ignores what it is told and stops at errors (`quiet`).
struct Quiet;

impl TickReporter for Quiet {
    fn invariant_violations(&mut self, _world: &WorldState, _violations: &[InvariantViolation]) {}
    fn tick_health(&mut self, _world: &WorldState, _health: &TickHealth) {}
    fn tick_error(&mut self, _world: &WorldState, error: &str) {
        panic!("{error}")
    }
    fn script_error(&mut self, _world: &WorldState, error: &str, _at: &ScriptErrorWhere) {
        panic!("{error}")
    }
}

/// The `p` percentile of sorted values (`percentile`).
pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let i = ((p * sorted.len() as f64).ceil() as usize).saturating_sub(1);
    sorted[i.min(sorted.len() - 1)]
}

fn mean(xs: &[f64]) -> f64 {
    xs.iter().sum::<f64>() / (xs.len().max(1) as f64)
}

fn p95(xs: &[f64]) -> f64 {
    let mut sorted = xs.to_vec();
    sorted.sort_by(f64::total_cmp);
    percentile(&sorted, 0.95)
}

fn most(xs: &[f64]) -> f64 {
    xs.iter().copied().fold(0.0, f64::max)
}

/// What `bench_sim` measured: each phase's ms, the tick's ms and the residents, tick by tick.
pub struct SimBench {
    pub phases: Vec<(TickPhase, Vec<f64>)>,
    pub totals: Vec<f64>,
    pub residents: Vec<f64>,
}

/// Steps the scene through `run_tick` with the invariants off and prints the mean and p95 of every
/// phase, the residents, and ms per tick per resident (`benchSim`). As in the TypeScript, only
/// walking is wired: no Player's orders, queues or scripts, so the NPC cities' residents' scripts
/// are what runs; the phases that belong to the server loop (`finish`) are not run and print 0.
/// Last, what the world weighs (what is in it, its memory and a save of it) and what its
/// invariants take.
pub fn bench_sim(name: SceneName, scene: Scene, ticks: usize, out: &mut Out<'_>) -> SimBench {
    let Scene { mut world, terrain, warm_up } = scene;
    // A world the server loads has every building in its city.
    csp_sim::cities::update_city_membership(&mut world, terrain.size);
    let mut scratch = Scratch::default();
    to_rest(name, &mut world, &terrain, &mut scratch, out);
    let mut reporter = Quiet;
    let mut phases: Vec<(TickPhase, Vec<f64>)> =
        TICK_PHASES.iter().map(|&p| (p, Vec::with_capacity(ticks))).collect();
    let mut totals = Vec::with_capacity(ticks);
    let mut residents = Vec::with_capacity(ticks);
    let start_residents = world.residents.len();
    let terrain = Arc::new(terrain);
    let mut walking = Walking::new(Arc::clone(&terrain));
    for i in 0..warm_up + ticks {
        let mut opts = TickOptions::new(&mut reporter, 0.0, f64::INFINITY);
        opts.walking = Some(&mut walking);
        let Some(health) = run_tick(&mut world, &terrain, &mut scratch, opts) else {
            panic!("tick {i} failed");
        };
        if i < warm_up {
            continue;
        }
        for (p, xs) in &mut phases {
            xs.push(health.phases.get(*p));
        }
        totals.push(health.duration_ms);
        residents.push(health.residents as f64);
    }
    out(&format!(
        "sim {}, {ticks} ticks, invariants off, {}x{} map, {start_residents} residents at the start: {}",
        name.name(),
        terrain.size,
        terrain.size,
        machine_line()
    ));
    out("");
    let mut rows: Vec<Vec<String>> = phases
        .iter()
        .map(|(p, xs)| vec![p.name().to_string(), fmt(mean(xs)), fmt(p95(xs)), fmt(most(xs))])
        .collect();
    rows.push(vec![
        "tick (total)".into(),
        fmt(mean(&totals)),
        fmt(p95(&totals)),
        fmt(most(&totals)),
    ]);
    table(&["phase", "mean ms", "p95 ms", "max ms"], &rows, out);
    let mean_residents = mean(&residents);
    let per = if mean_residents == 0.0 { 1.0 } else { mean_residents };
    out("");
    out(&format!(
        "residents: {mean_residents:.0} on average ({start_residents} to {}); ms per tick per resident: {} mean, {} p95",
        world.residents.len(),
        fmt(mean(&totals) / per),
        fmt(p95(&totals) / per),
    ));
    out("(npc, walking, rest and lastSeen are parts of world; phases the server loop owns print 0.)");
    not_counted(warm_up, out);
    stirred(name, &world, &scratch, warm_up + ticks, out);
    out("");
    weigh(&world, out);
    out("");
    checks(&world, &terrain, out);
    SimBench { phases, totals, residents }
}

/// In a resting scene, sends every city left alone to rest and says how many that were.
fn to_rest(
    name: SceneName,
    world: &mut WorldState,
    terrain: &TerrainMap,
    scratch: &mut Scratch,
    out: &mut Out<'_>,
) {
    if matches!(name, SceneName::Resting(_)) {
        let resting = csp_sim::resting::rest_left_alone(world, terrain, scratch);
        out(&format!("{resting} of {} cities rest", world.cities.len()));
    }
}

/// In a resting scene, says what the cities do by now, and how often one woke over the `ticks`
/// stepped and why.
fn stirred(
    name: SceneName,
    world: &WorldState,
    scratch: &Scratch,
    ticks: usize,
    out: &mut Out<'_>,
) {
    if !matches!(name, SceneName::Resting(_)) {
        return;
    }
    let now = csp_sim::resting::CityRestCounts::of(world);
    let woke = &scratch.rest.wakes;
    out(&format!(
        "{} of {} cities rest after {ticks} ticks, {} have a day measured, {} are awake; \n         one woke {} times for a traveller, {} for a change, {} as its day held no longer",
        now.resting,
        world.cities.len(),
        now.measuring,
        now.awake,
        woke.traveller,
        woke.changed,
        woke.day_over,
    ));
}

/// Says how many ticks the scene stepped before the counted ones, if any.
fn not_counted(warm_up: usize, out: &mut Out<'_>) {
    if warm_up > 0 {
        out(&format!("({warm_up} ticks before these were not counted.)"));
    }
}

/// The process's memory, in bytes.
fn process_memory() -> u64 {
    let Ok(pid) = sysinfo::get_current_pid() else { return 0 };
    let mut sys = sysinfo::System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
    sys.process(pid).map_or(0, |p| p.memory())
}

/// What a world weighs, printed in two lines: what is in it, its memory (what the process grows by
/// for a copy of it), and a save of it, whose JSON is made on the tick and gzipped off it.
fn weigh(world: &WorldState, out: &mut Out<'_>) {
    let mib = |bytes: f64| format!("{:.1} MiB", bytes / 2f64.powi(20));
    let before = process_memory();
    let copy = world.clone();
    let with_copy = process_memory();
    drop(copy);
    out(&format!(
        "world: {} cities, {} buildings, {} residents, {} horses, {} caravans, {} traders; \
         {} of memory, the whole process {}",
        world.cities.len(),
        world.buildings.len(),
        world.residents.len(),
        world.horses.len(),
        world.caravans.len(),
        world.traders.len(),
        mib(with_copy.saturating_sub(before) as f64),
        mib(before as f64),
    ));
    let from = Instant::now();
    let json = serde_json::to_vec(world).expect("a world turns into JSON");
    let to_json = ms(from.elapsed());
    let from = Instant::now();
    let gzipped = gzip(&json).expect("gzip into memory");
    let to_gzip = ms(from.elapsed());
    out(&format!(
        "save: JSON {} ms on the tick, {}; gzip {} ms off it, {}",
        fmt(to_json),
        mib(json.len() as f64),
        fmt(to_gzip),
        mib(gzipped.len() as f64),
    ));
}

/// How many of the slowest invariants `checks` names.
const SLOWEST: usize = 12;

/// What each invariant takes on the world as it is, and the slowest tick's share of them at the
/// rate the live game checks at.
fn checks(world: &WorldState, terrain: &TerrainMap, out: &mut Out<'_>) {
    use csp_sim::invariants::{invariants_for_tick, world_invariants};
    let all = world_invariants();
    let mut took: Vec<(&str, f64)> = Vec::with_capacity(all.len());
    for inv in &all {
        // Once before, for the lookups a game under way has ready. The scene is put together, not
        // played, so what they find is not told.
        inv.check(world, terrain);
        let from = Instant::now();
        inv.check(world, terrain);
        took.push((inv.name, ms(from.elapsed())));
    }
    let of = |name: &str| took.iter().find(|(n, _)| *n == name).map_or(0.0, |(_, t)| *t);
    let rate = crate::config::LIVE_INVARIANT_SAMPLE_RATE;
    let shares = (0..(1.0 / rate).round() as u64)
        .map(|tick| invariants_for_tick(tick, rate, &all).iter().map(|i| of(i.name)).sum::<f64>());
    out(&format!(
        "invariants: all {} {} ms; of the live game's ticks, each checking a share, the slowest {} ms",
        all.len(),
        fmt(took.iter().map(|(_, t)| t).sum()),
        fmt(shares.fold(0.0, f64::max)),
    ));
    took.sort_by(|a, b| b.1.total_cmp(&a.1));
    let slowest: Vec<String> =
        took.iter().take(SLOWEST).map(|(name, t)| format!("{name} {}", fmt(*t))).collect();
    out(&format!("the slowest, in ms: {}", slowest.join(", ")));
}

// ----------------------------------------------------------------------------------- broadcast

/// How many cities the first Player holds in a large scene (T134.1).
const LARGE_HOLDS: usize = 20;

/// The parts of the tick `bench_broadcast` prints: what is done for the Players.
const PLAYER_PHASES: [TickPhase; 4] =
    [TickPhase::LastSeen, TickPhase::Territory, TickPhase::Sight, TickPhase::Broadcast];

/// What `bench_broadcast` measured: the Broadcast phase's ms, tick by tick.
pub struct BroadcastBench {
    pub broadcast: Vec<f64>,
    /// How many cities the first Player holds.
    pub holds: usize,
    /// How many things the first Player remembers.
    pub remembered: usize,
}

/// A Player's realm on the scene for each of `clients` Players (users 1 to `clients`), and the
/// first Player remembering every building and city of the world as it stands, as if they had
/// been everywhere. Returns how many things they remember.
fn players_on(world: &mut WorldState, terrain: &TerrainMap, clients: usize) -> usize {
    use csp_shared::world::Remembered;
    for user in 1..=clients as u64 {
        csp_sim::starting_city::found_starting_city(world, terrain, user, None);
    }
    let seen = |mut v: serde_json::Value, is: &str| {
        let o = v.as_object_mut().expect("an object");
        o.insert("is".into(), is.into());
        o.insert("seenAt".into(), 0.into());
        serde_json::from_value::<Remembered>(v).expect("remembered")
    };
    let mut memory: Vec<Remembered> = world
        .buildings
        .iter()
        .map(|b| seen(serde_json::to_value(b).expect("a building"), "building"))
        .collect();
    memory.extend(
        world.cities.iter().map(|c| seen(serde_json::to_value(c).expect("a city"), "city")),
    );
    let remembered = memory.len();
    world.last_seen.insert(1, memory);
    remembered
}

/// The first Player takes over the NPC cities nearest to their starting city until they hold
/// `count`. Returns how many they hold.
fn hold_cities(world: &mut WorldState, size: i32, count: usize) -> usize {
    use csp_sim::queries::city::town_hall_of;
    let realm = world.realms[0].id.clone();
    let held = |world: &WorldState| {
        world.cities.iter().filter(|c| c.realm_id.as_ref() == Some(&realm)).count()
    };
    let hall = |c: &csp_shared::world::City| {
        town_hall_of(world, c).map(|h| (h.x as i32, h.y as i32)).expect("a town hall")
    };
    let home = world.cities.iter().find(|c| c.realm_id.as_ref() == Some(&realm)).map(hall);
    let home = home.expect("the starting city");
    let mut near: Vec<(f64, String)> = world
        .cities
        .iter()
        .filter(|c| c.realm_id.is_none() && c.trade_org.is_none())
        .map(|c| (csp_shared::terrain::wrap_distance(size, home, hall(c)), c.id.clone()))
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, id) in near.into_iter().take(count.saturating_sub(held(world))) {
        csp_sim::capture::join_realm(world, &id, &realm, size);
    }
    held(world)
}

/// The messages the first Player's socket gets, written one file each to the folder `BENCH_DUMP`
/// names (`0000.json`, `0001.json`, ...), for measuring the client's side of them (T122.1:
/// `scripts/wasm-rules-bench.mjs`). Nothing without it.
struct Dump {
    dir: Option<std::path::PathBuf>,
    next: usize,
}

impl Dump {
    fn from_env() -> Dump {
        let dir = std::env::var_os("BENCH_DUMP").map(std::path::PathBuf::from);
        if let Some(dir) = &dir {
            std::fs::create_dir_all(dir).expect("the BENCH_DUMP folder can be made");
        }
        Dump { dir, next: 0 }
    }

    fn write(&mut self, text: &str) {
        let Some(dir) = &self.dir else { return };
        let path = dir.join(format!("{:04}.json", self.next));
        std::fs::write(path, text).expect("a message can be written to BENCH_DUMP");
        self.next += 1;
    }
}

/// Steps the scene as `bench_sim` does with `clients` Players connected, one socket each, and
/// times the Broadcast phase: what goes to every socket after the tick, Last seen with it
/// (T99.7). The first Player remembers every building; the others only what they see. In a large
/// scene the first Player holds `LARGE_HOLDS` cities. The other parts of the tick done for the
/// Players are printed beside it (`PLAYER_PHASES`). With `at_rest`, the first Player's cities rest
/// in a resting scene as the others do; else they stay awake, as if each were watched.
pub fn bench_broadcast(
    name: SceneName,
    scene: Scene,
    clients: usize,
    ticks: usize,
    at_rest: bool,
    out: &mut Out<'_>,
) -> BroadcastBench {
    use crate::realtime::{Outgoing, Realtime, RealtimeOptions, TickView};
    use csp_sim::explored::ExploredTerrain;
    use csp_sim::orders::OrderQueue;
    use csp_sim::sight::SightTracker;

    let Scene { mut world, terrain, warm_up } = scene;
    let remembered = players_on(&mut world, &terrain, clients);
    let holds = match name {
        SceneName::Large(_) | SceneName::Resting(_) if clients > 0 => {
            hold_cities(&mut world, terrain.size, LARGE_HOLDS)
        }
        SceneName::Large(_)
        | SceneName::Resting(_)
        | SceneName::Village
        | SceneName::Villages
        | SceneName::Hq
        | SceneName::Save => clients.min(1),
    };
    let conn = open_db(":memory:", None).expect("a database");
    let realtime = Realtime::new(RealtimeOptions {
        db: Arc::new(std::sync::Mutex::new(conn)),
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
    });
    // A world the server loads has every building in its city.
    csp_sim::cities::update_city_membership(&mut world, terrain.size);
    let mut scratch = Scratch::default();
    if let Some(realm) = world.realms.first().filter(|r| r.user_id == 1 && !at_rest) {
        let held = world.cities.iter().filter(|c| c.realm_id.as_ref() == Some(&realm.id));
        scratch.watched = held.map(|c| c.id.clone()).collect();
    }
    to_rest(name, &mut world, &terrain, &mut scratch, out);
    let mut explored = ExploredTerrain::new(terrain.clone(), &world.nodes);
    let mut orders = OrderQueue::new(Default::default(), None);
    let mut sight = SightTracker::new();
    let mut sockets = Vec::new();
    for user in 1..=clients as i64 {
        let (socket, rx) = realtime.attach(user);
        let mut g = crate::app::GameView {
            world: &mut world,
            terrain: &terrain,
            explored: &mut explored,
            orders: &mut orders,
            sight: &mut sight,
            scratch: &mut scratch,
            territory: None,
        };
        let account = serde_json::json!({ "name": format!("player {user}"), "isAdmin": false });
        realtime.connected(&mut g, socket, &account, user);
        sockets.push(rx);
    }
    // Sessions are checked once a minute from the hub's start: never, at this clock.
    let since = crate::auth::now_ms();
    let mut reporter = Quiet;
    let terrain = Arc::new(terrain);
    let mut walking = Walking::new(Arc::clone(&terrain));
    let mut territory = csp_sim::territory::TerritoryTracker::default();
    let mut phases = PLAYER_PHASES.map(|p| (p, Vec::with_capacity(ticks)));
    let mut totals = Vec::with_capacity(ticks);
    let mut bytes = 0usize;
    let mut dump = Dump::from_env();
    for i in 0..warm_up + ticks {
        let mut finish = |timer: &csp_sim::tick::TickTimer,
                          world: &mut WorldState,
                          scratch: &mut Scratch| {
            timer.time(TickPhase::Territory, || territory.update(world, &terrain));
            let grown = timer.time(TickPhase::Sight, || {
                let index = scratch.index(world, terrain.size);
                sight.update(world, index, &mut explored)
            });
            timer.time(TickPhase::Broadcast, || {
                let view = TickView { territory: territory.current.as_ref(), explored: &explored };
                realtime.broadcast_tick(world, &terrain, scratch, &grown, view, since);
            });
        };
        let mut opts = TickOptions::new(&mut reporter, 0.0, f64::INFINITY);
        opts.walking = Some(&mut walking);
        opts.finish = Some(&mut finish);
        let Some(health) = run_tick(&mut world, &terrain, &mut scratch, opts) else {
            panic!("tick {i} failed");
        };
        let counted = i >= warm_up;
        if counted {
            for (p, xs) in &mut phases {
                xs.push(health.phases.get(*p));
            }
            totals.push(health.duration_ms);
        }
        for (c, rx) in sockets.iter_mut().enumerate() {
            while let Ok(m) = rx.try_recv() {
                if let Outgoing::Text(t) = m {
                    bytes += if counted { t.len() } else { 0 };
                    if c == 0 {
                        dump.write(&t);
                    }
                }
            }
        }
    }
    out(&format!(
        "broadcast {}, {ticks} ticks, {clients} clients, the first holding {holds} cities and remembering {remembered} \
         buildings and cities, {}x{} map: {}",
        name.name(),
        terrain.size,
        terrain.size,
        machine_line()
    ));
    out("");
    let row =
        |name: &str, xs: &[f64]| vec![name.to_string(), fmt(mean(xs)), fmt(p95(xs)), fmt(most(xs))];
    let mut rows: Vec<_> = phases.iter().map(|(p, xs)| row(p.name(), xs)).collect();
    rows.push(row("tick (total)", &totals));
    table(&["phase", "mean ms", "p95 ms", "max ms"], &rows, out);
    not_counted(warm_up, out);
    stirred(name, &world, &scratch, warm_up + ticks, out);
    out("");
    out(&format!("{:.1} KB sent a tick on average", bytes as f64 / ticks.max(1) as f64 / 1024.0));
    let [.., (_, broadcast)] = phases;
    BroadcastBench { broadcast, holds, remembered }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(run: impl FnOnce(&mut Out<'_>)) -> Vec<String> {
        let mut lines = Vec::new();
        run(&mut |l: &str| lines.push(l.to_string()));
        lines
    }

    #[test]
    fn prints_a_markdown_table_with_aligned_columns() {
        let rows = vec![vec!["seas".into(), "12.50".into()], vec!["total".into(), "100".into()]];
        let out = lines(|out| table(&["stage", "ms"], &rows, out));
        assert_eq!(
            out,
            ["| stage |    ms |", "|:------|------:|", "| seas  | 12.50 |", "| total |   100 |"]
        );
    }

    #[test]
    fn formats_times_as_the_typescript_bench() {
        assert_eq!(fmt(1234.4), "1234");
        assert_eq!(fmt(100.0), "100");
        assert_eq!(fmt(12.345), "12.35");
        assert_eq!(fmt(0.01234), "0.012");
    }

    #[test]
    fn takes_the_percentile_as_the_typescript_bench() {
        let sorted: Vec<f64> = (1..=20).map(f64::from).collect();
        assert_eq!(percentile(&sorted, 0.95), 19.0);
        assert_eq!(percentile(&[3.0], 0.95), 3.0);
        assert_eq!(percentile(&[], 0.95), 0.0);
    }

    #[test]
    fn knows_the_day_of_a_day_number() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_765), (2026, 11, 8));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
    }

    #[test]
    fn times_the_broadcast_with_players_connected_one_remembering_every_building() {
        let out = lines(|out| {
            let bench = bench_broadcast(SceneName::Village, village(), 2, 3, false, out);
            assert_eq!(bench.broadcast.len(), 3);
            assert!(bench.remembered > 0);
        });
        assert!(out[0].starts_with("broadcast village, 3 ticks, 2 clients"), "{}", out[0]);
    }
}
