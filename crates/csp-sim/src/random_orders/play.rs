//! Giving orders to a world and running its ticks, a Player's way: what the random run and a
//! replay share, so a replay is the run it came from.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use csp_shared::balance::MAX_HUNGER;
use csp_shared::terrain::TerrainMap;
use csp_shared::world::WorldState;
use serde_json::{json, Value};

use super::{run_kinds, Broke, Failure, Given};
use crate::invariants::InvariantViolation;
use crate::order_sender::OrderSender;
use crate::orders::{OrderQueue, OrderReply};
use crate::resting::census::Census;
use crate::tick::{run_tick, Scratch, ScriptErrorWhere, TickHealth, TickOptions, TickReporter};
use crate::walking::Walking;

/// What the tick reports, kept to be looked at once it is over.
#[derive(Default)]
struct Kept {
    violations: Vec<InvariantViolation>,
    errors: Vec<String>,
}

impl TickReporter for Kept {
    fn invariant_violations(&mut self, _: &WorldState, violations: &[InvariantViolation]) {
        self.violations.extend_from_slice(violations);
    }
    fn tick_health(&mut self, _: &WorldState, _: &TickHealth) {}
    fn tick_error(&mut self, _: &WorldState, error: &str) {
        self.errors.push(format!("tick panicked: {error}"));
    }
    fn script_error(&mut self, _: &WorldState, error: &str, _: &ScriptErrorWhere) {
        self.errors.push(format!("script error: {error}"));
    }
}

/// What a play asks before each tick: the orders of that tick of the run, as `(user id, request)`.
pub type Requests<'a> = dyn FnMut(&WorldState, u64) -> Vec<(u64, Value)> + 'a;

/// Plays `ticks` ticks on `world`. Before each, the residents are fed, `requests` is asked for
/// the orders of this tick of the run (counted from 0), each as `(the Player's user id, the
/// request)`, and they are given; `rule` runs on the world; then the tick, with every world
/// invariant checked. The first tick that breaks one, or panics, ends the play as a [`Failure`]
/// of `seed`. Returns every order given, and how it was answered.
pub fn play(
    world: &mut WorldState,
    terrain: TerrainMap,
    seed: u64,
    ticks: u64,
    requests: &mut Requests,
    rule: &mut dyn FnMut(&mut WorldState),
) -> Result<Vec<Given>, Box<Failure>> {
    play_counted(world, terrain, seed, ticks, requests, rule, &mut Census::default())
}

/// [`play`], and how the cities rested in it.
pub fn play_counted(
    world: &mut WorldState,
    terrain: TerrainMap,
    seed: u64,
    ticks: u64,
    requests: &mut Requests,
    rule: &mut dyn FnMut(&mut WorldState),
    census: &mut Census,
) -> Result<Vec<Given>, Box<Failure>> {
    let terrain = Arc::new(terrain);
    let users: Vec<u64> = world.realms.iter().map(|r| r.user_id).collect();
    let mut scripts = run_kinds(terrain.clone(), &users);
    let mut queues = scripts.queue_runner(Some(terrain.clone()));
    let mut queue = OrderQueue::new(scripts.kinds.clone(), Some(terrain.clone()));
    let mut walking = Walking::without_budget(terrain.clone());
    let mut scratch = Scratch::default();
    scratch.rest.log = Some(Vec::new());
    let mut given: Vec<Given> = Vec::new();
    let fail = |tick, broke, given: &Vec<Given>| {
        Box::new(Failure { seed, tick, broke, given: given.clone() })
    };
    for at in 0..ticks {
        // Kept fed, so the run is about orders, not hunger.
        for r in &mut world.residents {
            r.hunger = MAX_HUNGER;
        }
        keep_asking(world);
        for (user_id, order) in requests(world, at) {
            let sender = OrderSender::player(user_id, &format!("Player {user_id}"));
            let reply = catch_unwind(AssertUnwindSafe(|| {
                queue.receive(world, &sender, &json!("random"), &order)
            }));
            let refused = match reply {
                Ok(OrderReply::Ack { .. }) => None,
                Ok(OrderReply::Rejected { reason, .. }) => Some(reason),
                Err(p) => {
                    given.push(Given { tick: world.tick, user_id, order, refused: None });
                    return Err(fail(world.tick, Broke::Panic(panic_text(p.as_ref())), &given));
                }
            };
            given.push(Given { tick: world.tick, user_id, order, refused });
        }
        rule(world);
        let mut kept = Kept::default();
        let mut every_tick = || 0.0;
        let mut opts = TickOptions::new(&mut kept, 1.0, f64::INFINITY);
        opts.walking = Some(&mut walking);
        opts.orders = Some(&mut queue);
        opts.queues = Some(&mut queues);
        opts.scripts = Some(&mut scripts.runner);
        opts.now = Some(Box::new(|| 0.0));
        opts.rand = Some(&mut every_tick);
        run_tick(world, &terrain, &mut scratch, opts);
        census.tick(world, &mut scratch.rest);
        if let Some(e) = kept.errors.first() {
            return Err(fail(world.tick, Broke::Panic(e.clone()), &given));
        }
        if !kept.violations.is_empty() {
            return Err(fail(world.tick, Broke::Invariants(kept.violations), &given));
        }
    }
    Ok(given)
}

/// What one answer would end for the rest of the run is asked again, so every answer to it is
/// tried: a declined join request of a city still of no realm stands again (asked `at` this tick,
/// which is how Accept tells it from one not declined yet), and a Player's realm
/// in no alliance is invited again by an alliance a Player's realm leads.
fn keep_asking(world: &mut WorldState) {
    let of_no_realm: Vec<String> =
        world.cities.iter().filter(|c| c.realm_id.is_none()).map(|c| c.id.clone()).collect();
    let tick = world.tick as f64;
    for j in &mut world.join_requests {
        if j.declined && of_no_realm.contains(&j.city_id) {
            j.declined = false;
            j.at = tick;
        }
    }
    let players: Vec<String> = world.realms.iter().map(|r| r.id.clone()).collect();
    let allied: Vec<String> =
        world.alliances.iter().flat_map(|a| a.members.iter().map(|m| m.realm_id.clone())).collect();
    for a in &mut world.alliances {
        if !players.contains(&a.leader_id) {
            continue;
        }
        for p in &players {
            if !allied.contains(p) && !a.invites.contains(p) {
                a.invites.push(p.clone());
            }
        }
    }
}

fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic".into())
}
