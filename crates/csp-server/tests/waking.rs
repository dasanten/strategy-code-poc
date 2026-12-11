//! What the server changes of a resting city between ticks wakes it (`CONTEXT.md`: Waking): an
//! edited script, a creative action and a directive, each through its HTTP route, and a default
//! script that changed while the server was down.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::Router;
use csp_server::app::{build_app, AppOptions, SESSION_COOKIE};
use csp_server::auth::{create_admin, create_session, now_ms};
use csp_server::creative::TimeControls;
use csp_server::db::open_db;
use csp_server::script_edits::sync_defaults_and_wake;
use csp_server::scripts::{create_script, DefaultScript};
use csp_server::server::{Game, GameThread, TickSettings};
use csp_shared::terrain::TerrainMap;
use csp_shared::world::{CityCount, CityRest, MeasuredDay, Resting, WorldState};
use csp_sim::explored::ExploredTerrain;
use csp_sim::starting_city::found_starting_city;
use csp_sim::world::create_world;
use serde_json::{json, Value};

mod common;

struct NoLog;

impl csp_server::monitoring::LogSink for NoLog {
    fn log(&self, _: tracing::Level, _: Value, _: &str) {}
}

/// Player 1's starting city on a small plain.
fn world() -> (WorldState, TerrainMap) {
    let terrain = TerrainMap { size: 128, tiles: vec![0; 128 * 128] };
    let mut world = create_world(&terrain, 1);
    found_starting_city(&mut world, &terrain, 1, None);
    (world, terrain)
}

/// Puts the city to rest as it stands, on a day that adds nothing.
fn rest(world: &mut WorldState) {
    let day = MeasuredDay {
        from: 0,
        to: 360,
        adds: CityCount::default(),
        least: Default::default(),
        food_peak: 0.0,
        loads: Vec::new(),
        standing: 0,
        sites: 0,
        stood: Default::default(),
        jobs: Default::default(),
        until: 0,
    };
    let rest = Resting {
        since: world.tick,
        days: 0,
        until: world.tick + 3600,
        day,
        buildings: Vec::new(),
        piles: Vec::new(),
        horses: Vec::new(),
        carriages: Vec::new(),
    };
    world.city_rests.insert(world.cities[0].id.clone(), CityRest::Resting(rest));
    world.rest_changes += 1;
}

async fn call(app: &Router, method: &str, url: &str, token: &str, body: Value) -> StatusCode {
    use tower::ServiceExt;
    let req = Request::builder()
        .method(method)
        .uri(url)
        .header(header::COOKIE, format!("{SESSION_COOKIE}={token}"))
        .header(header::CONTENT_TYPE, "application/json");
    app.clone().oneshot(req.body(Body::from(body.to_string())).unwrap()).await.unwrap().status()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_write_to_a_script_a_creative_action_or_a_directive_wakes_the_city() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("game.db");
    let conn = open_db(&path, None).unwrap();
    create_admin(&conn, Some("Daniel"), Some("admin password")).unwrap();
    let admin: i64 = conn.query_row("SELECT id FROM users", [], |r| r.get(0)).unwrap();
    let token = create_session(&conn, admin, now_ms()).unwrap();
    let defaults: &'static [DefaultScript] = Box::leak(common::defaults().into_boxed_slice());

    let (mut world, terrain) = world();
    let (city, leader) = (world.cities[0].id.clone(), world.realms[0].leader_id.clone());
    world.residents.iter_mut().for_each(|r| r.health = 50.0);
    let mut stranger = world.residents[1].clone();
    (stranger.id, stranger.city_id, stranger.owner) = ("stranger".into(), None, None);
    world.residents.push(stranger);
    let realm = world.realms[0].id.clone();
    let storage = world.buildings.iter().find(|b| b.stock.is_some()).unwrap().id.clone();
    let at = world.buildings.iter().find(|b| b.id == storage).map(|b| (b.x, b.y)).unwrap();
    let farm = world.buildings.iter().find(|b| b.kind == csp_shared::world::BuildingKind::Farm);
    let farm = farm.unwrap().id.clone();
    let explored = ExploredTerrain::new(terrain, &world.nodes);
    let mut ids = Vec::new();
    for name in ["theirs", "unused"] {
        let made = create_script(&conn, defaults, admin, Some(name), Some("let x = 1\n")).unwrap();
        ids.push(serde_json::to_value(made).unwrap()["id"].as_u64().unwrap());
    }
    let picked = json!({ realm: { farm: { "scriptId": ids[0] } } });
    world.workplace_settings = serde_json::from_value(picked).unwrap();

    let settings =
        TickSettings { invariant_sample_rate: 0.0, slow_tick_ms: 800.0, save_every_ticks: 30 };
    let file = path.clone();
    let game = GameThread::spawn(
        move || Ok((open_db(&file, None)?, Game::new(world, explored, NoLog))),
        settings,
    )
    .unwrap();
    let game = Arc::new(game);
    let mut opts = AppOptions::new(open_db(&path, None).unwrap());
    opts.defaults = defaults;
    opts.game = Some(game.clone());
    opts.creative = Some(Arc::new(TimeControls::new()));
    let app = build_app(opts);

    let script = |i: usize, what: &str| format!("/api/scripts/{}{what}", ids[i]);
    let act = "/api/admin/creative/act".to_string();
    let give = |action: &str| json!({ "action": action, "holderId": storage, "good": "wood", "amount": 5 });
    let source = json!({ "source": "let x = 2\n" });
    let goals = json!([{ "kind": "soldiers", "count": 1 }]);
    let war = json!({ "target": realm_id(&game).await, "withAlliance": false, "reason": "War", "goals": goals });
    let writes = [
        ("a new version", "POST", script(0, "/versions"), source.clone(), true),
        ("an older version", "POST", script(0, "/active"), json!({ "version": 1 }), true),
        ("a new name", "POST", script(0, "/name"), json!({ "name": "ours" }), false),
        ("read", "GET", script(0, ""), Value::Null, false),
        ("broken off", "POST", script(0, "/active"), json!({ "version": 99 }), false),
        ("one that runs nowhere", "POST", script(1, "/versions"), source, false),
        ("goods given", "POST", act.clone(), give("giveGoods"), true),
        ("goods taken", "POST", act.clone(), give("takeGoods"), true),
        (
            "a stranger put down in it",
            "POST",
            act.clone(),
            json!({ "action": "moveResidents", "residentIds": ["stranger"], "x": at.0, "y": at.1 }),
            true,
        ),
        ("one healed", "POST", act, json!({ "action": "heal", "residentId": leader }), true),
        ("a directive", "POST", "/api/admin/directives".into(), war, true),
    ];
    for (what, method, url, body, wakes) in writes {
        game.run(|g, _| rest(&mut g.world)).await.unwrap();
        let status = call(&app, method, &url, &token, body).await;
        assert_eq!(status.is_success(), what != "broken off", "{what}: {status}");
        let city = city.clone();
        let rests = game.run(move |g, _| g.world.city_rests.contains_key(&city)).await.unwrap();
        assert_eq!(!rests, wakes, "{what}");
    }
    drop(app);
    Arc::try_unwrap(game).ok().expect("the app let go of the game").stop().await.unwrap();
}

async fn realm_id(game: &GameThread<NoLog>) -> String {
    game.run(|g, _| g.world.realms[0].id.clone()).await.unwrap()
}

#[test]
fn a_default_script_that_changed_wakes_the_cities_it_runs_in_as_the_server_starts() {
    let conn = open_db(std::path::Path::new(":memory:"), None).unwrap();
    create_admin(&conn, Some("Daniel"), Some("admin password")).unwrap();
    let mut defaults = common::defaults();
    let (mut world, _) = world();
    sync_defaults_and_wake(&conn, &defaults, &mut world).unwrap();
    let id: i64 = conn.query_row("SELECT min(id) FROM scripts", [], |r| r.get(0)).unwrap();
    for r in &mut world.residents {
        r.script = None;
    }
    let script = json!({ "scriptId": id, "task": null, "memory": {} });
    world.residents[1].script = Some(serde_json::from_value(script).unwrap());

    rest(&mut world);
    sync_defaults_and_wake(&conn, &defaults, &mut world).unwrap();
    assert_eq!(world.city_rests.len(), 1, "none changed");
    for d in &mut defaults {
        d.source.push_str("\nlet more = 1\n");
    }
    sync_defaults_and_wake(&conn, &defaults, &mut world).unwrap();
    assert!(world.city_rests.is_empty());
}
