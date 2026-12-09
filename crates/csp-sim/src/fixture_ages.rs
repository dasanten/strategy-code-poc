//! The frozen TypeScript fixtures (`crates/csp-sim/fixtures`) aged by today's rules: Epic 113
//! shortened childhood and Epic 132 the game day, so a resident the TypeScript made at an age has
//! another `bornAt` now. Only tests that start from a fixture use this.

use csp_shared::world::WorldState;

/// Game days each year of a child's age took in the TypeScript the fixtures were frozen from;
/// Epic 113 made it `CHILD_YEAR_DAYS`.
pub const TYPESCRIPT_CHILD_YEAR_DAYS: f64 = 10.0;

/// Ticks of a game day in the TypeScript the fixtures were frozen from; Epic 132 made the clock
/// `GAME_CLOCK_SPEED` times faster.
pub const TYPESCRIPT_TICKS_PER_GAME_DAY: f64 = 1440.0;

/// A `bornAt` a frozen fixture holds for a resident seen at `tick`, moved so today's childhood
/// (`CHILD_YEAR_DAYS`) and game day give them the same age, to the whole tick.
pub fn born_at_as_today(born_at: f64, tick: f64) -> f64 {
    use csp_shared::balance::{ADULT_AGE, CHILD_YEAR_DAYS};
    use csp_shared::time::TICKS_PER_GAME_DAY;
    let childhood = ADULT_AGE * TYPESCRIPT_CHILD_YEAR_DAYS;
    let days = (tick - born_at) / TYPESCRIPT_TICKS_PER_GAME_DAY;
    let lived = if days >= childhood {
        days - childhood + ADULT_AGE * CHILD_YEAR_DAYS
    } else {
        days * CHILD_YEAR_DAYS / TYPESCRIPT_CHILD_YEAR_DAYS
    };
    tick - crate::queries::js_round(lived * TICKS_PER_GAME_DAY)
}

/// Gives the residents and horses of a fixture's world the `bornAt` of the world made today where it is the
/// same tick but for the rounding of the TypeScript's, which counted finer ticks.
pub fn same_born_at(fixture: &mut WorldState, made: &WorldState) {
    for (f, m) in fixture.residents.iter_mut().zip(&made.residents) {
        if (f.born_at - m.born_at).abs() <= 1.0 {
            f.born_at = m.born_at;
        }
    }
    for (f, m) in fixture.horses.iter_mut().zip(&made.horses) {
        if (f.born_at - m.born_at).abs() <= 1.0 {
            f.born_at = m.born_at;
        }
    }
}

/// The same for two JSON values of the same shape.
pub fn json_same_born_at(fixture: &mut serde_json::Value, made: &serde_json::Value) {
    use serde_json::Value;
    match (fixture, made) {
        (Value::Object(f), Value::Object(m)) => {
            for (k, x) in f.iter_mut() {
                let Some(y) = m.get(k) else { continue };
                match (x.as_f64(), y.as_f64()) {
                    (Some(a), Some(b)) if k == "bornAt" && (a - b).abs() <= 1.0 => *x = y.clone(),
                    _ => json_same_born_at(x, y),
                }
            }
        }
        (Value::Array(f), Value::Array(m)) => {
            f.iter_mut().zip(m).for_each(|(x, y)| json_same_born_at(x, y))
        }
        _ => {}
    }
}

/// The same for a horse, whose youth Epic 113 left as it was.
pub fn horse_born_at_as_today(born_at: f64, tick: f64) -> f64 {
    use csp_shared::time::TICKS_PER_GAME_DAY;
    let days = (tick - born_at) / TYPESCRIPT_TICKS_PER_GAME_DAY;
    tick - crate::queries::js_round(days * TICKS_PER_GAME_DAY)
}

/// Every resident and horse of a frozen fixture's world given today's `bornAt`.
pub fn world_aged_as_today(world: &mut WorldState) {
    let tick = world.tick as f64;
    for r in &mut world.residents {
        r.born_at = born_at_as_today(r.born_at, tick);
    }
    for h in &mut world.horses {
        h.born_at = horse_born_at_as_today(h.born_at, tick);
    }
}

/// The same for every `bornAt` in a frozen fixture's JSON of residents and horses (the ones
/// with a speed), seen at `tick`.
pub fn json_aged_as_today(v: &mut serde_json::Value, tick: f64) {
    match v {
        serde_json::Value::Object(o) => {
            let is_horse = |o: &serde_json::Map<String, serde_json::Value>| {
                o.contains_key("realmId")
                    || o.get("stats").is_some_and(|s| s.get("speed").is_some())
            };
            let today = if is_horse(o) { horse_born_at_as_today } else { born_at_as_today };
            for (k, x) in o.iter_mut() {
                match x.as_f64() {
                    Some(born_at) if k == "bornAt" => *x = serde_json::json!(today(born_at, tick)),
                    _ => json_aged_as_today(x, tick),
                }
            }
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(|x| json_aged_as_today(x, tick)),
        serde_json::Value::Null
        | serde_json::Value::Bool(_)
        | serde_json::Value::Number(_)
        | serde_json::Value::String(_) => {}
    }
}
