//! Research (`docs/context/research.md`, ADR 0050): the topics, and what a realm knows of them and
//! how far it has come. What a topic needs and costs is its spec (`balance::topic_specs`).

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::named_enum::named_enum;

use super::Stock;

named_enum! {
// What a topic needs, costs and gives is its `spec`.
/// The topics a realm can research (`docs/context/research.md`: Topic).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub enum Topic {
    /// Mines: iron ore, gold ore and coal (`docs/context/research.md`: Topics).
    Mining = "mining",
    /// The smelter: Iron.
    Smelting = "smelting",
    /// The smithy: Spears and Tools.
    Smithing = "smithing",
    /// Iron Swords, Shields and Armour.
    Arms = "arms",
    /// Steel and its gear.
    Steel = "steel",
    /// The mint: Coins.
    Minting = "minting",
    /// Bows and Arrows.
    Archery = "archery",
    /// The Crossbow.
    Crossbows = "crossbows",
    /// The training ground.
    Drill = "drill",
    /// Stone walls and gates.
    Masonry = "masonry",
    /// Towers.
    Towers = "towers",
    /// The ram.
    Siege = "siege",
    /// The catapult.
    Catapults = "catapults",
    /// The haven and the boat.
    Boats = "boats",
    /// The ship.
    Ships = "ships",
    /// More Food per farmer.
    CropRotation = "cropRotation",
    /// More Food per farmer again.
    IronPloughs = "ironPloughs",
    /// Improvement: more Wood from a lumber camp.
    Forestry = "forestry",
    /// Improvement: more from quarries and mines.
    DeepMining = "deepMining",
    /// Improvement: faster building, tearing down and repairing.
    BuildingMethods = "buildingMethods",
    /// Improvement: stronger walls, gates and towers.
    Fortification = "fortification",
    /// Improvement: carriages carry more.
    WagonMaking = "wagonMaking",
    /// Improvement: skills learned faster.
    Teaching = "teaching",
}
}

/// The realm finished a topic, or a level of one, at an Academy (`docs/context/research.md`:
/// Knowing a topic): said once, in the realm log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TopicLearned {
    pub topic: Topic,
    /// The level now known: 1 for an unlocking topic.
    pub level: u32,
    pub building_id: String,
    pub x: f64,
    pub y: f64,
}

/// What one realm knows and has researched (`docs/context/research.md`: Knowing a topic,
/// Progress). The realm's own, kept by its id; an NPC city is a realm of its own here, kept by
/// its city's id.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Research {
    /// The topics it knows, with the level it knows each at: 1 for an unlocking topic, the levels
    /// finished for an improvement topic. A topic it doesn't know is in no entry.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    #[ts(optional, as = "Option<IndexMap<Topic, u32>>")]
    pub known: IndexMap<Topic, u32>,
    /// How far it has come on the next level of each topic it began and hasn't finished; kept
    /// when an Academy switches away. A topic it hasn't begun, or has just finished, is in no
    /// entry.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    #[ts(optional, as = "Option<IndexMap<Topic, TopicProgress>>")]
    pub progress: IndexMap<Topic, TopicProgress>,
    /// The work each Academy has put into its topics for it, all told, by the Academy's id: what a
    /// resting city's measured day counts (`docs/context/resting-cities.md`: Measured day).
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    #[ts(optional, as = "Option<IndexMap<String, f64>>")]
    pub researched: IndexMap<String, f64>,
}

/// How far a realm has come on a topic's next level (`docs/context/research.md`: Progress).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TopicProgress {
    /// Scholars' work put in so far, of the level's `work` (`TopicSpec`).
    pub work: f64,
    /// The goods used up so far: in step with `work`, each good its share of the level's goods.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    #[ts(optional, as = "Option<Stock>")]
    pub used: Stock,
}
