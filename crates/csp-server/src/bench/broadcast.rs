//! What a tick does for the Players, timed with some of them connected (T99.7, T134.8).

use super::*;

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
