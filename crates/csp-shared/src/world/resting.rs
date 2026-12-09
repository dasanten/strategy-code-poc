//! How a city comes to rest (`CONTEXT.md`: Resting city, Measured day; ADR 0049): whether its day
//! is being measured or it has a measured day to rest on, and what that day changed. Which cities
//! rest is the game's own matter: no Player is sent any of this.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{Good, SkillName, StatRecord, Stock, Tile};

/// Where a city stands on its way to rest (`WorldState::city_rests`). A city in no entry is awake
/// and nothing more.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "is", rename_all = "camelCase")]
pub enum CityRest {
    /// Its day is being measured: it is played in full until a game day after `since`.
    Measuring(Measuring),
    /// Its day was measured and holds: it can rest.
    Measured(MeasuredDay),
}

/// A day being measured (`CONTEXT.md`: Measured day).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Measuring {
    /// The turn of the day it began at.
    pub since: u64,
    /// What the city held then.
    pub start: CityCount,
    /// The least of each good each building held so far, of those it began with.
    pub least: IndexMap<String, Stock>,
    /// The most goods each building held so far, in units of all goods together.
    pub most: IndexMap<String, f64>,
}

/// What one game day of a city played in full changed (`CONTEXT.md`: Measured day).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MeasuredDay {
    /// The turn of the day it began at, and the one it ended at.
    pub from: u64,
    pub to: u64,
    /// What the city held at its end less what it held at its start. What did not change is left
    /// out.
    pub change: CityCount,
    /// How far below what it began with each good in each building sank during the day: 0 or less,
    /// left out where it never did.
    pub least: IndexMap<String, Stock>,
    /// How far above what it began with each building filled during the day, in units of all goods
    /// together, left out where it never did.
    pub most: IndexMap<String, f64>,
    /// Where everyone of its home routine stood at its end.
    pub stood: IndexMap<String, Tile>,
}

/// What a city holds at a moment, or, in a [`MeasuredDay`], what a day changed of it: everything
/// in its reach that its home routine works on, and the residents of that routine. Each by its id.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CityCount {
    /// Finished buildings that stand.
    pub standing: i64,
    pub buildings: IndexMap<String, BuildingCount>,
    pub piles: IndexMap<String, Stock>,
    /// What lies on its carriages.
    pub carriages: IndexMap<String, Stock>,
    /// What is left in the veins that run dry (`CONTEXT.md`: Running dry).
    pub nodes: IndexMap<String, f64>,
    /// What was gathered from the patches and has not grown back (`CONTEXT.md`: Patch), by `x,y`.
    pub patches: IndexMap<String, f64>,
    /// Its home routine: those at home who were not set to leave.
    pub residents: IndexMap<String, ResidentCount>,
    pub horses: IndexMap<String, HorseCount>,
    /// How worn the used gear is (`CONTEXT.md`: Wear): of each good, the worn shares of every
    /// piece together, by the id of who or what keeps it.
    pub wear: IndexMap<String, IndexMap<Good, f64>>,
}

/// What a building holds, or what a day changed of it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuildingCount {
    #[serde(default, skip_serializing_if = "Stock::is_empty")]
    #[ts(optional, as = "Option<Stock>")]
    pub stock: Stock,
    /// The materials brought to its site or repair.
    #[serde(default, skip_serializing_if = "Stock::is_empty")]
    #[ts(optional, as = "Option<Stock>")]
    pub delivered: Stock,
    /// The work put into its site or repair.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[ts(optional, as = "Option<f64>")]
    pub work: f64,
    /// The share of its condition lost to decay (`CONTEXT.md`: Decay).
    #[serde(default, skip_serializing_if = "is_zero")]
    #[ts(optional, as = "Option<f64>")]
    pub decay: f64,
}

/// What a resident carries, needs and knows, or what a day changed of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResidentCount {
    pub hunger: f64,
    pub health: f64,
    #[serde(default, skip_serializing_if = "Stock::is_empty")]
    #[ts(optional, as = "Option<Stock>")]
    pub carried: Stock,
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    #[ts(optional, as = "Option<IndexMap<SkillName, f64>>")]
    pub skills: IndexMap<SkillName, f64>,
    /// What training added to each stat.
    pub trained: StatRecord<f64>,
}

/// How a horse fares, or what a day changed of it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HorseCount {
    pub hunger: f64,
    pub health: f64,
}

fn is_zero(n: &f64) -> bool {
    *n == 0.0
}
