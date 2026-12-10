//! The WebSocket side, against a real server on a free port: the router, the hub and the game
//! thread, wired as the server wires them, and a `tokio-tungstenite` client.
//!
//! Most cases set Daniel's realm up by hand; those about founding, Last seen and the Region map
//! found it as a Player does. Not ported here: the Leader's death and the script watch cases that
//! need a running script, which the game's script library would run (`with_library`).
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use csp_server::app::{build_app, AppOptions};
use csp_server::auth::{create_admin, create_session, delete_session, hash_token, now_ms};
use csp_server::config::{Origins, RealtimeLimits};
use csp_server::db::open_db;
use csp_server::monitoring::LogSink;
use csp_server::realtime::{
    Realtime, RealtimeOptions, TickView, COUNTS_FROM_VERSION, MIN_PROTOCOL_VERSION,
    PROTOCOL_VERSION, WS_CLOSE_LOGGED_OUT, WS_CLOSE_RELOAD, WS_CLOSE_TOO_MANY_REQUESTS,
    WS_CLOSE_UPDATED,
};
use csp_server::server::{Game, GameThread, TickSettings};
use csp_shared::terrain::{Terrain, TerrainMap};
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::protocol::OrderRequest;
use csp_shared::world::{
    BuildingCount, CityCount, CityRest, Good, MeasuredDay, Realm, Resting, Stock, Tile, WorldState,
};
use csp_sim::explored::ExploredTerrain;
use csp_sim::order_sender::OrderSender;
use csp_sim::orders::{OrderKind, OrderKinds, OrderQueue};
use csp_sim::queries::territory::compute_territory;
use csp_sim::residents::{new_resident, NewResident};
use csp_sim::world::create_world;
use futures_util::{SinkExt, StreamExt};
use rusqlite::Connection;
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use tokio_tungstenite::tungstenite::Message;

struct NoLog;

impl LogSink for NoLog {
    fn log(&self, _: tracing::Level, _: Value, _: &str) {}
}

const SETTINGS: TickSettings =
    TickSettings { invariant_sample_rate: 0.0, slow_tick_ms: 800.0, save_every_ticks: 1_000 };

fn limits() -> RealtimeLimits {
    RealtimeLimits {
        max_payload_bytes: 16 * 1024,
        message_burst: 20,
        messages_per_second: 10,
        connections_per_user: 3,
        pending_orders_per_realm: 50,
        compress_over_bytes: 8 * 1024,
    }
}

/// A test order (`wait` of `sync.test.ts`): valid with a number of ticks, and counted when applied.
struct Wait(Arc<Mutex<Vec<Value>>>);

impl OrderKind for Wait {
    fn validate(
        &self,
        _: &WorldState,
        _: &OrderSender,
        o: &OrderRequest,
        _: Option<&TerrainMap>,
    ) -> Option<String> {
        if o.fields.get("ticks").is_some_and(Value::is_number) {
            None
        } else {
            Some("ticks must be a number".into())
        }
    }
    fn apply(&self, _: &mut WorldState, _: &OrderSender, o: &OrderRequest, _: Option<&TerrainMap>) {
        self.0.lock().unwrap().push(Value::Object(o.fields.clone()));
    }
}

/// An order whose check panics, as a bug in one order kind's check would.
struct Broken;

impl OrderKind for Broken {
    fn validate(
        &self,
        _: &WorldState,
        _: &OrderSender,
        _: &OrderRequest,
        _: Option<&TerrainMap>,
    ) -> Option<String> {
        panic!("a bug in this order's check")
    }
    fn apply(&self, _: &mut WorldState, _: &OrderSender, _: &OrderRequest, _: Option<&TerrainMap>) {
    }
}

struct Server {
    /// The socket's address, naming the protocol version the server speaks, as the client does.
    url: String,
    /// The socket's address without a version.
    base: String,
    db_path: std::path::PathBuf,
    _dir: tempfile::TempDir,
    user_id: i64,
    token: String,
    game: Arc<GameThread<NoLog>>,
    realtime: Arc<Realtime>,
    applied: Arc<Mutex<Vec<Value>>>,
    errors: Arc<Mutex<Vec<(String, i64)>>>,
}

impl Server {
    fn conn(&self) -> Connection {
        open_db(&self.db_path, None).unwrap()
    }

    async fn tick(&self) {
        self.game.tick().await.unwrap();
    }

    /// The tick message alone, without stepping the world (`broadcastTick`).
    async fn broadcast(&self) {
        self.broadcast_grown(Default::default()).await;
    }

    /// The tick message with explored terrain grown in `grown`'s chunks for their Players.
    async fn broadcast_grown(&self, grown: BTreeMap<u64, BTreeSet<usize>>) {
        let rt = Arc::clone(&self.realtime);
        self.game
            .run(move |g, _| {
                let explored = g.explored.lock().unwrap();
                let view =
                    TickView { territory: g.territory.current.as_ref(), explored: &explored };
                rt.broadcast_tick(&g.world, &g.terrain, &mut g.scratch, &grown, view, now_ms());
            })
            .await
            .unwrap();
    }

    async fn world<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut WorldState) -> T + Send + 'static,
    ) -> T {
        self.game.run(move |g, _| f(&mut g.world)).await.unwrap()
    }
}

struct StartOptions {
    origins: Origins,
    limits: RealtimeLimits,
    /// Whether Daniel has a realm (a Leader on the map) before he connects.
    realm: bool,
}

impl Default for StartOptions {
    fn default() -> Self {
        StartOptions {
            origins: Origins {
                allowed: vec!["https://game.example.com".into()],
                allow_missing: true,
            },
            limits: limits(),
            realm: true,
        }
    }
}

/// The side of the map a Player founds on (`cityTerrain`).
const CITY_MAP: i32 = 256;

/// A Plains map with Daniel's realm on it: his Leader and a second resident.
fn world_for(user_id: i64, realm: bool) -> (WorldState, TerrainMap) {
    // A Player who founds gets a city with farms round it: the map is `cityTerrain`'s size then.
    let size = if realm { 128 } else { CITY_MAP };
    let terrain = TerrainMap { size, tiles: vec![Terrain::Plains as u8; (size * size) as usize] };
    let mut world = create_world(&terrain, 1);
    world.nodes.clear();
    if realm {
        let mut rand = csp_sim::random::Mulberry32::new(1.0);
        let mut next = || rand.next();
        for (id, x) in [("a1", 10.0), ("a2", 12.0)] {
            let fields =
                NewResident { id, owner: Some("r1"), city_id: None, x, y: 10.0, tick: 0.0 };
            world.residents.push(new_resident(&mut next, &fields, None));
        }
        world.realms.push(Realm {
            id: "r1".into(),
            user_id: user_id as u64,
            leader_id: "a1".into(),
            name: Some("Ironvale".into()),
            demands_sent_at: None,
            heir_id: None,
            founded_at: None,
        });
    }
    (world, terrain)
}

async fn start(opts: StartOptions) -> Server {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("game.db");
    let conn = open_db(&db_path, None).unwrap();
    create_admin(&conn, Some("Daniel"), Some("admin password")).unwrap();
    let user_id: i64 = conn.query_row("SELECT id FROM users", [], |r| r.get(0)).unwrap();
    let token = create_session(&conn, user_id, now_ms()).unwrap();
    let (world, terrain) = world_for(user_id, opts.realm);
    let applied = Arc::new(Mutex::new(Vec::new()));
    let errors = Arc::new(Mutex::new(Vec::new()));
    let path = db_path.clone();
    let kinds_applied = Arc::clone(&applied);
    let game = GameThread::spawn(
        move || {
            let explored = ExploredTerrain::new(terrain.clone(), &world.nodes);
            let mut game = Game::new(world, explored, NoLog);
            let mut kinds = OrderKinds::default();
            kinds.insert("wait", Wait(kinds_applied));
            kinds.insert("claimHorses", Wait(Arc::new(Mutex::new(Vec::new()))));
            kinds.insert("broken", Broken);
            game.orders = OrderQueue::new(kinds, None);
            Ok((open_db(&path, None)?, game))
        },
        SETTINGS,
    )
    .unwrap();
    let game = Arc::new(game);
    let errs = Arc::clone(&errors);
    let realtime = Realtime::new(RealtimeOptions {
        db: Arc::new(Mutex::new(open_db(&db_path, None).unwrap())),
        origins: opts.origins,
        limits: opts.limits,
        sight_check: None,
        on_error: Some(Box::new(move |e, user| errs.lock().unwrap().push((e.to_owned(), user)))),
        now: None,
    });
    {
        let rt = Arc::clone(&realtime);
        game.run(move |g, _| g.realtime = Some(rt)).await;
    }
    let mut app = AppOptions::new(open_db(&db_path, None).unwrap());
    app.game = Some(game.clone());
    app.realtime = Some(Arc::clone(&realtime));
    app.sockets = Some(realtime.clone());
    let router = build_app(app);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        axum::serve(listener, router.into_make_service_with_connect_info::<std::net::SocketAddr>())
            .await
            .unwrap();
    });
    Server {
        url: format!("ws://127.0.0.1:{port}/ws?v={PROTOCOL_VERSION}"),
        base: format!("ws://127.0.0.1:{port}/ws"),
        db_path,
        _dir: dir,
        user_id,
        token,
        game,
        realtime,
        applied,
        errors,
    }
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// A connected socket and every message it got so far.
struct Client {
    socket: Socket,
    got: Vec<Value>,
    closed: Option<u16>,
    /// The type of every message read so far, and whether it came as a binary (gzipped) frame.
    frames: Vec<(String, bool)>,
}

/// The JSON a data frame holds: a text frame's own, a binary frame's gunzipped; none for others.
fn json_of(frames: &mut Vec<(String, bool)>, msg: &Message) -> Option<(Value, String)> {
    let (text, binary) = match msg {
        Message::Text(text) => (text.to_string(), false),
        Message::Binary(bytes) => {
            let mut text = String::new();
            std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&bytes[..]), &mut text)
                .expect("a binary frame is gzipped JSON");
            (text, true)
        }
        Message::Ping(_) | Message::Pong(_) | Message::Close(_) | Message::Frame(_) => return None,
    };
    let v: Value = serde_json::from_str(&text).unwrap();
    frames.push((v["type"].as_str().unwrap_or_default().to_owned(), binary));
    Some((v, text))
}

/// The status a refused upgrade answered with, or the open socket.
async fn open(url: &str, token: Option<&str>, origin: Option<&str>) -> Result<Client, u16> {
    let mut req = url.into_client_request().unwrap();
    if let Some(token) = token {
        req.headers_mut().insert("cookie", format!("csp_session={token}").parse().unwrap());
    }
    if let Some(origin) = origin {
        req.headers_mut().insert("origin", origin.parse().unwrap());
    }
    match tokio_tungstenite::connect_async(req).await {
        Ok((socket, _)) => Ok(Client { socket, got: Vec::new(), closed: None, frames: Vec::new() }),
        Err(tokio_tungstenite::tungstenite::Error::Http(res)) => Err(res.status().as_u16()),
        Err(e) => panic!("unexpected: {e}"),
    }
}

async fn connect(s: &Server) -> Client {
    open(&s.url, Some(&s.token), None).await.unwrap_or_else(|status| panic!("refused: {status}"))
}

impl Client {
    /// The next message of type `kind`, waiting up to 2 s for it.
    async fn next(&mut self, kind: &str) -> Value {
        if let Some(i) = self.got.iter().position(|m| m["type"] == kind) {
            return self.got.remove(i);
        }
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        loop {
            let msg = tokio::time::timeout_at(deadline, self.socket.next())
                .await
                .unwrap_or_else(|_| panic!("no {kind} message; got {:?}", self.got));
            match msg {
                Some(Ok(m @ (Message::Text(_) | Message::Binary(_)))) => {
                    let (v, _) = json_of(&mut self.frames, &m).unwrap();
                    if v["type"] == kind {
                        return v;
                    }
                    self.got.push(v);
                }
                Some(Ok(Message::Close(frame))) => {
                    self.closed = Some(frame.map_or(1005, |f| u16::from(f.code)));
                    panic!("closed ({:?}) waiting for {kind}", self.closed);
                }
                Some(Ok(_)) => {}
                other => panic!("socket ended waiting for {kind}: {other:?}"),
            }
        }
    }

    /// The close code the socket gets, waiting up to 2 s.
    async fn close_code(&mut self) -> u16 {
        if let Some(code) = self.closed {
            return code;
        }
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        loop {
            match tokio::time::timeout_at(deadline, self.socket.next()).await {
                Err(_) => panic!("not closed"),
                Ok(Some(Ok(Message::Close(frame)))) => {
                    return frame.map_or(1005, |f| u16::from(f.code));
                }
                Ok(Some(Ok(m @ (Message::Text(_) | Message::Binary(_))))) => {
                    self.got.push(json_of(&mut self.frames, &m).unwrap().0)
                }
                Ok(Some(Ok(_))) => {}
                Ok(Some(Err(_))) | Ok(None) => return 1006,
            }
        }
    }

    async fn send(&mut self, msg: Value) {
        self.socket.send(Message::Text(msg.to_string().into())).await.unwrap();
    }

    /// Whether the socket got nothing more within a short while.
    async fn quiet(&mut self) -> bool {
        tokio::time::timeout(Duration::from_millis(150), self.socket.next()).await.is_err()
    }
}

// --------------------------------------------------------------------------------- handshake

#[tokio::test(flavor = "multi_thread")]
async fn refuses_sockets_without_a_session() {
    let s = start(StartOptions::default()).await;
    assert_eq!(open(&s.url, None, None).await.err(), Some(401));
    assert_eq!(open(&s.url, Some("not-a-session"), None).await.err(), Some(401));
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_socket_from_another_origin_and_takes_the_allowed_ones_and_its_own_host() {
    let s = start(StartOptions::default()).await;
    let token = Some(s.token.as_str());
    assert_eq!(open(&s.url, token, Some("https://evil.example.com")).await.err(), Some(403));
    assert_eq!(open(&s.url, token, Some("not a url")).await.err(), Some(403));
    assert!(open(&s.url, token, Some("https://game.example.com")).await.is_ok());
    let own = s.base.trim_start_matches("ws://").trim_end_matches("/ws");
    assert!(open(&s.url, token, Some(&format!("http://{own}"))).await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn upgrades_a_socket_whose_request_accepts_compressed_responses() {
    // A browser sends `Accept-Encoding` on the upgrade too; the API's compression leaves it alone.
    let s = start(StartOptions::default()).await;
    let mut req = s.url.as_str().into_client_request().unwrap();
    req.headers_mut().insert("cookie", format!("csp_session={}", s.token).parse().unwrap());
    req.headers_mut().insert("accept-encoding", "gzip, deflate, br, zstd".parse().unwrap());
    let (socket, res) = tokio_tungstenite::connect_async(req).await.unwrap();
    assert_eq!(res.status().as_u16(), 101);
    assert!(res.headers().get("content-encoding").is_none());
    let mut client = Client { socket, got: Vec::new(), closed: None, frames: Vec::new() };
    client.next("welcome").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn lets_a_socket_without_an_origin_in_only_where_the_policy_allows_it() {
    let strict = start(StartOptions {
        origins: Origins { allowed: vec![], allow_missing: false },
        ..StartOptions::default()
    })
    .await;
    assert_eq!(open(&strict.url, Some(&strict.token), None).await.err(), Some(403));
    let dev = start(StartOptions::default()).await;
    assert!(open(&dev.url, Some(&dev.token), None).await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_a_malformed_session_cookie_and_keeps_serving_the_next_upgrade() {
    let s = start(StartOptions::default()).await;
    assert_eq!(open(&s.url, Some("%E0%A4%A"), None).await.err(), Some(401));
    let mut ok = connect(&s).await;
    ok.next("welcome").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn caps_the_sockets_one_account_holds_open_and_frees_a_slot_when_one_closes() {
    let s = start(StartOptions::default()).await;
    let mut tabs = Vec::new();
    for _ in 0..3 {
        let mut c = connect(&s).await;
        c.next("welcome").await;
        tabs.push(c);
    }
    assert_eq!(open(&s.url, Some(&s.token), None).await.err(), Some(429));
    let mut first = tabs.remove(0);
    first.socket.close(None).await.unwrap();
    let _ = first.close_code().await;
    // The slot frees once the server has seen the close.
    for _ in 0..40 {
        if s.realtime.socket_count() < 3 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(open(&s.url, Some(&s.token), None).await.is_ok());
}

// ---------------------------------------------------------------------------------- limits

#[tokio::test(flavor = "multi_thread")]
async fn closes_a_socket_that_sends_a_frame_over_max_payload_and_stays_up() {
    let s = start(StartOptions::default()).await;
    let mut c = connect(&s).await;
    c.next("welcome").await;
    let big = "x".repeat(limits().max_payload_bytes + 1);
    let _ = c.socket.send(Message::Text(big.into())).await;
    let code = c.close_code().await;
    assert_ne!(code, 1000, "closed as too big, not normally");
    let mut next = connect(&s).await;
    next.next("welcome").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn closes_a_socket_that_floods_it_with_messages_as_too_many_requests() {
    let s = start(StartOptions::default()).await;
    let mut c = connect(&s).await;
    c.next("welcome").await;
    for _ in 0..=limits().message_burst {
        c.send(json!({ "type": "watch", "ids": [] })).await;
    }
    assert_eq!(c.close_code().await, WS_CLOSE_TOO_MANY_REQUESTS);
}

#[tokio::test(flavor = "multi_thread")]
async fn caps_a_realms_orders_waiting_for_the_next_tick_and_takes_more_once_it_ran() {
    let mut l = limits();
    l.pending_orders_per_realm = 2;
    l.message_burst = 50;
    let s = start(StartOptions { limits: l, ..StartOptions::default() }).await;
    let mut c = connect(&s).await;
    c.next("welcome").await;
    let order = |id: &str| json!({ "type": "order", "requestId": id, "order": { "kind": "wait", "ticks": 1 } });
    c.send(order("o1")).await;
    c.send(order("o2")).await;
    c.send(order("o3")).await;
    assert_eq!(c.next("ack").await["requestId"], "o1");
    assert_eq!(c.next("ack").await["requestId"], "o2");
    let refused = c.next("rejected").await;
    assert_eq!(
        refused,
        json!({ "type": "rejected", "requestId": "o3", "reason": "too many orders waiting" })
    );
    s.tick().await;
    assert_eq!(s.applied.lock().unwrap().len(), 2);
    c.send(order("o4")).await;
    assert_eq!(c.next("ack").await["requestId"], "o4");
}

// ----------------------------------------------------------------- protocol version (ADR 0034)

/// Connects naming protocol version `v`, or none.
async fn connect_speaking(s: &Server, v: Option<u32>) -> Client {
    let url = v.map_or_else(|| s.base.clone(), |v| format!("{}?v={v}", s.base));
    open(&url, Some(&s.token), None).await.unwrap_or_else(|status| panic!("refused: {status}"))
}

/// The next data frame's JSON as sent, waiting up to 2 s.
async fn raw_next(c: &mut Client) -> (Value, String) {
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(2), c.socket.next())
            .await
            .expect("a message")
            .expect("open")
            .unwrap();
        if let Some(got) = json_of(&mut c.frames, &msg) {
            return got;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn sends_a_new_client_a_large_welcome_gzipped_and_a_small_message_as_text() {
    // The same world twice: under the threshold the welcome goes as text; over it, gzipped.
    let plain = start(StartOptions::default()).await;
    let (_, as_text) = raw_next(&mut connect(&plain).await).await;
    // A low threshold: this test's welcome is a few KB, an order's ack a few dozen bytes.
    let mut l = limits();
    l.compress_over_bytes = 300;
    let s = start(StartOptions { limits: l, ..StartOptions::default() }).await;
    assert!(as_text.len() > 300, "the welcome is {} bytes", as_text.len());
    let mut new = connect(&s).await;
    let (welcome, gunzipped) = raw_next(&mut new).await;
    assert_eq!(welcome["type"], "welcome");
    assert_eq!(new.frames, vec![("welcome".to_owned(), true)]);
    assert_eq!(gunzipped, as_text, "the binary frame gunzips to the JSON sent as text");
    new.send(
        json!({ "type": "order", "requestId": "o1", "order": { "kind": "wait", "ticks": 1 } }),
    )
    .await;
    new.next("ack").await;
    assert_eq!(new.frames.last(), Some(&("ack".to_owned(), false)));
}

#[tokio::test(flavor = "multi_thread")]
async fn closes_a_client_older_than_the_server_serves_with_the_updated_code() {
    let s = start(StartOptions::default()).await;
    // A tab from before protocol versions names none; one from before T99.8 names 1.
    for v in [None, Some(1), MIN_PROTOCOL_VERSION.checked_sub(1)] {
        let mut c = connect_speaking(&s, v).await;
        assert_eq!(c.close_code().await, WS_CLOSE_UPDATED, "version {v:?}");
    }
    connect_speaking(&s, Some(MIN_PROTOCOL_VERSION)).await.next("welcome").await;
}

/// The client takes its protocol version and close codes from the generated constants
/// (`client_constants`), which the staleness test keeps equal to the server's.
#[test]
fn the_client_speaks_the_servers_protocol_version_and_knows_its_close_code() {
    // Where the client uses them, it imports them from the generated constants.
    let web = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/web/src/");
    let uses = [
        ("world/useWorld.ts", "PROTOCOL_VERSION"),
        ("world/socket-frames.ts", "WS_CLOSE_UPDATED"),
        ("world/socket-frames.ts", "WS_CLOSE_RELOAD"),
    ];
    for (file, name) in uses {
        let text = std::fs::read_to_string(format!("{web}{file}")).unwrap().replace("\r\n", "\n");
        let from_generated = text
            .split("import ")
            .filter(|i| i.contains("} from '@csp/shared-types'"))
            .any(|i| i.split("} from").next().is_some_and(|names| names.contains(name)));
        assert!(from_generated, "{file} does not take {name} from the generated constants");
    }
    let constants = csp_server::client_constants::constants_text();
    assert!(constants.contains(&format!("export const PROTOCOL_VERSION = {PROTOCOL_VERSION};")));
    assert!(constants.contains(&format!("export const WS_CLOSE_UPDATED = {WS_CLOSE_UPDATED};")));
    assert!(constants.contains(&format!("export const WS_CLOSE_RELOAD = {WS_CLOSE_RELOAD};")));
}

// --------------------------------------------------------------------------------- the world

#[tokio::test(flavor = "multi_thread")]
async fn welcomes_a_logged_in_player_then_sends_only_changes() {
    let s = start(StartOptions::default()).await;
    let mut c = connect(&s).await;
    let welcome = c.next("welcome").await;
    assert_eq!(welcome["account"], json!({ "name": "Daniel", "isAdmin": true }));
    assert_eq!(welcome["tick"], 0);
    assert_eq!(welcome["map"], json!({ "seed": 1, "size": 128 }));
    // The view starts with the Leader, as the realm has no city.
    assert_eq!(
        welcome["home"],
        json!({ "realmId": "r1", "leaderId": "a1", "heirId": null, "realmName": "Ironvale", "cityId": null, "x": 10.0, "y": 10.0 })
    );
    let ids: Vec<&str> =
        welcome["entities"].as_array().unwrap().iter().map(|e| e["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["a1", "a2"]);
    // Explored terrain: what the residents see, not the whole map.
    let explored = counts_of(&welcome["exploredCounts"]).len();
    assert!(explored > 0 && explored < 16, "{explored}");
    assert_eq!(welcome["events"], json!([]));
    assert_eq!(welcome["horseOffer"], true);
    assert_eq!(welcome["waypoints"], json!([]));
    assert_eq!(welcome["firstDay"], json!({ "done": [], "dismissed": false }));

    s.broadcast().await;
    let tick = c.next("tick").await;
    assert_eq!(
        tick,
        json!({ "type": "tick", "tick": 0, "explored": [], "events": [], "changed": [], "gone": [] })
    );

    // A resident moves: only they go out; one leaves sight, and is gone.
    s.world(|w| {
        w.residents[1].x = 13.0;
    })
    .await;
    s.broadcast().await;
    let tick = c.next("tick").await;
    let changed: Vec<&str> =
        tick["changed"].as_array().unwrap().iter().map(|e| e["id"].as_str().unwrap()).collect();
    assert_eq!(changed, ["a2"]);
    s.world(|w| {
        w.residents.retain(|r| r.id != "a2");
    })
    .await;
    s.broadcast().await;
    assert_eq!(c.next("tick").await["gone"], json!(["a2"]));
}

#[tokio::test(flavor = "multi_thread")]
async fn sends_each_tab_the_same_and_welcomes_a_tab_that_connects_between_ticks_in_full() {
    let s = start(StartOptions::default()).await;
    let mut a = connect(&s).await;
    a.next("welcome").await;
    s.world(|w| w.residents[0].x = 11.0).await;
    s.tick().await;
    let first = a.next("tick").await;
    let mut b = connect(&s).await;
    let welcome = b.next("welcome").await;
    assert_eq!(welcome["entities"].as_array().unwrap().len(), 2);
    s.world(|w| w.residents[0].x = 12.0).await;
    s.tick().await;
    let (ta, tb) = (a.next("tick").await, b.next("tick").await);
    assert_eq!(ta, tb);
    assert!(first["changed"].as_array().unwrap().iter().any(|e| e["id"] == "a1"));
}

#[tokio::test(flavor = "multi_thread")]
async fn founds_nothing_on_connect_a_player_without_a_realm_names_it_and_their_leader_first() {
    let s = start(StartOptions { realm: false, ..StartOptions::default() }).await;
    let mut c = connect(&s).await;
    let founding = c.next("founding").await;
    assert_eq!(founding["account"], json!({ "name": "Daniel", "isAdmin": true }));
    let suggested = founding["leaderName"].as_str().unwrap();
    assert!(!suggested.is_empty() && suggested.chars().all(char::is_alphanumeric), "{suggested}");
    assert_eq!(s.world(|w| (w.realms.len(), w.cities.len())).await, (0, 0));
    // Nothing to order around yet.
    c.send(json!({ "type": "order", "requestId": "o1", "order": { "kind": "wait", "ticks": 1 } }))
        .await;
    assert_eq!(
        c.next("rejected").await,
        json!({ "type": "rejected", "requestId": "o1", "reason": "no realm yet" })
    );

    let welcome = found(&mut c).await;
    let (realm, leader, cities) = s
        .world(|w| {
            let realm = w.realms[0].clone();
            let leader = w.residents.iter().find(|r| r.id == realm.leader_id).unwrap().name.clone();
            (realm, leader, w.cities.len())
        })
        .await;
    assert_eq!((realm.name.as_deref(), leader.as_str(), cities), (Some("Ironvale"), "Brann", 1));
    assert_eq!(welcome["home"]["realmId"], json!(realm.id));
    assert_eq!(welcome["home"]["leaderId"], json!(realm.leader_id));
    // The log names the Leader as founded.
    assert_eq!(welcome["events"][0]["kind"], "founded");
    assert_eq!(welcome["events"][0]["name"], "Brann");
    // Founded once: asking again changes nothing.
    c.send(json!({ "type": "found", "requestId": "f2", "realmName": "X", "leaderName": "Y" }))
        .await;
    c.send(json!({ "type": "order", "requestId": "o2", "order": { "kind": "fly" } })).await;
    assert_eq!(c.next("rejected").await["requestId"], "o2");
    let realms = s.world(|w| w.realms.iter().map(|r| r.name.clone()).collect::<Vec<_>>()).await;
    assert_eq!(realms, [Some("Ironvale".to_string())]);
}

/// Founds Daniel's realm "Ironvale" with Leader Brann from a socket waiting to; the welcome.
async fn found(c: &mut Client) -> Value {
    let names = json!({ "type": "found", "requestId": "f1", "realmName": "  Ironvale ", "leaderName": " Brann  " });
    c.send(names).await;
    c.next("welcome").await
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_to_found_with_an_empty_or_too_long_name() {
    let s = start(StartOptions { realm: false, ..StartOptions::default() }).await;
    let mut c = connect(&s).await;
    c.next("founding").await;
    let too_long = "x".repeat(31);
    let tries = [
        (json!("   "), json!("Brann"), "Realm name: needs a name"),
        (json!(too_long), json!("Brann"), "Realm name: at most 30 characters"),
        (json!("Ironvale"), json!(""), "Leader name: needs a name"),
        (json!("Ironvale"), json!("y".repeat(31)), "Leader name: at most 30 characters"),
        (json!(7), json!("Brann"), "Realm name: needs a name"),
    ];
    for (i, (realm_name, leader_name, reason)) in tries.into_iter().enumerate() {
        let id = format!("f{i}");
        c.send(json!({ "type": "found", "requestId": id, "realmName": realm_name, "leaderName": leader_name }))
            .await;
        assert_eq!(
            c.next("rejected").await,
            json!({ "type": "rejected", "requestId": id, "reason": reason })
        );
    }
    assert_eq!(s.world(|w| (w.realms.len(), w.cities.len())).await, (0, 0));
    // Exactly the longest name is fine.
    let longest = "z".repeat(30);
    c.send(json!({ "type": "found", "requestId": "ok", "realmName": longest, "leaderName": "B" }))
        .await;
    c.next("welcome").await;
    assert_eq!(s.world(|w| w.realms[0].name.clone()).await, Some(longest));
}

#[tokio::test(flavor = "multi_thread")]
async fn sends_what_left_sight_as_last_seen_and_drops_it_when_back_in_sight() {
    let s = start(StartOptions { realm: false, ..StartOptions::default() }).await;
    let mut first = connect(&s).await;
    first.next("founding").await;
    found(&mut first).await;
    s.tick().await;
    first.next("tick").await;
    // Everyone walks far off: the city leaves sight and comes back as Last seen.
    let homes = s
        .world(|w| {
            let homes: Vec<(f64, f64)> = w.residents.iter().map(|r| (r.x, r.y)).collect();
            for r in &mut w.residents {
                r.x = (r.x + f64::from(CITY_MAP) / 2.0) % f64::from(CITY_MAP);
                r.order = None;
            }
            homes
        })
        .await;
    s.tick().await;
    let away = first.next("tick").await;
    let (city, hall) =
        s.world(|w| (w.cities[0].id.clone(), w.cities[0].town_hall_id.clone())).await;
    let ids = |v: &Value| -> Vec<String> {
        v.as_array().unwrap().iter().map(|e| e["id"].as_str().unwrap().to_owned()).collect()
    };
    assert!(away["gone"].as_array().unwrap().contains(&json!(hall)), "{away}");
    let remembered = ids(&away["lastSeen"]["changed"]);
    assert!(remembered.contains(&hall) && remembered.contains(&city), "{remembered:?}");
    // A new connection gets it in the welcome, apart from what is in sight.
    let mut second = connect(&s).await;
    let welcome = second.next("welcome").await;
    assert!(ids(&welcome["lastSeen"]).contains(&hall));
    assert!(!ids(&welcome["entities"]).contains(&hall));
    // Back home: in sight again, no longer Last seen.
    s.world(move |w| {
        for (r, (x, y)) in w.residents.iter_mut().zip(homes) {
            (r.x, r.y) = (x, y);
        }
    })
    .await;
    s.tick().await;
    let back = first.next("tick").await;
    assert!(ids(&back["changed"]).contains(&hall));
    assert!(back["lastSeen"]["gone"].as_array().unwrap().contains(&json!(hall)));
}

#[tokio::test(flavor = "multi_thread")]
async fn sends_every_tab_of_a_realm_the_same_last_seen_tick_for_tick() {
    let s = start(StartOptions { realm: false, ..StartOptions::default() }).await;
    let mut first = connect(&s).await;
    first.next("founding").await;
    found(&mut first).await;
    let mut second = connect(&s).await;
    second.next("welcome").await;
    // Everyone walks far off and back, twice: the city leaves sight, comes back, leaves again.
    let mut sent = 0;
    for by in [0.0, 0.5, 0.5, 0.0, 0.5, 0.0, 0.5, 0.5] {
        s.world(move |w| {
            for r in &mut w.residents {
                r.x = (r.x + by * f64::from(CITY_MAP)) % f64::from(CITY_MAP);
                r.order = None;
            }
        })
        .await;
        s.tick().await;
        let (a, b) = (first.next("tick").await, second.next("tick").await);
        assert_eq!(a["lastSeen"], b["lastSeen"], "tick {}", a["tick"]);
        sent += usize::from(!a["lastSeen"].is_null());
    }
    assert!(sent >= 3, "{sent} ticks sent Last seen");
}

#[tokio::test(flavor = "multi_thread")]
async fn sends_the_player_their_alliance_matters_on_connect_and_again_only_when_they_change() {
    let s = start(StartOptions::default()).await;
    let mut c = connect(&s).await;
    let welcome = c.next("welcome").await;
    let none = json!([]);
    assert_eq!(
        welcome["diplomacy"],
        json!({
            "alliance": null,
            "invitations": none,
            "realmsInSight": none,
            "contracts": none,
            "demands": none,
            "knownRealms": none,
            "knownNpcOrgs": [{ "realmId": "trade-org", "realm": "the Trade Organization" }],
            "directOffers": none,
            "directOfferRealms": none,
            "deliveries": none,
            "standings": none,
            "joinRequests": none,
            "directives": none,
            // These test worlds have no Trade Org HQ.
            "noCaravans": true,
        })
    );
    s.broadcast().await;
    assert!(c.next("tick").await.get("diplomacy").is_none());
    s.world(|w| {
        let north = json!({
            "id": "alliance1", "name": "North", "leaderId": "r1",
            "members": [{ "realmId": "r1", "joinedAt": 0, "leaving": null }],
            "invites": [], "army": [],
        });
        w.alliances.push(serde_json::from_value(north).unwrap());
    })
    .await;
    s.broadcast().await;
    let tick = c.next("tick").await;
    assert_eq!(tick["diplomacy"]["alliance"]["name"], "North");
    assert_eq!(tick["diplomacy"]["alliance"]["leaderId"], "r1");
    s.broadcast().await;
    assert!(c.next("tick").await.get("diplomacy").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn sends_the_region_map_whole_when_territory_is_worked_out_then_the_chunks_explored() {
    let s = start(StartOptions { realm: false, ..StartOptions::default() }).await;
    let mut c = connect(&s).await;
    c.next("founding").await;
    let welcome = found(&mut c).await;
    // Territory is worked out on the first tick after a start: nothing to show yet.
    assert_eq!(welcome["region"], Value::Null);
    let explored = counts_of(&welcome["exploredCounts"])[0].0 as usize;
    let (tick, realm) = s
        .game
        .run(|g, _| {
            g.territory.update(&g.world, &g.terrain);
            (g.world.tick, g.world.realms[0].id.clone())
        })
        .await
        .unwrap();
    s.broadcast().await;
    let whole = c.next("tick").await;
    assert_eq!(whole["region"]["tick"], json!(tick));
    assert_eq!(whole["region"]["whole"], json!(true));
    let sent: Vec<&Value> = whole["region"]["chunks"].as_array().unwrap().iter().collect();
    assert!(!sent.is_empty());
    assert!(sent.iter().all(|c| c["runs"].as_array().is_some_and(|r| !r.is_empty())));
    let holders: Vec<&Value> = whole["region"]["holders"].as_array().unwrap().iter().collect();
    assert_eq!(holders.len(), 1);
    assert_eq!((&holders[0]["id"], &holders[0]["name"]), (&json!(realm), &json!("Ironvale")));
    assert_eq!(holders[0]["alliance"], Value::Null);
    // Only once: the next tick has nothing new for it.
    s.broadcast().await;
    assert!(c.next("tick").await.get("region").is_none());
    // Explored terrain grew in a chunk where what the Player sees stays the same: nothing goes out.
    let grown = [(s.user_id as u64, [explored].into_iter().collect())].into_iter().collect();
    s.broadcast_grown(grown).await;
    assert!(c.next("tick").await.get("region").is_none());
    // Territory worked out again with nothing changed: nothing goes out either.
    s.game
        .run(|g, _| {
            g.world.tick += 1;
            g.territory.current = Some(compute_territory(&g.world, g.terrain.size));
        })
        .await
        .unwrap();
    s.broadcast().await;
    assert!(c.next("tick").await.get("region").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn answers_orders_with_an_ack_or_a_rejection() {
    let s = start(StartOptions::default()).await;
    let mut c = connect(&s).await;
    c.next("welcome").await;
    c.send(json!({ "type": "order", "requestId": "r1", "order": { "kind": "wait", "ticks": 3 } }))
        .await;
    assert_eq!(c.next("ack").await, json!({ "type": "ack", "requestId": "r1" }));
    c.send(json!({ "type": "order", "requestId": "r2", "order": { "kind": "fly" } })).await;
    assert_eq!(
        c.next("rejected").await,
        json!({ "type": "rejected", "requestId": "r2", "reason": "unknown order: fly" })
    );
    c.send(json!({ "type": "order", "requestId": "r3", "order": { "kind": "wait" } })).await;
    assert_eq!(c.next("rejected").await["reason"], "ticks must be a number");
    for kind in ["constructor", "toString", "__proto__"] {
        c.send(json!({ "type": "order", "requestId": "r4", "order": { "kind": kind } })).await;
        assert_eq!(c.next("rejected").await["reason"], format!("unknown order: {kind}"));
    }
    c.socket.send(Message::Text("{ not json".into())).await.unwrap();
    assert_eq!(
        c.next("rejected").await,
        json!({ "type": "rejected", "requestId": "", "reason": "not JSON" })
    );
    // Applied on the next tick, not before.
    assert!(s.applied.lock().unwrap().is_empty());
    s.tick().await;
    assert_eq!(*s.applied.lock().unwrap(), [json!({ "ticks": 3 })]);
}

#[tokio::test(flavor = "multi_thread")]
async fn answers_a_message_whose_handling_panics_reports_it_and_keeps_the_socket_open() {
    let s = start(StartOptions::default()).await;
    let mut c = connect(&s).await;
    c.next("welcome").await;
    c.send(json!({ "type": "order", "requestId": "b1", "order": { "kind": "broken" } })).await;
    assert_eq!(
        c.next("rejected").await,
        json!({ "type": "rejected", "requestId": "b1", "reason": "server error" })
    );
    let errors = s.errors.lock().unwrap().clone();
    assert_eq!(errors.len(), 1);
    assert!(errors[0].0.contains("a bug in this order's check"));
    assert_eq!(errors[0].1, s.user_id);
    c.send(json!({ "type": "order", "requestId": "w1", "order": { "kind": "wait", "ticks": 1 } }))
        .await;
    assert_eq!(c.next("ack").await["requestId"], "w1");
}

#[tokio::test(flavor = "multi_thread")]
async fn sends_each_player_only_their_own_realm_events_each_once_and_the_log_on_connect() {
    let s = start(StartOptions::default()).await;
    let user = s.user_id as u64;
    s.world(move |w| {
        csp_sim::events::record_player_event(w, user, hungry());
        csp_sim::events::record_player_event(w, user + 1, hungry());
    })
    .await;
    let mut c = connect(&s).await;
    let welcome = c.next("welcome").await;
    assert_eq!(welcome["events"].as_array().unwrap().len(), 1);
    s.world(move |w| csp_sim::events::record_player_event(w, user, hungry())).await;
    s.tick().await;
    assert_eq!(c.next("tick").await["events"].as_array().unwrap().len(), 1);
    s.tick().await;
    assert_eq!(c.next("tick").await["events"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn offers_the_horses_on_connect_and_says_once_when_they_are_claimed_and_offered_again() {
    let s = start(StartOptions::default()).await;
    let user = s.user_id as u64;
    let mut c = connect(&s).await;
    assert_eq!(c.next("welcome").await["horseOffer"], true);
    s.world(move |w| w.horse_offers_claimed.push(user)).await;
    s.tick().await;
    assert_eq!(c.next("tick").await["horseOffer"], false);
    s.tick().await;
    assert!(c.next("tick").await.get("horseOffer").is_none());
    s.world(|w| w.horse_offers_claimed.clear()).await;
    s.tick().await;
    assert_eq!(c.next("tick").await["horseOffer"], true);
}

#[tokio::test(flavor = "multi_thread")]
async fn sends_the_new_leader_and_the_realm_name_once_they_change() {
    let s = start(StartOptions::default()).await;
    let mut c = connect(&s).await;
    c.next("welcome").await;
    s.world(|w| {
        w.realms[0].leader_id = "a2".into();
        w.realms[0].name = Some("Ironvale".into());
    })
    .await;
    s.tick().await;
    let tick = c.next("tick").await;
    assert_eq!(tick["leaderId"], "a2");
    assert!(tick.get("realmName").is_none(), "the name did not change");
    s.tick().await;
    assert!(c.next("tick").await.get("leaderId").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn sends_each_player_only_their_own_waypoints_when_they_change() {
    let s = start(StartOptions::default()).await;
    let user = s.user_id as u64;
    let mut c = connect(&s).await;
    c.next("welcome").await;
    let waypoint: csp_shared::world::Waypoint =
        serde_json::from_value(json!({ "id": "w1", "name": "Ford", "x": 3, "y": 4 })).unwrap();
    let (mine, theirs) = (waypoint.clone(), waypoint);
    s.world(move |w| {
        w.waypoints.insert(user, vec![mine]);
        w.waypoints.insert(user + 1, vec![theirs]);
    })
    .await;
    s.tick().await;
    assert_eq!(c.next("tick").await["waypoints"].as_array().unwrap().len(), 1);
    s.tick().await;
    assert!(c.next("tick").await.get("waypoints").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn ticks_the_first_day_card_as_the_player_claims_their_horses_and_gives_an_order_in_every_tab(
) {
    let s = start(StartOptions::default()).await;
    s.conn().execute("UPDATE users SET first_day_dismissed = 0", []).unwrap();
    let mut a = connect(&s).await;
    a.next("welcome").await;
    let mut b = connect(&s).await;
    b.next("welcome").await;
    a.send(json!({ "type": "order", "requestId": "c1", "order": { "kind": "claimHorses", "ticks": 0 } })).await;
    a.next("ack").await;
    let card =
        json!({ "type": "firstDay", "firstDay": { "done": ["claimHorses"], "dismissed": false } });
    assert_eq!(a.next("firstDay").await, card);
    assert_eq!(b.next("firstDay").await, card);
    a.send(json!({ "type": "order", "requestId": "c2", "order": { "kind": "wait", "ticks": 1, "residentId": "a1" } })).await;
    a.next("ack").await;
    assert_eq!(a.next("firstDay").await["firstDay"]["done"], json!(["claimHorses", "giveOrder"]));
    // Ticked already: nothing more is sent.
    a.send(json!({ "type": "order", "requestId": "c3", "order": { "kind": "claimHorses", "ticks": 0 } })).await;
    a.next("ack").await;
    assert!(a.quiet().await);
}

#[tokio::test(flavor = "multi_thread")]
async fn sends_nothing_of_a_watched_resident_running_no_script_beyond_once() {
    let s = start(StartOptions::default()).await;
    let mut c = connect(&s).await;
    c.next("welcome").await;
    c.send(json!({ "type": "watch", "ids": ["a1", 7, "nobody"] })).await;
    assert_eq!(
        c.next("scriptMemory").await,
        json!({ "type": "scriptMemory", "id": "a1", "memory": null })
    );
    assert_eq!(c.next("scriptRun").await, json!({ "type": "scriptRun", "id": "a1", "run": null }));
    assert_eq!(c.next("scriptMemory").await["id"], "nobody");
    assert_eq!(c.next("scriptRun").await["id"], "nobody");
    // The Player's own resident has a log, an empty one; nobody's is null.
    assert_eq!(c.next("scriptLog").await, json!({ "type": "scriptLog", "id": "a1", "lines": [] }));
    assert_eq!(
        c.next("scriptLog").await,
        json!({ "type": "scriptLog", "id": "nobody", "lines": null })
    );
    s.tick().await;
    c.next("tick").await;
    assert!(c.quiet().await, "unchanged, so not sent again");
}

// ----------------------------------------------------------------------------- watching a city

/// Puts cities on the map: the Player's "home" and the stranger r2's "near" in sight of a1 (10, 10),
/// and r2's "far" out of it.
async fn with_cities(s: &Server) {
    s.world(|w| {
        for (id, realm, x) in [("home", "r1", 20.0), ("near", "r2", 40.0), ("far", "r2", 74.0)] {
            let hall = format!("{id}-hall");
            w.cities.push(
                serde_json::from_value(json!({
                    "id": id, "name": id, "realmId": realm, "townHallId": hall,
                }))
                .unwrap(),
            );
            w.buildings.push(
                serde_json::from_value(json!({
                    "id": hall, "kind": "townHall", "cityId": id, "x": x, "y": x,
                }))
                .unwrap(),
            );
        }
    })
    .await;
}

async fn watch(c: &mut Client, city_id: Value) -> Value {
    c.send(json!({ "type": "watchCity", "cityId": city_id })).await;
    c.next("watching").await
}

#[tokio::test(flavor = "multi_thread")]
async fn watches_a_city_of_the_players_or_in_their_sight_one_at_a_time_and_refuses_any_other() {
    let s = start(StartOptions::default()).await;
    with_cities(&s).await;
    let mut c = connect(&s).await;
    c.next("welcome").await;
    let watched = || s.realtime.watched_cities().into_iter().collect::<Vec<_>>();
    assert_eq!(watch(&mut c, json!("home")).await, json!({ "type": "watching", "cityId": "home" }));
    assert_eq!(watched(), ["home"]);
    assert_eq!(watch(&mut c, json!("near")).await["cityId"], "near");
    assert_eq!(watched(), ["near"]);
    // A city out of sight, like one there is none of: refused, and the Player watches none.
    for city in ["far", "nowhere"] {
        let refused = watch(&mut c, json!(city)).await;
        assert_eq!((&refused["cityId"], &refused["ended"]), (&Value::Null, &json!(city)));
        assert_eq!(refused["reason"], csp_sim::queries::reach::NOT_IN_SIGHT);
        assert!(watched().is_empty());
    }
    watch(&mut c, json!("home")).await;
    assert_eq!(watch(&mut c, Value::Null).await, json!({ "type": "watching", "cityId": null }));
    assert!(watched().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn watching_ends_when_the_city_leaves_sight_and_stays_on_the_players_own() {
    let s = start(StartOptions::default()).await;
    with_cities(&s).await;
    let mut c = connect(&s).await;
    c.next("welcome").await;
    watch(&mut c, json!("near")).await;
    s.tick().await;
    c.next("tick").await;
    let watched = s.game.run(|g, _| g.scratch.watched.clone()).await.unwrap();
    assert_eq!(watched.into_iter().collect::<Vec<_>>(), ["near"], "the tick knows what is watched");

    let away = |w: &mut WorldState| {
        for r in &mut w.residents {
            (r.x, r.y) = (100.0, 5.0);
        }
    };
    s.world(away).await;
    s.broadcast().await;
    assert_eq!(
        c.next("watching").await,
        json!({
            "type": "watching", "cityId": null, "ended": "near",
            "reason": csp_sim::queries::reach::NOT_IN_SIGHT,
        })
    );
    assert!(s.realtime.watched_cities().is_empty());

    watch(&mut c, json!("home")).await;
    s.broadcast().await;
    assert_eq!(s.realtime.watched_cities().len(), 1, "their own, seen or not");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_player_watches_one_city_whatever_tab_asked_last_and_none_once_gone() {
    let s = start(StartOptions::default()).await;
    with_cities(&s).await;
    let mut a = connect(&s).await;
    a.next("welcome").await;
    let mut b = connect(&s).await;
    b.next("welcome").await;
    watch(&mut a, json!("home")).await;
    watch(&mut b, json!("home")).await;
    assert!(a.quiet().await, "two tabs in the same city");
    watch(&mut b, json!("near")).await;
    let told = a.next("watching").await;
    assert_eq!((&told["cityId"], &told["ended"]), (&Value::Null, &json!("home")));
    assert!(told["reason"].as_str().is_some_and(|r| r.contains("another tab")), "{told}");
    assert_eq!(s.realtime.watched_cities().into_iter().collect::<Vec<_>>(), ["near"]);

    b.socket.close(None).await.unwrap();
    for _ in 0..40 {
        if s.realtime.watched_cities().is_empty() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("still watched after the socket closed");
}

/// The Player is sent what a resting city holds as its days are added; entering it wakes it within
/// a tick, and once they are gone it rests again (`CONTEXT.md`: Watching, Resting city).
#[tokio::test(flavor = "multi_thread")]
async fn a_resting_city_shows_its_days_and_is_awake_while_its_player_watches_it() {
    let s = start(StartOptions::default()).await;
    with_cities(&s).await;
    s.world(|w| {
        for r in &mut w.residents {
            (r.x, r.y) = (100.0, 5.0);
        }
        // The Player's one at home there sees it.
        let at_home = w.residents.iter_mut().find(|r| r.owner.as_deref() == Some("r1")).unwrap();
        (at_home.x, at_home.y, at_home.city_id) = (20.0, 20.0, Some("home".into()));
        let stood = [(at_home.id.clone(), Tile { x: 20.0, y: 20.0 })].into_iter().collect();
        // Its first day is over in this tick.
        let since = w.tick;
        w.tick += TICKS_PER_GAME_DAY as u64;
        let mut day = MeasuredDay {
            from: 0,
            to: 0,
            adds: CityCount::default(),
            least: Default::default(),
            standing: 1,
            sites: 0,
            stood,
        };
        let adds = BuildingCount { stock: Stock::from([(Good::Wood, 6.0)]), ..Default::default() };
        day.adds.buildings.insert("home-hall".into(), adds);
        let rest = Resting {
            since,
            days: 0,
            until: u64::MAX,
            day,
            buildings: vec!["home-hall".into()],
            piles: vec![],
            horses: vec![],
            carriages: vec![],
        };
        w.city_rests.insert("home".into(), CityRest::Resting(rest));
        w.rest_changes += 1;
        let hall = w.buildings.iter_mut().find(|b| b.id == "home-hall").unwrap();
        hall.stock = Some(Stock::from([(Good::Wood, 10.0)]));
    })
    .await;
    let rests = || s.world(|w| matches!(w.city_rests.get("home"), Some(CityRest::Resting(_))));
    let mut c = connect(&s).await;
    let wood = |entities: &Value| {
        let hall = entities.as_array().unwrap().iter().find(|e| e["id"] == "home-hall");
        hall.map(|b| b["stock"]["wood"].clone())
    };
    assert_eq!(wood(&c.next("welcome").await["entities"]), Some(json!(10.0)));
    // The day is added last in a tick, after what is in sight was worked out: the next one says so.
    s.tick().await;
    s.tick().await;
    let said = [c.next("tick").await, c.next("tick").await];
    assert_eq!(said.iter().find_map(|m| wood(&m["changed"])), Some(json!(16.0)));
    assert!(rests().await, "a day added wakes nobody");

    watch(&mut c, json!("home")).await;
    s.tick().await;
    assert!(!rests().await, "awake within a tick");
    s.tick().await;
    assert!(!rests().await, "and while it is watched");

    c.socket.close(None).await.unwrap();
    for _ in 0..40 {
        s.tick().await;
        if rests().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("awake with its Player offline");
}

// ---------------------------------------------------------------------------------- sessions

#[tokio::test(flavor = "multi_thread")]
async fn closes_the_socket_of_a_session_logged_out_and_keeps_the_accounts_other_sessions() {
    let s = start(StartOptions::default()).await;
    let other = create_session(&s.conn(), s.user_id, now_ms()).unwrap();
    let mut a = connect(&s).await;
    a.next("welcome").await;
    let mut b = open(&s.url, Some(&other), None).await.unwrap();
    b.next("welcome").await;
    delete_session(&s.conn(), &s.token, Some(s.realtime.as_ref())).unwrap();
    assert_eq!(a.close_code().await, WS_CLOSE_LOGGED_OUT);
    s.tick().await;
    b.next("tick").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn closes_every_socket_of_an_account_whose_password_an_admin_reset() {
    let s = start(StartOptions::default()).await;
    let mut a = connect(&s).await;
    a.next("welcome").await;
    csp_server::auth::reset_password(
        &s.conn(),
        Some("Daniel"),
        Some("another password"),
        Some(s.realtime.as_ref()),
    )
    .unwrap();
    assert_eq!(a.close_code().await, WS_CLOSE_LOGGED_OUT);
}

#[tokio::test(flavor = "multi_thread")]
async fn closes_the_socket_of_a_session_that_ended_on_the_next_check() {
    let s = start(StartOptions::default()).await;
    let mut a = connect(&s).await;
    a.next("welcome").await;
    // Gone some other way than logout: the socket stays until the next check, a minute on.
    s.conn().execute("DELETE FROM sessions WHERE token_hash = ?1", [hash_token(&s.token)]).unwrap();
    s.tick().await;
    a.next("tick").await;
    let rt = Arc::clone(&s.realtime);
    s.game
        .run(move |g, _| {
            let grown = Default::default();
            let explored = g.explored.lock().unwrap();
            let view = TickView { territory: g.territory.current.as_ref(), explored: &explored };
            let now = now_ms() + 61_000;
            rt.broadcast_tick(&g.world, &g.terrain, &mut g.scratch, &grown, view, now);
        })
        .await;
    assert_eq!(a.close_code().await, WS_CLOSE_LOGGED_OUT);
}

/// A realm event, any will do.
fn hungry() -> csp_shared::world::RealmEventWhat {
    csp_shared::world::RealmEventWhat::Hungry { resident_id: "a1".into(), name: "Ada".into() }
}

#[tokio::test(flavor = "multi_thread")]
async fn map_stats_prints_the_bytes_of_the_welcome_the_server_sends_part_by_part() {
    use csp_server::explored::save_explored;
    use csp_server::map_tools::{map_stats, region_held_tiles, WelcomeBytes};
    use csp_server::saves::{save_terrain, save_world};
    let s = start(StartOptions { realm: false, ..StartOptions::default() }).await;
    let mut c = connect(&s).await;
    c.next("founding").await;
    found(&mut c).await;
    s.tick().await;
    // Territory worked out and the world saved, as a running server has it.
    s.game
        .run(|g, conn| {
            g.territory.update(&g.world, &g.terrain);
            save_terrain(conn, g.world.seed, &g.terrain).unwrap();
            save_world(conn, &g.world).unwrap();
            save_explored(conn, &mut g.explored.lock().unwrap(), now_ms()).unwrap();
        })
        .await
        .unwrap();
    let mut second = connect(&s).await;
    let welcome = second.next("welcome").await;
    assert!(welcome["region"]["holders"].as_array().is_some_and(|h| !h.is_empty()));
    let stats = map_stats(&s.conn()).unwrap();
    assert_eq!(stats.len(), 1);
    let daniel = &stats[0];
    assert_eq!((daniel.user_id, daniel.name.as_str()), (s.user_id, "Daniel"));
    assert_eq!(daniel.welcome, WelcomeBytes::of(&welcome));
    let w = daniel.welcome;
    assert_eq!(w.total, welcome.to_string().len());
    assert_eq!(w.explored_chunks + w.entities + w.last_seen + w.region + w.rest, w.total);
    assert_eq!(w.region, welcome["region"].to_string().len());
    assert_eq!(daniel.explored_chunks * 2, welcome["exploredCounts"].as_array().unwrap().len());
    let holders = welcome["region"]["holders"].as_array().unwrap();
    assert_eq!(daniel.region_holders, holders.len());
    assert_eq!(daniel.region_tiles, region_held_tiles(&welcome["region"]));
    assert!(daniel.region_tiles > 0);
    // Nothing was written: the same save, the same explored terrain.
    let saves: i64 =
        s.conn().query_row("SELECT count(*) FROM world_saves", [], |r| r.get(0)).unwrap();
    assert_eq!(saves, 1);
}

/// A list of `encode_explored_counts` as JSON, read back.
fn counts_of(v: &Value) -> Vec<(u32, u16)> {
    let list: Vec<u32> = serde_json::from_value(v.clone()).unwrap();
    csp_shared::chunks::decode_explored_counts(&list)
}

#[tokio::test(flavor = "multi_thread")]
async fn tells_a_client_of_the_counts_version_how_much_of_each_chunk_is_explored_as_it_grows() {
    let s = start(StartOptions::default()).await;
    let user = s.user_id as u64;
    let mut c = connect(&s).await;
    let welcome = c.next("welcome").await;
    assert!(welcome.get("exploredChunks").is_none());
    let explored = s.game.run(move |g, _| g.explored.lock().unwrap().explored_counts(user)).await;
    let sent = counts_of(&welcome["exploredCounts"]);
    assert!(!sent.is_empty());
    assert_eq!(Some(sent.clone()), explored);
    // Every count is the chunk's explored tiles, counted from the bitmap.
    let scanned = s
        .game
        .run(move |g, _| {
            let ex = g.explored.lock().unwrap();
            sent.iter()
                .map(|&(c, _)| {
                    let (cx, cy) = ((c % 4) as i32 * 32, (c / 4) as i32 * 32);
                    let mut n = 0u16;
                    for y in cy..cy + 32 {
                        for x in cx..cx + 32 {
                            n += u16::from(ex.is_explored(user, x, y));
                        }
                    }
                    (c, n)
                })
                .collect::<Vec<_>>()
        })
        .await
        .unwrap();
    assert_eq!(Some(scanned), explored);
    // The Player explores further: the tick tells the grown chunks' new counts.
    let grown =
        s.game.run(move |g, _| g.explored.lock().unwrap().explore(user, 70, 70, 20)).await.unwrap();
    assert!(!grown.is_empty());
    let set: BTreeSet<usize> = grown.iter().map(|&c| c as usize).collect();
    s.broadcast_grown([(user, set)].into_iter().collect()).await;
    let tick = c.next("tick").await;
    let counts = counts_of(&tick["exploredCounts"]);
    assert_eq!(counts.iter().map(|&(c, _)| c).collect::<Vec<_>>(), grown);
    let now = s.game.run(move |g, _| g.explored.lock().unwrap().explored_counts(user)).await;
    for (c, n) in &counts {
        assert!(now.as_ref().unwrap().contains(&(*c, *n)));
    }
    // A tick with nothing grown sends no counts; an older client never gets them.
    s.broadcast().await;
    assert!(c.next("tick").await.get("exploredCounts").is_none());
    let mut old = connect_speaking(&s, Some(COUNTS_FROM_VERSION - 1)).await;
    let welcome = old.next("welcome").await;
    assert!(welcome.get("exploredCounts").is_none());
    assert!(welcome["exploredChunks"].as_array().is_some_and(|l| !l.is_empty()));
}

// ------------------------------------------------------------------------------- checkpoints

/// Restoring a checkpoint swaps the world whole (`CONTEXT.md`: Creative mode): every open tab is
/// told to reload, and one that connects again is welcomed into the restored world.
#[tokio::test(flavor = "multi_thread")]
async fn tells_every_socket_to_reload_when_a_checkpoint_is_restored() {
    let s = start(StartOptions::default()).await;
    let mut a = connect(&s).await;
    a.next("welcome").await;
    let mut b = connect(&s).await;
    b.next("welcome").await;
    let saved = s.game.run(|g, _| g.world.clone()).await.unwrap();
    let saved_tick = saved.tick;
    s.tick().await;
    s.tick().await;
    let restored = s.game.run(move |g, conn| g.restore(conn, saved)).await.unwrap();
    restored.unwrap();
    assert_eq!(a.close_code().await, WS_CLOSE_RELOAD);
    assert_eq!(b.close_code().await, WS_CLOSE_RELOAD);
    assert_eq!(s.realtime.socket_count(), 0);
    let mut again = connect(&s).await;
    let welcome = again.next("welcome").await;
    assert_eq!(welcome["tick"], json!(saved_tick), "the restored world's tick");
}

// ----------------------------------------------------------------------------------- reveal

/// How many tiles the Player has explored.
async fn explored_tiles(s: &Server, user: u64) -> usize {
    s.game.run(move |g, _| g.explored.lock().unwrap().explored_tiles(user)).await.unwrap()
}

/// The ids of a message's entities.
fn entity_ids(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|e| e["id"].as_str().unwrap().to_owned()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_revealing_session_is_sent_the_whole_world_and_the_players_own_sight_stays_theirs() {
    let s = start(StartOptions::default()).await;
    // A stranger across the (wrapping) map, out of the Player's sight.
    s.world(|w| {
        let mut far = w.residents[1].clone();
        far.id = "far".into();
        far.owner = Some("r2".into());
        (far.x, far.y) = (74.0, 74.0);
        w.residents.push(far);
    })
    .await;
    let user = s.user_id as u64;
    let mut a = connect(&s).await;
    let welcome = a.next("welcome").await;
    assert_eq!(entity_ids(&welcome["entities"]), ["a1", "a2"]);
    let explored = explored_tiles(&s, user).await;

    // Switched on: the session's sockets load again, and are welcomed with everything.
    let session = hash_token(&s.token);
    s.realtime.set_reveal(&session, true);
    assert!(s.realtime.reveals(&session));
    assert_eq!(a.close_code().await, WS_CLOSE_RELOAD);
    let mut b = connect(&s).await;
    let welcome = b.next("welcome").await;
    assert_eq!(entity_ids(&welcome["entities"]), ["a1", "a2", "far"]);
    let chunks = (128 / csp_shared::chunks::CHUNK_SIZE).pow(2) as usize;
    assert_eq!(counts_of(&welcome["exploredCounts"]).len(), chunks, "every tile");
    assert_eq!(welcome["lastSeen"], json!([]));
    s.world(|w| w.residents[2].x = 75.0).await;
    s.broadcast().await;
    assert_eq!(entity_ids(&b.next("tick").await["changed"]), ["far"]);

    // The Player's own sight, which their scripts see, and their explored terrain are as they
    // were; the whole map is no Player's and is never saved.
    let (sight, dirty) = s
        .game
        .run(|g, _| {
            let size = g.terrain.size;
            let index = csp_sim::world_index::world_index(&mut g.scratch.index, &g.world, size);
            let seen = csp_sim::sight::entities_in_sight(&g.world, index, Some("r1"), None);
            (
                entity_ids(&serde_json::to_value(&*seen).unwrap()),
                g.explored.lock().unwrap().take_dirty(),
            )
        })
        .await
        .unwrap();
    assert_eq!(sight, ["a1", "a2"]);
    assert!(!dirty.contains(&csp_sim::explored::REVEAL_USER), "{dirty:?}");
    assert_eq!(explored_tiles(&s, user).await, explored);

    // Switched off: their own sight again.
    s.realtime.set_reveal(&session, false);
    assert_eq!(b.close_code().await, WS_CLOSE_RELOAD);
    let mut c = connect(&s).await;
    assert_eq!(entity_ids(&c.next("welcome").await["entities"]), ["a1", "a2"]);
}
