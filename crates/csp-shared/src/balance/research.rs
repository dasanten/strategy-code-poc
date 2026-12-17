//! Research (`docs/context/research.md`, ADR 0050): the Academy's scholars, their pace, and every
//! topic, one block each (`TopicSpec`: what each number means). A new topic is its name in `Topic`
//! and its block here; the client's table (`TOPIC_SPECS`) is made from the blocks.

use serde::Serialize;

use super::*;
use crate::time::TICKS_PER_GAME_DAY;
use crate::world::{BuildingKind, Good, Topic};

/// What a topic needs, costs and gives (`docs/context/research.md`: Topic, Cost of a topic).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicSpec {
    /// Its name as the game says it: "Mining".
    pub label: &'static str,
    /// What knowing it lets a realm do, in a few words for its card and the wiki.
    pub gives: &'static str,
    /// The topics a realm must know before it can begin this one (`docs/context/research.md`:
    /// Topic tree).
    pub needs: &'static [Topic],
    /// The goods it uses up, carried to the Academy: Food and the goods that fit it. Used up in
    /// step with the work, each its share of the work put in. Its Food, about 7 for a scholar's
    /// game day of work, is more than its other goods, so research is where a city's surplus Food
    /// goes rather than into its storages (T135.12): a scholar uses up about what four farmers
    /// make past their own eating.
    pub goods: Table<f64>,
    /// The scholars' work it takes: one scholar of average Intellect and no Scholarship puts in 1
    /// a tick (`research_work`). For an improvement topic, its first level's.
    pub work: f64,
    /// The buildings knowing it lets a realm begin (`docs/context/research.md`: Starting set): of a
    /// wall or gate only the stone one, as a wooden one is in the starting set. None for the rest.
    pub builds: &'static [BuildingKind],
    /// The goods knowing an unlocking topic lets a realm make; none for the rest (a building it
    /// lets a realm begin is in `gives`).
    pub makes: &'static [Good],
    /// What the first level of an improvement topic gives, as a share more (0.1: a tenth more);
    /// each level after gives `LEVEL_GAIN_SHRINK` of the one before. 0 for an unlocking topic,
    /// which is researched once (`docs/context/research.md`: Improvement topic).
    pub gain: f64,
}

impl TopicSpec {
    /// Whether it is an improvement topic, with levels without end.
    pub const fn improvement(&self) -> bool {
        self.gain > 0.0
    }
}

impl Topic {
    /// The topic's facts and numbers. Exhaustive: a topic without a block does not compile.
    pub const fn spec(self) -> &'static TopicSpec {
        match self {
            Topic::Mining => &MINING,
            Topic::Smelting => &SMELTING,
            Topic::Smithing => &SMITHING,
            Topic::Arms => &ARMS,
            Topic::Steel => &STEEL,
            Topic::Minting => &MINTING,
            Topic::Archery => &ARCHERY,
            Topic::Crossbows => &CROSSBOWS,
            Topic::Drill => &DRILL,
            Topic::Masonry => &MASONRY,
            Topic::Towers => &TOWERS,
            Topic::Siege => &SIEGE,
            Topic::Catapults => &CATAPULTS,
            Topic::Boats => &BOATS,
            Topic::Ships => &SHIPS,
            Topic::CropRotation => &CROP_ROTATION,
            Topic::IronPloughs => &IRON_PLOUGHS,
            Topic::Forestry => &FORESTRY,
            Topic::DeepMining => &DEEP_MINING,
            Topic::BuildingMethods => &BUILDING_METHODS,
            Topic::Fortification => &FORTIFICATION,
            Topic::WagonMaking => &WAGON_MAKING,
            Topic::Teaching => &TEACHING,
        }
    }
}

/// Mining (`docs/context/research.md`: Topics), an unlocking topic: the first topic, so cheap
/// enough for a starting realm to finish within a few game days with a handful of scholars: four
/// scholars take about a game day and a half. Its Wood and Stone are what a starting city has left
/// after its Academy, so the first topic is done within the first hour of play (T135.12).
/// Not exported: in `TOPIC_SPECS`.
const MINING: TopicSpec = TopicSpec {
    label: "Mining",
    gives: "mines: iron ore, gold ore and coal",
    needs: &[],
    goods: Table(&[("food", 40.0), ("wood", 10.0), ("stone", 10.0)]),
    work: 6.0 * TICKS_PER_GAME_DAY,
    builds: &[BuildingKind::Mine],
    makes: &[Good::IronOre, Good::GoldOre, Good::Coal],
    gain: 0.0,
};

/// Smelting (`docs/context/research.md`: Topics), an unlocking topic: a step past Mining, paid in
/// the ore a first mine digs. Not exported: in `TOPIC_SPECS`.
const SMELTING: TopicSpec = TopicSpec {
    label: "Smelting",
    gives: "the smelter: Iron from iron ore",
    needs: &[Topic::Mining],
    goods: Table(&[("food", 60.0), ("stone", 20.0), ("ironOre", 20.0)]),
    work: 8.0 * TICKS_PER_GAME_DAY,
    builds: &[BuildingKind::Smelter],
    makes: &[Good::Iron],
    gain: 0.0,
};

/// Smithing (`docs/context/research.md`: Topics), an unlocking topic: the gate to arms and most
/// later topics. Not exported: in `TOPIC_SPECS`.
const SMITHING: TopicSpec = TopicSpec {
    label: "Smithing",
    gives: "the smithy: Spears and Tools",
    needs: &[Topic::Smelting],
    goods: Table(&[("food", 80.0), ("wood", 20.0), ("iron", 15.0)]),
    work: 10.0 * TICKS_PER_GAME_DAY,
    builds: &[BuildingKind::Smithy],
    makes: &[Good::Spear, Good::Tools],
    gain: 0.0,
};

/// Arms (`docs/context/research.md`: Topics), an unlocking topic: iron gear past the Spear.
/// Not exported: in `TOPIC_SPECS`.
const ARMS: TopicSpec = TopicSpec {
    label: "Arms",
    gives: "iron Swords, Shields and Armour",
    needs: &[Topic::Smithing],
    goods: Table(&[("food", 100.0), ("iron", 25.0)]),
    work: 12.0 * TICKS_PER_GAME_DAY,
    builds: &[],
    makes: &[Good::Sword, Good::Shield, Good::Armour],
    gain: 0.0,
};

/// Steel (`docs/context/research.md`: Topics), an unlocking topic: the deepest arms topic, the
/// dearest unlocking one. Not exported: in `TOPIC_SPECS`.
const STEEL: TopicSpec = TopicSpec {
    label: "Steel",
    gives: "Steel, and steel Swords, Shields and Armour",
    needs: &[Topic::Arms],
    goods: Table(&[("food", 120.0), ("iron", 30.0), ("coal", 30.0)]),
    work: 16.0 * TICKS_PER_GAME_DAY,
    builds: &[],
    makes: &[Good::Steel, Good::SteelSword, Good::SteelShield, Good::SteelArmour],
    gain: 0.0,
};

/// Minting (`docs/context/research.md`: Topics), an unlocking topic: paid in the gold ore it turns
/// into Coins. Not exported: in `TOPIC_SPECS`.
const MINTING: TopicSpec = TopicSpec {
    label: "Minting",
    gives: "the mint: Coins from gold ore",
    needs: &[Topic::Smelting],
    goods: Table(&[("food", 80.0), ("goldOre", 20.0)]),
    work: 10.0 * TICKS_PER_GAME_DAY,
    builds: &[BuildingKind::Mint],
    makes: &[Good::Coins],
    gain: 0.0,
};

/// Archery (`docs/context/research.md`: Topics), an unlocking topic: as dear as Smithing.
/// Not exported: in `TOPIC_SPECS`.
const ARCHERY: TopicSpec = TopicSpec {
    label: "Archery",
    gives: "Bows and Arrows",
    needs: &[Topic::Smithing],
    goods: Table(&[("food", 80.0), ("wood", 30.0), ("iron", 10.0)]),
    work: 10.0 * TICKS_PER_GAME_DAY,
    builds: &[],
    makes: &[Good::Bow, Good::Arrows],
    gain: 0.0,
};

/// Crossbows (`docs/context/research.md`: Topics), an unlocking topic: after two arms topics.
/// Not exported: in `TOPIC_SPECS`.
const CROSSBOWS: TopicSpec = TopicSpec {
    label: "Crossbows",
    gives: "the Crossbow",
    needs: &[Topic::Archery, Topic::Arms],
    goods: Table(&[("food", 100.0), ("wood", 30.0), ("iron", 20.0)]),
    work: 14.0 * TICKS_PER_GAME_DAY,
    builds: &[],
    makes: &[Good::Crossbow],
    gain: 0.0,
};

/// Drill (`docs/context/research.md`: Topics), an unlocking topic: a starting topic, as cheap as
/// Mining. Not exported: in `TOPIC_SPECS`.
const DRILL: TopicSpec = TopicSpec {
    label: "Drill",
    gives: "the training ground",
    needs: &[],
    goods: Table(&[("food", 40.0), ("wood", 30.0)]),
    work: 6.0 * TICKS_PER_GAME_DAY,
    builds: &[BuildingKind::TrainingGround],
    makes: &[],
    gain: 0.0,
};

/// Masonry (`docs/context/research.md`: Topics), an unlocking topic: a starting topic, paid in
/// Stone. Not exported: in `TOPIC_SPECS`.
const MASONRY: TopicSpec = TopicSpec {
    label: "Masonry",
    gives: "stone walls and gates",
    needs: &[],
    goods: Table(&[("food", 40.0), ("stone", 40.0)]),
    work: 6.0 * TICKS_PER_GAME_DAY,
    builds: &[BuildingKind::Wall, BuildingKind::Gate],
    makes: &[],
    gain: 0.0,
};

/// Towers (`docs/context/research.md`: Topics), an unlocking topic: a step past Masonry.
/// Not exported: in `TOPIC_SPECS`.
const TOWERS: TopicSpec = TopicSpec {
    label: "Towers",
    gives: "towers, of wood or stone",
    needs: &[Topic::Masonry],
    goods: Table(&[("food", 60.0), ("wood", 30.0), ("stone", 30.0)]),
    work: 8.0 * TICKS_PER_GAME_DAY,
    builds: &[BuildingKind::Tower],
    makes: &[],
    gain: 0.0,
};

/// Siege (`docs/context/research.md`: Topics), an unlocking topic: as dear as Arms. Not exported:
/// in `TOPIC_SPECS`.
const SIEGE: TopicSpec = TopicSpec {
    label: "Siege",
    gives: "the ram",
    needs: &[Topic::Smithing],
    goods: Table(&[("food", 100.0), ("wood", 40.0), ("iron", 15.0)]),
    work: 12.0 * TICKS_PER_GAME_DAY,
    builds: &[BuildingKind::Ram],
    makes: &[],
    gain: 0.0,
};

/// Catapults (`docs/context/research.md`: Topics), an unlocking topic: as dear as Steel.
/// Not exported: in `TOPIC_SPECS`.
const CATAPULTS: TopicSpec = TopicSpec {
    label: "Catapults",
    gives: "the catapult",
    needs: &[Topic::Siege, Topic::Masonry],
    goods: Table(&[("food", 120.0), ("wood", 40.0), ("stone", 40.0), ("iron", 20.0)]),
    work: 16.0 * TICKS_PER_GAME_DAY,
    builds: &[BuildingKind::Catapult],
    makes: &[],
    gain: 0.0,
};

/// Boats (`docs/context/research.md`: Topics), an unlocking topic: a starting topic, paid in Wood.
/// Not exported: in `TOPIC_SPECS`.
const BOATS: TopicSpec = TopicSpec {
    label: "Boats",
    gives: "the haven and the boat",
    needs: &[],
    goods: Table(&[("food", 40.0), ("wood", 40.0)]),
    work: 6.0 * TICKS_PER_GAME_DAY,
    builds: &[BuildingKind::Haven, BuildingKind::Boat],
    makes: &[],
    gain: 0.0,
};

/// Ships (`docs/context/research.md`: Topics), an unlocking topic: after Boats and Smithing.
/// Not exported: in `TOPIC_SPECS`.
const SHIPS: TopicSpec = TopicSpec {
    label: "Ships",
    gives: "the ship",
    needs: &[Topic::Boats, Topic::Smithing],
    goods: Table(&[("food", 100.0), ("wood", 60.0), ("iron", 20.0)]),
    work: 14.0 * TICKS_PER_GAME_DAY,
    builds: &[BuildingKind::Ship],
    makes: &[],
    gain: 0.0,
};

/// Crop rotation (`docs/context/research.md`: Topics), an unlocking topic: a starting topic, a
/// little dearer than the rest, as it feeds the surplus research uses up. Not exported: in
/// `TOPIC_SPECS`.
const CROP_ROTATION: TopicSpec = TopicSpec {
    label: "Crop rotation",
    gives: "more Food per farmer",
    needs: &[],
    goods: Table(&[("food", 60.0), ("wood", 30.0)]),
    work: 8.0 * TICKS_PER_GAME_DAY,
    builds: &[],
    makes: &[],
    gain: 0.0,
};

/// Iron ploughs (`docs/context/research.md`: Topics), an unlocking topic: the second and last Food
/// topic. Not exported: in `TOPIC_SPECS`.
const IRON_PLOUGHS: TopicSpec = TopicSpec {
    label: "Iron ploughs",
    gives: "more Food per farmer again",
    needs: &[Topic::CropRotation, Topic::Smithing],
    goods: Table(&[("food", 100.0), ("iron", 20.0), ("tools", 10.0)]),
    work: 12.0 * TICKS_PER_GAME_DAY,
    builds: &[],
    makes: &[],
    gain: 0.0,
};

/// Forestry (`docs/context/research.md`: Topics), an improvement topic: needs Smithing for its
/// Tools (Daniel to confirm). Not exported: in `TOPIC_SPECS`.
const FORESTRY: TopicSpec = TopicSpec {
    label: "Forestry",
    gives: "more Wood from a lumber camp",
    needs: &[Topic::Smithing],
    goods: Table(&[("food", 60.0), ("wood", 30.0), ("tools", 5.0)]),
    work: 8.0 * TICKS_PER_GAME_DAY,
    builds: &[],
    makes: &[],
    gain: 0.1,
};

/// Deep mining (`docs/context/research.md`: Topics), an improvement topic: needs Smelting for its
/// Iron (Daniel to confirm). Not exported: in `TOPIC_SPECS`.
const DEEP_MINING: TopicSpec = TopicSpec {
    label: "Deep mining",
    gives: "more from quarries and mines",
    needs: &[Topic::Mining, Topic::Smelting],
    goods: Table(&[("food", 80.0), ("stone", 30.0), ("iron", 10.0)]),
    work: 10.0 * TICKS_PER_GAME_DAY,
    builds: &[],
    makes: &[],
    gain: 0.1,
};

/// Building methods (`docs/context/research.md`: Topics), an improvement topic: a starting
/// improvement. Not exported: in `TOPIC_SPECS`.
const BUILDING_METHODS: TopicSpec = TopicSpec {
    label: "Building methods",
    gives: "faster building, tearing down and repairing",
    needs: &[],
    goods: Table(&[("food", 60.0), ("wood", 30.0), ("stone", 30.0)]),
    work: 8.0 * TICKS_PER_GAME_DAY,
    builds: &[],
    makes: &[],
    gain: 0.1,
};

/// Fortification (`docs/context/research.md`: Topics), an improvement topic: needs Steel for its
/// Steel (Daniel to confirm). Not exported: in `TOPIC_SPECS`.
const FORTIFICATION: TopicSpec = TopicSpec {
    label: "Fortification",
    gives: "stronger walls, gates and towers",
    needs: &[Topic::Masonry, Topic::Steel],
    goods: Table(&[("food", 80.0), ("stone", 40.0), ("steel", 10.0)]),
    work: 12.0 * TICKS_PER_GAME_DAY,
    builds: &[],
    makes: &[],
    gain: 0.1,
};

/// Wagon making (`docs/context/research.md`: Topics), an improvement topic: needs Smelting for its
/// Iron (Daniel to confirm). Not exported: in `TOPIC_SPECS`.
const WAGON_MAKING: TopicSpec = TopicSpec {
    label: "Wagon making",
    gives: "carriages carry more",
    needs: &[Topic::Smelting],
    goods: Table(&[("food", 60.0), ("wood", 30.0), ("iron", 10.0)]),
    work: 8.0 * TICKS_PER_GAME_DAY,
    builds: &[],
    makes: &[],
    gain: 0.1,
};

/// Teaching (`docs/context/research.md`: Topics), an improvement topic: paid in Coins.
/// Not exported: in `TOPIC_SPECS`.
const TEACHING: TopicSpec = TopicSpec {
    label: "Teaching",
    gives: "skills learned faster, by doing and by training",
    needs: &[Topic::Drill],
    goods: Table(&[("food", 80.0), ("coins", 50.0)]),
    work: 10.0 * TICKS_PER_GAME_DAY,
    builds: &[],
    makes: &[],
    gain: 0.1,
};

balance! {
/// What a Book weighs, in kg (`docs/context/research.md`: Book): one unit, as a unit of most goods,
/// whatever its topic; a resident carries a few dozen.
pub const BOOK_WEIGHT: f64 = 1.0;

/// What a Book is worth at a warehouse, in Coins for every game day of work its level takes one
/// scholar (`docs/context/research.md`: Book, The Trade Organization): Mining's six days 300, Steel's
/// sixteen 800, so a Book costs far more than any good but is cheaper than researching it.
pub const BOOK_PRICE_PER_SCHOLAR_DAY: f64 = 50.0;

/// Books of each unlocking topic a Trade Org warehouse keeps (its stock floor), `HQ_FLOOR_FACTOR`
/// times at the HQ, which tops them up each game day (`docs/context/trading.md`: Stock floor).
pub const BOOK_WAREHOUSE_FLOOR: f64 = 1.0;

/// The share of a level's work and goods it costs with a Book of it at the Academy
/// (`docs/context/research.md`: Book): a quarter, so a stolen or bought Book is well worth having
/// and researching yourself still pays.
pub const BOOK_COST_SHARE: f64 = 0.25;

/// Most scholars researching at one Academy at a time (`docs/context/research.md`: One topic per
/// Academy): as many as train at a training ground, so a realm needs more Academies, not a bigger
/// one, to research more at once.
pub const ACADEMY_MAX_SCHOLARS: f64 = 6.0;

/// How much faster a point of Scholarship makes a scholar research, as `WORK_SKILL_EFFECT` makes a
/// worker work: full Scholarship (`SKILL_MAX`) doubles their pace (`SCHOLARSHIP_LIMIT`).
pub const SCHOLARSHIP_EFFECT: f64 = WORK_SKILL_EFFECT;

/// The most Scholarship adds to a scholar's pace, as a share of it.
pub const SCHOLARSHIP_LIMIT: f64 = WORK_SKILL_LIMIT;

/// How much more each level of an improvement topic costs than the one before, in work and in
/// goods (`docs/context/research.md`: Improvement topic): clearly more, so the tenth level takes
/// about 38 times the first.
pub const LEVEL_COST_GROWTH: f64 = 1.5;

/// What each level of an improvement topic gives, as a share of what the one before gave: the
/// gains shrink, so all levels together give at most five times the first (`gain`).
pub const LEVEL_GAIN_SHRINK: f64 = 0.8;

/// How much more Food a farmer makes for a realm that knows Crop rotation, as a share of their
/// plain output (`docs/context/research.md`: Topics): one step, a fifth more.
pub const CROP_ROTATION_FOOD_GAIN: f64 = 0.2;

/// How much more Food again a farmer makes for a realm that knows Iron ploughs, as a share of
/// their plain output, added to Crop rotation's: a second step of the same size, so both together
/// make a farmer feed two fifths more.
pub const IRON_PLOUGHS_FOOD_GAIN: f64 = 0.2;

/// Every topic's facts and numbers, by its name, in the order of `Topic` (`TopicSpec`).
export TOPIC_SPECS = TopicSpecs;

/// The share of its grown residents an NPC city keeps as scholars while its Food is above its
/// reserve and it has a topic (`docs/context/npc-cities.md`: NPC research): one in five (Daniel,
/// 2026-12-17), rounded down, up to the room in its Academy (`ACADEMY_MAX_SCHOLARS`). Those
/// past its spare hands come from its farmers beyond those that feed it, then from those working
/// for the good it holds most of, so its surplus Food goes into research.
pub const NPC_SCHOLAR_SHARE: f64 = 0.2;

/// Game days of its residents' eating its Food must be above its reserve before an NPC city takes
/// scholars past its spare hands (`NPC_SCHOLAR_SHARE`); they stop as soon as it is below its
/// reserve. Between the two it keeps those it has and takes no more, so they don't swap back and
/// forth from one planning pass to the next while its Food stands at its reserve (decided
/// overnight, T135.12).
pub const NPC_SCHOLAR_START_DAYS: f64 = 3.0;
}

/// The topic blocks as the client's table, keyed by name.
struct TopicSpecs;

impl Serialize for TopicSpecs {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(Topic::ALL.len()))?;
        for topic in Topic::ALL {
            map.serialize_entry(topic.name(), topic.spec())?;
        }
        map.end()
    }
}
