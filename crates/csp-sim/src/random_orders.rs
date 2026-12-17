//! The random-order run (ADR 0048, Epic 125): random order requests given to a small world, a
//! Player's way (`receive`, the queue, `run_tick`), with every world invariant checked after every
//! tick. Nobody wrote the scenarios, so it finds the order a rule forgot. Test-only.
//!
//! The run's random numbers are its own ([`Draws`]), never the simulation's: the same seed gives
//! the same orders, and the simulation, being deterministic, the same run.
//!
//! Every order kind is given: [`generators::GENERATORS`] makes each kind's requests, and the world
//! ([`world::random_world`]) has what the kinds need. Residents also run queues and the default
//! scripts, so orders come from the queue runner and the scripts too.

pub mod generators;
pub mod world;

use crate::world_index::resident_index;
use std::collections::HashSet;
use std::fmt::Write as _;
use std::sync::Arc;

use csp_shared::terrain::TerrainMap;
use csp_shared::world::{Building, BuildingKind, ContractSide, Resident, WorldState};
use serde_json::{json, Map, Value};

use crate::invariants::InvariantViolation;
use crate::order_sender::OrderSender;
use crate::resting::census::Census;
use crate::script_runner::default_host::DefaultScripts;
use generators::GENERATORS;

#[cfg(test)]
mod long_run;
mod play;
mod replay;
mod shrink;

pub use play::{play, play_counted};
pub use replay::{replay, Broken, Replay, Step};
pub use shrink::report;

/// The run's own random numbers (splitmix64), seeded by the run's seed.
pub struct Draws(u64);

impl Draws {
    pub fn new(seed: u64) -> Self {
        Draws(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A whole number in [0, n); 0 when n is 0.
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }

    /// True with chance `p`.
    pub fn chance(&mut self, p: f64) -> bool {
        ((self.next() >> 11) as f64 / (1u64 << 53) as f64) < p
    }

    /// One of `items`, if there are any.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        let i = self.below(items.len());
        items.get(i)
    }

    /// A whole number in [lo, hi].
    pub fn between(&mut self, lo: i64, hi: i64) -> i64 {
        lo + self.below((hi - lo + 1) as usize) as i64
    }
}

/// An order request given during the run, and how it was answered.
#[derive(Debug, Clone)]
pub struct Given {
    /// The tick of the world when it was given; it is applied at the start of the next.
    pub tick: u64,
    pub user_id: u64,
    pub order: Value,
    /// Why `validate` refused it; `None` when it was accepted.
    pub refused: Option<String>,
}

/// What broke a run.
#[derive(Debug, Clone)]
pub enum Broke {
    Invariants(Vec<InvariantViolation>),
    /// A tick, or the checking of an order, panicked, or the game failed running a script.
    Panic(String),
}

/// A run that broke: its seed, the tick, what broke and every order given up to then.
#[derive(Debug, Clone)]
pub struct Failure {
    pub seed: u64,
    pub tick: u64,
    pub broke: Broke,
    pub given: Vec<Given>,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "random-order run of seed {} broke at tick {}:", self.seed, self.tick)?;
        match &self.broke {
            Broke::Invariants(vs) => {
                for v in vs {
                    writeln!(f, "  {}: {} {:?}", v.invariant, v.message, v.entity_ids)?;
                }
            }
            Broke::Panic(m) => writeln!(f, "  panicked: {m}")?,
        }
        let accepted: Vec<&Given> = self.given.iter().filter(|g| g.refused.is_none()).collect();
        writeln!(
            f,
            "replay: the same world, seed {}, {} ticks; the {} accepted orders of {} given, by tick:",
            self.seed,
            self.tick,
            accepted.len(),
            self.given.len()
        )?;
        for g in accepted {
            writeln!(f, "  tick {} player {}: {}", g.tick, g.user_id, g.order)?;
        }
        Ok(())
    }
}

/// How a run went: the requests accepted and refused, and every one given.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub seed: u64,
    pub given: Vec<Given>,
    pub busy: Busy,
    /// How the cities rested in it.
    pub census: Census,
}

/// How busy the residents were with orders that come from elsewhere than the run's requests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Busy {
    /// Resident-ticks with a queue, whose steps the queue runner gives.
    pub queued: u64,
    /// Resident-ticks with a running script, whose orders the script runner gives.
    pub scripted: u64,
    /// Requests accepted for a resident that had a queue or a script then.
    pub interrupted: u64,
}

/// Whether the resident runs a queue or a script.
fn busy_now(world: &WorldState, id: &str) -> bool {
    world.residents.iter().any(|r| r.id == id && (r.queue.is_some() || r.script.is_some()))
}

impl Outcome {
    pub fn accepted(&self) -> usize {
        self.given.iter().filter(|g| g.refused.is_none()).count()
    }

    pub fn refused(&self) -> usize {
        self.given.len() - self.accepted()
    }

    /// The order kinds accepted at least once, by name.
    pub fn kinds_accepted(&self) -> Vec<String> {
        let mut kinds: Vec<String> = self
            .given
            .iter()
            .filter(|g| g.refused.is_none())
            .filter_map(|g| g.order["kind"].as_str().map(str::to_string))
            .collect();
        kinds.sort();
        kinds.dedup();
        kinds
    }
}

/// Requests given each tick, each for a Player's resident drawn at random.
const REQUESTS_PER_TICK: usize = 6;
/// How often, against an idle one, a resident running a queue or a script is drawn: random
/// orders interrupt them now and then, not at once.
const BUSY_WEIGHT: usize = 1;
const IDLE_WEIGHT: usize = 4;
/// The share of requests that walk the resident to something in the world, so that residents
/// spread out and stand where other orders need them.
const WALKS: f64 = 0.15;
/// The share of requests sent by another Player than the resident's own.
const FROM_ANOTHER_PLAYER: f64 = 0.05;
/// The share of requests with a field left out.
const FIELD_LEFT_OUT: f64 = 0.05;
/// The share of requests with a field of nonsense of the wrong type.
const NONSENSE: f64 = 0.03;
/// The share of requests about another resident of the world than the entry chose.
const SOMEONE_ELSE: f64 = 0.02;

/// The order kinds the run gives, with the script orders a host adds (here the game's default
/// scripts, as `DefaultScripts` runs them), and the runner of the residents' scripts and queues.
pub fn run_kinds(terrain: Arc<TerrainMap>, users: &[u64]) -> DefaultScripts {
    let senders: Vec<OrderSender> =
        users.iter().map(|u| OrderSender::player(*u, &format!("Player {u}"))).collect();
    DefaultScripts::new(terrain, &senders)
}

/// Runs `ticks` ticks of random orders on `world` from `seed`. Every world invariant
/// (`check_all`'s, with the tick's ledgers, as the game runs them) is checked after every tick;
/// the first tick that breaks one, or panics, ends the run as a [`Failure`]: [`report`] shrinks
/// it to a replay file. The first tick's requests give some residents of each realm a looping
/// queue and some a task, which their default script carries out, so that orders also come from
/// the queues and the scripts.
pub fn random_run(
    world: &mut WorldState,
    terrain: TerrainMap,
    seed: u64,
    ticks: u64,
) -> Result<Outcome, Box<Failure>> {
    random_run_with(world, terrain, seed, ticks, |_, _| true, &mut |_| {})
}

/// [`random_run`] giving only the orders `gives` lets through (by the tick of the run and the Player), and
/// with `rule` run on the world before every tick, as a rule of the simulation
/// would: a rule broken on purpose, for the tests of the shrinking.
pub fn random_run_with(
    world: &mut WorldState,
    terrain: TerrainMap,
    seed: u64,
    ticks: u64,
    gives: fn(u64, u64) -> bool,
    rule: &mut dyn FnMut(&mut WorldState),
) -> Result<Outcome, Box<Failure>> {
    let mut draws = Draws::new(seed);
    let users: Vec<u64> = world.realms.iter().map(|r| r.user_id).collect();
    let mut busy = Busy::default();
    let mut census = Census::default();
    // The residents each tick's requests were for while they ran a queue or a script.
    let mut busy_when_asked: HashSet<(u64, String)> = HashSet::new();
    let given = {
        let mut requests = |world: &WorldState, at: u64| {
            for r in &world.residents {
                busy.queued += u64::from(r.queue.is_some());
                busy.scripted += u64::from(r.script.is_some());
            }
            let mut requests = if at == 0 {
                first_requests(world)
            } else {
                requests(&mut draws, world, &terrain, &users)
            };
            requests.retain(|(user, _)| gives(at, *user));
            for (_, order) in &requests {
                if let Some(id) = order["residentId"].as_str().filter(|id| busy_now(world, id)) {
                    busy_when_asked.insert((world.tick, id.to_string()));
                }
            }
            requests
        };
        play_counted(world, terrain.clone(), seed, ticks, &mut requests, rule, &mut census)?
    };
    busy.interrupted = given
        .iter()
        .filter(|g| g.refused.is_none())
        .filter_map(|g| Some((g.tick, g.order["residentId"].as_str()?.to_string())))
        .filter(|k| busy_when_asked.contains(k))
        .count() as u64;
    Ok(Outcome { seed, given, busy, census })
}

/// What starts the run: in each realm two residents walk a looping queue between their town hall
/// and their storage, and two more are given Work at their farm, which their default script
/// carries out; and the answers given once that would otherwise seldom be drawn in time: the
/// directive bought off, the invitation declined, the contract accepted and an army formed.
fn first_requests(world: &WorldState) -> Vec<(u64, Value)> {
    let mut out = Vec::new();
    for realm in &world.realms {
        let city = world.cities.iter().find(|c| c.realm_id.as_deref() == Some(realm.id.as_str()));
        let Some(city) = city else { continue };
        let of = |kind: BuildingKind| {
            world.buildings.iter().find(|b| b.kind == kind && b.city_id.as_ref() == Some(&city.id))
        };
        let (Some(hall), Some(storage)) = (of(BuildingKind::TownHall), of(BuildingKind::Storage))
        else {
            continue;
        };
        let own: Vec<&Resident> = world
            .residents
            .iter()
            .filter(|r| r.owner.as_deref() == Some(realm.id.as_str()))
            .filter(|r| !r.id.starts_with(world::PLACED) && r.id != realm.leader_id)
            .collect();
        let walk = |b: &Building| json!({ "order": { "kind": "walkTo", "x": b.x as i64, "y": b.y as i64 }, "minutes": 2 });
        for r in own.iter().take(2) {
            let steps = json!([walk(hall), walk(storage)]);
            let q = json!({ "kind": "queue", "residentId": r.id, "steps": steps, "loop": true });
            out.push((realm.user_id, q));
        }
        let farm = of(BuildingKind::Farm).map(|b| b.id.as_str());
        for r in own.iter().skip(2).take(2) {
            let o = json!({
                "kind": "task", "task": "work", "residentId": r.id, "workplaceId": farm,
            });
            out.push((realm.user_id, o));
        }
        // A directive against the realm bars its trade with the other realm (carried offers):
        // its trader, at the trading post, buys it off.
        let trader = format!("{}trader-{}", world::PLACED, realm.id);
        let against = world.directives.iter().find(|d| d.target == realm.id);
        if let Some(d) = against.filter(|_| resident_index(world, &trader).is_some()) {
            let o = json!({ "kind": "buyOff", "residentId": trader, "directiveId": d.id });
            out.push((realm.user_id, o));
        }
        // An army of two, so the army orders have one from the start (Disband army may end it).
        let soldiers: Vec<&str> = own.iter().skip(4).take(2).map(|r| r.id.as_str()).collect();
        if !soldiers.is_empty() {
            let name = format!("Army of {}", realm.id);
            let o = json!({ "kind": "formArmy", "name": name, "residentIds": soldiers });
            out.push((realm.user_id, o));
        }
        // An invitation it holds is declined once: the run invites it again (`keep_asking`), but
        // would seldom draw Decline invite while it holds one, before Accept invite ends it.
        for a in world.alliances.iter().filter(|a| a.invites.contains(&realm.id)) {
            let o = json!({ "kind": "declineInvite", "allianceId": a.id });
            out.push((realm.user_id, o));
        }
        // A contract offered to it is accepted, so Pay has one in force all along.
        for c in world.contracts.iter().filter(|c| c.started_at.is_none()) {
            let to = match c.offered_by {
                ContractSide::Lender => &c.hirer_id,
                ContractSide::Hirer => &c.lender_id,
            };
            if *to == realm.id {
                let o = json!({ "kind": "acceptContract", "contractId": c.id });
                out.push((realm.user_id, o));
            }
        }
    }
    out
}

/// A tick's random requests: each for a Player's resident drawn at random (one running a queue or
/// a script less often), of a kind drawn at random, made by its entry and then perhaps spoiled.
fn requests(
    draws: &mut Draws,
    world: &WorldState,
    terrain: &TerrainMap,
    users: &[u64],
) -> Vec<(u64, Value)> {
    let mut drawn: Vec<&Resident> = Vec::new();
    for r in &world.residents {
        let Some(realm) = r.owner.as_deref() else { continue };
        if r.id.starts_with(world::PLACED) || !world.realms.iter().any(|x| x.id == realm) {
            continue;
        }
        let busy = r.queue.is_some() || r.script.is_some();
        let weight = if busy { BUSY_WEIGHT } else { IDLE_WEIGHT };
        drawn.extend(std::iter::repeat_n(r, weight));
    }
    let mut out = Vec::new();
    for _ in 0..REQUESTS_PER_TICK {
        let Some(me) = draws.pick(&drawn).copied() else { break };
        let realm = me.owner.as_deref().expect("a Player's resident");
        let own_user = world.realms.iter().find(|r| r.id == realm).map_or(0, |r| r.user_id);
        let user = if draws.chance(FROM_ANOTHER_PLAYER) {
            *draws.pick(users).unwrap_or(&own_user)
        } else {
            own_user
        };
        let kind =
            if draws.chance(WALKS) { "walkTo" } else { draws.pick(GENERATORS).expect("kinds").0 };
        let mut g = generators::Gen {
            draws: std::cell::RefCell::new(&mut *draws),
            world,
            terrain,
            me,
            realm,
            user,
        };
        let mut fields = generators::make(&mut g, kind);
        spoil(draws, world, &mut fields);
        // The kind first, as a client writes it (and as a replay file reads best).
        let mut order = Map::new();
        order.insert("kind".into(), json!(kind));
        order.extend(fields);
        out.push((user, Value::Object(order)));
    }
    out
}

/// Now and then a field left out, a field of nonsense, or another resident of the world.
fn spoil(draws: &mut Draws, world: &WorldState, fields: &mut Map<String, Value>) {
    let names: Vec<String> = fields.keys().cloned().collect();
    if draws.chance(FIELD_LEFT_OUT) {
        if let Some(name) = draws.pick(&names) {
            fields.remove(name);
        }
    }
    if draws.chance(NONSENSE) {
        if let Some(name) = draws.pick(&names) {
            let value = nonsense(draws);
            fields.insert(name.clone(), value);
        }
    }
    if draws.chance(SOMEONE_ELSE) && fields.contains_key("residentId") {
        let all: Vec<&str> = world.residents.iter().map(|r| r.id.as_str()).collect();
        fields.insert("residentId".into(), json!(draws.pick(&all).copied().unwrap_or("nobody")));
    }
}

/// What a training ground teaches.
const SUBJECTS: &[&str] = &[
    "strength",
    "endurance",
    "agility",
    "intellect",
    "mining",
    "woodcutting",
    "smelting",
    "smithing",
    "construction",
    "farming",
    "combat",
    "driving",
    "scholarship",
];

/// A value of the wrong kind, as a careless client might send.
fn nonsense(draws: &mut Draws) -> Value {
    let choices =
        [json!(null), json!(-1), json!(1.5), json!("nope"), json!(true), json!([]), json!({})];
    draws.pick(&choices).cloned().unwrap_or(Value::Null)
}

/// A run's counts, one line, for the PR and the test's output.
pub fn summary(o: &Outcome) -> String {
    let mut s = String::new();
    let _ = write!(
        s,
        "seed {}: {} requests, {} accepted, {} refused, {} kinds accepted",
        o.seed,
        o.given.len(),
        o.accepted(),
        o.refused(),
        o.kinds_accepted().len()
    );
    s
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod waking_tests;
