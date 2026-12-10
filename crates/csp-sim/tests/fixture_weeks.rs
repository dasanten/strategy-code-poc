//! Game weeks of the fixture worlds (T86.14, ADR 0030), every invariant checked on the way, with an
//! unhurried walking (path searches run to the end within the tick). They are no longer compared
//! with the TypeScript's: since Epic 132 a tick is four game minutes, where its was one.
//! `game_clock.rs` compares today's clock with the normal speed instead.

mod common;

use std::sync::Arc;

use csp_shared::terrain::TerrainMap;
use csp_shared::time::{TICKS_PER_GAME_DAY, TICKS_PER_GAME_HOUR};
use csp_shared::world::WorldState;
use csp_sim::invariants::{check_invariants_with, world_invariants, Ledgers};
use csp_sim::tick::{Scratch, Walk};
use csp_sim::walking::Walking;
use csp_sim::world::step_world;

use common::read_json;

/// Standard base64, as `Buffer.toString('base64')` writes it.
fn base64(text: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("not base64: {c}"),
    };
    let bytes: Vec<u8> = text.bytes().filter(|c| *c != b'=').collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, c)| n | u32::from(value(*c)) << (18 - 6 * i));
        out.extend_from_slice(&n.to_be_bytes()[1..chunk.len()]);
    }
    out
}

/// Path searches never run out of time.
struct Unhurried(Walking);

impl Walk for Unhurried {
    fn walk(&mut self, world: &mut WorldState, scratch: &mut Scratch) -> usize {
        let steps = self.0.request_steps(world, scratch, f64::INFINITY);
        self.0.resolve(world, scratch, &steps);
        steps.len()
    }
}

fn load(name: &str) -> (WorldState, Arc<TerrainMap>) {
    let mut file = read_json(&format!("worlds/{name}.json"));
    let t = &file["terrain"];
    let terrain = TerrainMap {
        size: t["size"].as_i64().unwrap() as i32,
        tiles: base64(t["tiles"].as_str().unwrap()),
    };
    let world = common::world_of(file["world"].take());
    (world, Arc::new(terrain))
}

/// How often the world invariants are checked on the way (every tick would take as long again as
/// the stepping itself): once a game hour.
const CHECK_EVERY: u64 = TICKS_PER_GAME_HOUR as u64;

/// Steps `name-0` `days` game days on; the first invariant broken on the way, if any.
fn stepped(name: &str, days: f64) -> Option<String> {
    let (mut world, terrain) = load(&format!("{name}-0"));
    let mut walking = Unhurried(Walking::without_budget(terrain.clone()));
    let mut scratch = Scratch::default();
    let all = world_invariants();
    let at = world.tick + (days * TICKS_PER_GAME_DAY) as u64;
    while world.tick < at {
        let step = step_world(&mut world, &terrain, &mut scratch, Some(&mut walking), None);
        if world.tick % CHECK_EVERY == 0 || world.tick == at {
            let ledgers = Ledgers {
                trades: Some(&scratch.trades),
                offers: Some(&scratch.offers),
                debt_payments: Some(&scratch.debt_payments),
                buy_offs: &step.buy_offs,
                lent_gear: &scratch.lent_gear,
                measured: &scratch.rest.measured,
                soldiers_kept: Some(&scratch.soldiers_kept),
            };
            let found = check_invariants_with(&world, &terrain, &all, &ledgers);
            if !found.is_empty() {
                let list: Vec<String> =
                    found.iter().map(|v| format!("{}: {}", v.invariant, v.message)).collect();
                return Some(format!(
                    "{name} at tick {}: {} invariants broken:
{}",
                    world.tick,
                    found.len(),
                    list.join(
                        "
"
                    )
                ));
            }
        }
    }
    None
}

/// The village's long run, a game week, with the invariants checked on the way.
#[test]
fn the_village_keeps_its_invariants_over_a_game_week() {
    assert_eq!(stepped("village", 7.0), None);
}

/// The HQ's long run, a game week: 25 to 40 s depending on the machine's load (2026-11-09), most
/// of it the NPC default scripts, so it stays out of the default suite until they are faster.
/// Run it with `cargo nextest run -p csp-sim --run-ignored only`.
#[test]
#[ignore = "8.9 s alone: the HQ's NPC default scripts over a game week, invariants checked on the way; see #1132"]
fn the_trade_org_hq_keeps_its_invariants_over_a_game_week() {
    assert_eq!(stepped("hq", 7.0), None);
}
