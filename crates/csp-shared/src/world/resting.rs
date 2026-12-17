//! How a city comes to rest (`CONTEXT.md`: Resting city, Measured day; ADR 0049): whether its day
//! is being measured, it has a measured day to rest on, or it rests, and what each day adds. Which
//! cities rest is the game's own matter: no Player is sent any of this.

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
    /// Its day was measured and nothing changed it since, but something keeps it awake: it rests on
    /// that day again once left alone.
    Measured(MeasuredDay),
    /// It rests: nobody of its home routine is played.
    Resting(Resting),
}

/// A city at rest (`CONTEXT.md`: Resting city).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Resting {
    /// The tick it went to rest at. Each game day from then on adds the measured day once.
    pub since: u64,
    /// The days added so far.
    pub days: u64,
    /// The tick its day holds until, worked out when it went to rest: then it wakes by itself.
    pub until: u64,
    /// The day it rests on. `stood` is its home routine, each where they stood as it went to rest.
    pub day: MeasuredDay,
    /// What else of it rests, by id.
    pub buildings: Vec<String>,
    pub piles: Vec<String>,
    pub horses: Vec<String>,
    pub carriages: Vec<String>,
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
    /// The most Food its storages held together so far.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[ts(optional, as = "Option<f64>")]
    pub most_food: f64,
}

/// What one game day of a city played in full made of it (`CONTEXT.md`: Measured day).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MeasuredDay {
    /// The turn of the day it began at, and the one it ended at.
    pub from: u64,
    pub to: u64,
    /// What each further day like it adds: what the city held at its end less what it held at its
    /// start, with what was only on its way (in hands, half made, eaten early) counted as if it had
    /// arrived (but see `loads`), and without the Food that spoils and the condition that decays,
    /// which go on by the day. What does not change is left out.
    pub adds: CityCount,
    /// How far below what it began with each good in each building sank during the day: 0 or less,
    /// left out where it never did.
    pub least: IndexMap<String, Stock>,
    /// How much more Food its storages held together at most during the day than at its end.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[ts(optional, as = "Option<f64>")]
    pub food_peak: f64,
    /// The finished buildings, one of stone counted twice, and the sites and repairs it had.
    pub standing: i64,
    pub sites: i64,
    /// How many of an NPC city's residents did each job of its plan at its end.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub jobs: IndexMap<String, i64>,
    /// The loads its crews gather at their workplaces (`CONTEXT.md`: Carrying the output).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<GatheredLoad>>")]
    pub loads: Vec<GatheredLoad>,
    /// The tick it held until when the city last went to rest on it, 0 before it ever did: a city
    /// back at rest after a visit needs not work out less than a whole day anew.
    pub until: u64,
    /// Where everyone of its home routine stood at its end.
    pub stood: IndexMap<String, Tile>,
}

/// What the crew of a workplace gathers on its pile and carries off once it is a full load.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GatheredLoad {
    pub workplace: String,
    pub good: Good,
    /// How much a day puts on the pile.
    pub a_day: f64,
    /// What makes a full load.
    pub full: f64,
    /// Where the day's `adds` count what lies on it.
    pub storage: String,
}

/// What a city holds at a moment, or, in a [`MeasuredDay`], what a day adds to it: everything
/// in its reach that its home routine works on, and the residents of that routine. Each by its id.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CityCount {
    /// Finished buildings that stand, one of stone counted twice.
    pub standing: i64,
    /// Construction sites and repairs begun.
    pub sites: i64,
    /// How many of an NPC city's residents do each job of its plan, by kind and place.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub jobs: IndexMap<String, i64>,
    pub buildings: IndexMap<String, BuildingCount>,
    pub piles: IndexMap<String, Stock>,
    /// What lies on its carriages.
    pub carriages: IndexMap<String, Stock>,
    /// What is left in the veins that run dry (`CONTEXT.md`: Running dry).
    pub nodes: IndexMap<String, f64>,
    /// What was gathered from the patches and has not grown back (`CONTEXT.md`: Patch), by `x,y`.
    pub patches: IndexMap<String, f64>,
    /// Its home routine: those at home who were not sent out.
    pub residents: IndexMap<String, ResidentCount>,
    pub horses: IndexMap<String, HorseCount>,
    /// How worn the used gear is (`CONTEXT.md`: Wear): of each good, the worn shares of every
    /// piece together, by the id of who or what keeps it.
    pub wear: IndexMap<String, IndexMap<Good, f64>>,
    /// The work its Academies' scholars put into each topic, by `knower/topic`
    /// (`docs/context/research.md`: Progress).
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    #[ts(optional, as = "Option<IndexMap<String, f64>>")]
    pub research: IndexMap<String, f64>,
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
    /// How far each pair of horses bred in it has come, in ticks, by the ids of the two.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    #[ts(optional, as = "Option<IndexMap<String, f64>>")]
    pub bred: IndexMap<String, f64>,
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
    /// What their work has made of the next unit or batch so far, its input taken off.
    #[serde(default, skip_serializing_if = "Stock::is_empty")]
    #[ts(optional, as = "Option<Stock>")]
    pub half_made: Stock,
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
