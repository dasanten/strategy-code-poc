//! Loading the fixtures under `crates/csp-sim/fixtures/` and comparing JSON.

#![allow(dead_code)]

use std::path::PathBuf;

use csp_shared::world::WorldState;
use serde_json::Value;

pub fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

pub fn read_json(path: &str) -> Value {
    let file = fixtures().join(path);
    serde_json::from_slice(
        &std::fs::read(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display())),
    )
    .unwrap()
}

/// A world fixture: `{ terrain: { size, tiles }, world }` or `{ size, world, sight }`; its world
/// and map size. Its residents have the age the TypeScript gave them (`fixture_ages`).
pub fn load_world(path: &str) -> (WorldState, i32, Value) {
    let mut v = read_json(path);
    let size = v["size"].as_i64().or_else(|| v["terrain"]["size"].as_i64()).expect("a size") as i32;
    let world = world_of(v["world"].take());
    (world, size, v)
}

/// A fixture's world, its residents as old by today's clock as the TypeScript made them.
pub fn world_of(v: Value) -> WorldState {
    let mut world = serde_json::from_value(v).expect("a fixture holds a world");
    csp_sim::fixture_ages::world_aged_as_today(&mut world);
    world
}

/// Every number as an `f64`, so `5` and `5.0` compare equal: JavaScript has one number type.
pub fn normalised(v: &Value) -> Value {
    match v {
        Value::Number(n) => Value::from(n.as_f64().unwrap()),
        Value::Array(a) => Value::Array(a.iter().map(normalised).collect()),
        Value::Object(o) => {
            Value::Object(o.iter().map(|(k, v)| (k.clone(), normalised(v))).collect())
        }
        other @ (Value::Null | Value::Bool(_) | Value::String(_)) => other.clone(),
    }
}

/// The first place where two JSON values differ, for a readable failure.
pub fn first_difference(want: &Value, got: &Value, at: &str) -> Option<String> {
    match (want, got) {
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                match y.get(k) {
                    None => return Some(format!("{at}.{k}: missing, want {v}")),
                    Some(w) => {
                        if let Some(d) = first_difference(v, w, &format!("{at}.{k}")) {
                            return Some(d);
                        }
                    }
                }
            }
            y.iter().find(|(k, _)| !x.contains_key(*k)).map(|(k, v)| format!("{at}.{k}: extra {v}"))
        }
        (Value::Array(x), Value::Array(y)) => {
            if let Some(d) = x
                .iter()
                .zip(y)
                .enumerate()
                .find_map(|(i, (v, w))| first_difference(v, w, &format!("{at}[{i}]")))
            {
                return Some(d);
            }
            (x.len() != y.len()).then(|| format!("{at}: {} items, want {}", y.len(), x.len()))
        }
        _ if want == got => None,
        _ => Some(format!("{at}: {got}, want {want}")),
    }
}

/// `v` with Coal, Steel and the steel weapons and armour, Tools, the Bow, Crossbow and Arrows, and
/// every Book left out (`CONTEXT.md`: Coal, Tools, Ranged combat; T101.3, T101.4, T101.5, T97.3, T108.1): the
/// frozen TypeScript knew none of them, so a comparison with its fixtures leaves out every such key
/// and every list entry of them (the good itself, `{ good: "coal", … }` or `["coal", …]`). Rust
/// tests of these goods check them instead.
pub fn without_coal(v: &Value) -> Value {
    const NEW: [&str; 9] = [
        "coal",
        "steel",
        "steelSword",
        "steelShield",
        "steelArmour",
        "tools",
        "bow",
        "crossbow",
        "arrows",
    ];
    // And every Book (`book:<topic>:<level>`, T135.6, T135.8), which the TypeScript knew nothing of.
    let book = |g: &Value| g.as_str().is_some_and(|s| s.starts_with("book:"));
    let new = |g: &Value| NEW.iter().any(|n| g == n) || book(g);
    let is_coal = |e: &Value| new(e) || e.get("good").is_some_and(new) || e.get(0).is_some_and(new);
    match v {
        Value::Array(a) => {
            Value::Array(a.iter().filter(|e| !is_coal(e)).map(without_coal).collect())
        }
        Value::Object(o) => Value::Object(
            o.iter()
                .filter(|(k, _)| !NEW.contains(&k.as_str()) && !k.starts_with("book:"))
                .map(|(k, v)| (k.clone(), without_coal(v)))
                .collect(),
        ),
        other @ (Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_)) => {
            other.clone()
        }
    }
}

/// Asserts `got` serialises to the JSON the TypeScript wrote, as parsed JSON.
pub fn assert_same_json(what: &str, want: &Value, got: &Value) {
    let (want, got) = (normalised(want), normalised(got));
    if let Some(d) = first_difference(&want, &got, what) {
        panic!("{d}");
    }
}

/// Standard base64, as `Buffer.toString('base64')` writes it.
pub fn base64(text: &str) -> Vec<u8> {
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
            .fold(0u32, |n, (i, c)| n | (u32::from(value(*c)) << (18 - 6 * i)));
        out.extend_from_slice(&n.to_be_bytes()[1..chunk.len()]);
    }
    out
}

/// The terrain of a world fixture written `{ terrain: { size, tiles: <base64> }, world }`.
pub fn terrain_of(file: &Value) -> csp_shared::terrain::TerrainMap {
    let t = &file["terrain"];
    csp_shared::terrain::TerrainMap {
        size: t["size"].as_i64().expect("a size") as i32,
        tiles: base64(t["tiles"].as_str().expect("tiles")),
    }
}
