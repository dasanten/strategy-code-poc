//! The WebSocket messages (`ServerMessage` and `ClientMessage`, ADR 0006), as types, so `ts-rs` can
//! write the client's twin of them (T88.1, ADR 0030).
//!
//! `realtime.rs` builds the same JSON with `json!` today; these describe it field for field and
//! are not what it serialises through, so a change to a message there needs the matching change
//! here (the generated package is checked against these, not against `realtime.rs`).

use csp_shared::protocol::{DrifterCard, OnTheWay, ResearchCard, SeenEntity};
use csp_shared::views::{MapInfo, ScriptRunSeen, TraderVisit};
use csp_shared::world::{
    OrderRequest, RealmEvent, Remembered, ScriptLogLine, ScriptMemory, VeinWord, Waypoint,
    WorkplaceSettings,
};
use csp_sim::queries::region_map::RegionMap;
use csp_sim::views::Diplomacy;
use indexmap::IndexMap;
use ts_rs::TS;

use crate::app::Account;
use crate::first_day::FirstDay;
use crate::first_hour::FirstHour;

/// The realm and the city the view starts on (`welcome.home`).
#[derive(Debug, Clone, PartialEq, TS)]
#[ts(rename_all = "camelCase")]
pub struct WelcomeHome {
    pub realm_id: String,
    pub leader_id: String,
    /// The realm's own name, null while it has none.
    pub realm_name: Option<String>,
    /// The realm's heir (`CONTEXT.md`: Heir), null while it has none.
    pub heir_id: Option<String>,
    pub city_id: Option<String>,
    pub x: f64,
    pub y: f64,
}

/// The Last seen that changed out of sight (`tick.lastSeen`).
#[derive(Debug, Clone, PartialEq, TS)]
pub struct LastSeenChange {
    pub changed: Vec<Remembered>,
    pub gone: Vec<String>,
}

/// Messages the server pushes over the WebSocket (`ServerMessage`).
#[derive(Debug, Clone, PartialEq, TS)]
#[ts(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ServerMessage {
    /// On connect, to a Player without a realm: they name the realm and their Leader with a
    /// `found` request before the world shows.
    Founding {
        account: Account,
        leader_name: String,
    },
    /// On connect: who you are, the map and everything in your sight.
    Welcome {
        account: Account,
        tick: u64,
        map: MapInfo,
        /// Chunks with explored terrain, to load from `TERRAIN_BATCH_PATH`: to a client of a
        /// protocol version before `COUNTS_FROM_VERSION` only.
        #[ts(optional)]
        explored_chunks: Option<Vec<i32>>,
        /// The chunks with explored terrain and how many of each one's tiles are explored, as
        /// `encode_explored_counts` lists them: to a client of `COUNTS_FROM_VERSION` or later.
        #[ts(optional)]
        explored_counts: Option<Vec<u32>>,
        home: WelcomeHome,
        /// Everything the Player's residents see.
        entities: Vec<SeenEntity>,
        /// What the Player remembers and is out of their sight now.
        last_seen: Vec<Remembered>,
        /// The Player's realm log as kept, oldest first.
        events: Vec<RealmEvent>,
        diplomacy: Diplomacy,
        /// The Region map over their explored terrain; null until territory is first worked out.
        region: Option<RegionMap>,
        /// Whether the Player may still claim their Horse offer.
        horse_offer: bool,
        /// The tiles (x, y) of the dry nodes the Player knows are gone (`CONTEXT.md`: Running dry):
        /// their map leaves out the nodes there.
        gone_nodes: Vec<(i32, i32)>,
        waypoints: Vec<Waypoint>,
        trader_visits: Vec<TraderVisit>,
        /// The Player's own Zeal, in game hours of rallying (`CONTEXT.md`: Zeal); nobody else's.
        zeal: f64,
        first_day: FirstDay,
        /// The Player's first-hour card (`CONTEXT.md`: First hour).
        first_hour: FirstHour,
        /// The realm's Workplace settings by building id; only its own.
        work_settings: IndexMap<String, WorkplaceSettings>,
        /// How the veins of the workplaces its realm or an ally works stand, by building id
        /// (`CONTEXT.md`: Running dry): words, never a number.
        veins: IndexMap<String, VeinWord>,
        /// Whether drifters come to the city the Leader lives in, for this Player only; null while
        /// the Leader lives in none (`CONTEXT.md`: Drifters on the city card).
        drifters: Option<DrifterCard>,
        /// The goods on their way to the realm's storages (`CONTEXT.md`: Goods in the top bar).
        on_the_way: OnTheWay,
        /// The realm's research (`docs/context/research.md`): only its own.
        research: ResearchCard,
    },
    /// Every tick: what changed in sight, and what else changed for the Player.
    Tick {
        tick: u64,
        changed: Vec<SeenEntity>,
        gone: Vec<String>,
        #[ts(optional)]
        last_seen: Option<LastSeenChange>,
        explored: Vec<i32>,
        /// The new counts of the chunks in `explored`, as `encode_explored_counts` lists them: to a
        /// client of `COUNTS_FROM_VERSION` or later, when some grew.
        #[ts(optional)]
        explored_counts: Option<Vec<u32>>,
        events: Vec<RealmEvent>,
        #[ts(optional)]
        diplomacy: Option<Diplomacy>,
        #[ts(optional)]
        region: Option<RegionMap>,
        #[ts(optional)]
        leader_id: Option<String>,
        #[ts(optional)]
        realm_name: Option<String>,
        /// The realm's heir once it changed: their id, or null once it has none.
        #[ts(optional)]
        heir_id: Option<Option<String>>,
        #[ts(optional)]
        horse_offer: Option<bool>,
        /// All of `gone_nodes` again, once the Player learns of another.
        #[ts(optional)]
        gone_nodes: Option<Vec<(i32, i32)>>,
        #[ts(optional)]
        work_settings: Option<IndexMap<String, WorkplaceSettings>>,
        /// All of `veins` again, once a word changed.
        #[ts(optional)]
        veins: Option<IndexMap<String, VeinWord>>,
        /// What the Player is told of drifters, once it changed: null once their Leader lives in
        /// no city (`CONTEXT.md`: Drifters on the city card).
        #[ts(optional)]
        drifters: Option<Option<DrifterCard>>,
        /// The goods on the way, once they changed.
        #[ts(optional)]
        on_the_way: Option<OnTheWay>,
        /// The realm's research, once it changed.
        #[ts(optional)]
        research: Option<ResearchCard>,
        #[ts(optional)]
        waypoints: Option<Vec<Waypoint>>,
        #[ts(optional)]
        trader_visits: Option<Vec<TraderVisit>>,
        /// The Player's Zeal, once it changed.
        #[ts(optional)]
        zeal: Option<f64>,
    },
    /// The memory of the script run by a watched resident or army.
    ScriptMemory {
        id: String,
        memory: Option<ScriptMemory>,
    },
    /// How the script run by a watched resident or army last ran.
    ScriptRun {
        id: String,
        run: Option<ScriptRunSeen>,
    },
    /// The script log of a watched resident.
    ScriptLog {
        id: String,
        lines: Option<Vec<ScriptLogLine>>,
    },
    /// The city the client watches from now on (`CONTEXT.md`: Watching): the answer to each
    /// `watchCity`, and sent again when the server ends the watching. Null for none; when the
    /// client asked for a city it can't watch, or didn't ask, with the city this `ended` and why,
    /// so a client already in another city's view can tell it is not about that one.
    Watching {
        city_id: Option<String>,
        #[ts(optional)]
        ended: Option<String>,
        #[ts(optional)]
        reason: Option<String>,
    },
    /// The Player's first-day card, when an order of theirs ticked one of its lines.
    FirstDay {
        first_day: FirstDay,
    },
    /// The Player's first-hour card, when the world showed a step of it done.
    FirstHour {
        first_hour: FirstHour,
    },
    Ack {
        request_id: String,
    },
    Rejected {
        request_id: String,
        reason: String,
    },
}

/// Messages the client sends over the WebSocket (`ClientMessage`).
#[derive(Debug, Clone, PartialEq, TS)]
#[ts(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ClientMessage {
    Order {
        request_id: String,
        order: OrderRequest,
    },
    /// Founds the Player's realm and starting city with these names.
    Found {
        request_id: String,
        realm_name: String,
        leader_name: String,
    },
    /// The residents and armies whose cards show their Script tab now.
    Watch {
        ids: Vec<String>,
    },
    /// The city whose city view the Player is in now (`CONTEXT.md`: Watching), or none. The last
    /// one asked for counts, from whichever tab.
    WatchCity {
        city_id: Option<String>,
    },
}
