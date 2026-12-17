//! Goods: their kinds, stock and wear as amounts, the piles on the ground, and the places goods
//! are taken from or put.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::named_enum::named_enum;

use super::Topic;

/// Goods by kind, as unit counts; a missing good is 0 (`Stock`).
pub type Stock = IndexMap<Good, f64>;

/// How worn the used pieces of gear among a stock are (`CONTEXT.md`: Wear): for each good, the
/// share of its life each used piece has worn away, from 0 up to (not including) 1, most worn
/// first. Units of the good not listed are as new, so a stock of new gear lists nothing.
pub type Wear = IndexMap<Good, Vec<f64>>;

/// The goods a store or fetch order moves (`GoodsWanted`): units of each, or `null` for as many as
/// there are.
pub type GoodsWanted = IndexMap<Good, Option<f64>>;

/// The PoC goods (`GOODS`, `CONTEXT.md`: Good). `Exclude<Good, 'coins'>` in the TypeScript is
/// this type too; the rules check it.
///
/// A Book (`docs/context/research.md`: Book) keeps its topic and level in the good itself, so
/// every stock, pile, load, loot and theft carries Books by title (ADR 0050: Consequences). Its
/// name is one string, `book:<topic>:<level>`; the plain goods keep their names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, TS)]
#[ts(
    type = r#""food" | "wood" | "stone" | "ironOre" | "iron" | "goldOre" | "coins" | "spear" | "sword" | "shield" | "armour" | "coal" | "steel" | "steelSword" | "steelShield" | "steelArmour" | "tools" | "bow" | "crossbow" | "arrows" | `book:${string}`"#
)]
pub enum Good {
    Food,
    Wood,
    Stone,
    IronOre,
    Iron,
    GoldOre,
    Coins,
    Spear,
    Sword,
    Shield,
    Armour,
    Coal,
    Steel,
    SteelSword,
    SteelShield,
    SteelArmour,
    Tools,
    Bow,
    Crossbow,
    Arrows,
    /// A Book of a topic, about the level it was written for.
    Book(BookOf),
}

/// What a Book is about (`docs/context/research.md`: Book): its topic and the level it was
/// written for, 1 for an unlocking topic. Never changes once written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BookOf {
    pub topic: Topic,
    pub level: u32,
}

/// The start of every Book's name: `book:<topic>:<level>`.
pub const BOOK_PREFIX: &str = "book:";

impl Good {
    /// Every plain good, in the order they are declared: the order of every list and table made
    /// from them. Books are not in it: there is one per topic and level, and levels never run out.
    pub const ALL: &'static [Good] = &[
        Good::Food,
        Good::Wood,
        Good::Stone,
        Good::IronOre,
        Good::Iron,
        Good::GoldOre,
        Good::Coins,
        Good::Spear,
        Good::Sword,
        Good::Shield,
        Good::Armour,
        Good::Coal,
        Good::Steel,
        Good::SteelSword,
        Good::SteelShield,
        Good::SteelArmour,
        Good::Tools,
        Good::Bow,
        Good::Crossbow,
        Good::Arrows,
    ];

    /// The name of its kind: a plain good's name, `book` for every Book (the key of the tables
    /// made from the goods' specs). [`Good::key`] is the name that tells Books apart.
    pub const fn name(self) -> &'static str {
        match self {
            Good::Food => "food",
            Good::Wood => "wood",
            Good::Stone => "stone",
            Good::IronOre => "ironOre",
            Good::Iron => "iron",
            Good::GoldOre => "goldOre",
            Good::Coins => "coins",
            Good::Spear => "spear",
            Good::Sword => "sword",
            Good::Shield => "shield",
            Good::Armour => "armour",
            Good::Coal => "coal",
            Good::Steel => "steel",
            Good::SteelSword => "steelSword",
            Good::SteelShield => "steelShield",
            Good::SteelArmour => "steelArmour",
            Good::Tools => "tools",
            Good::Bow => "bow",
            Good::Crossbow => "crossbow",
            Good::Arrows => "arrows",
            Good::Book(_) => "book",
        }
    }

    /// Its full name, as saves, the wire and scripts write it: a plain good's name, or
    /// `book:<topic>:<level>`.
    pub fn key(self) -> std::borrow::Cow<'static, str> {
        if let Good::Book(b) = self {
            return format!("{BOOK_PREFIX}{}:{}", b.topic.name(), b.level).into();
        }
        self.name().into()
    }

    /// The good a full name ([`Good::key`]) names, if any.
    pub fn parse(name: &str) -> Option<Good> {
        let Some(rest) = name.strip_prefix(BOOK_PREFIX) else {
            return Good::ALL.iter().copied().find(|g| g.name() == name);
        };
        let (topic, level) = rest.split_once(':')?;
        let topic = Topic::ALL.iter().copied().find(|t| t.name() == topic)?;
        let n: u32 = level.parse().ok()?;
        // One way of writing each level: `01` or `+1` names nothing.
        (n >= 1 && n.to_string() == level).then_some(Good::Book(BookOf { topic, level: n }))
    }

    /// What it is about, if it is a Book.
    pub const fn book(self) -> Option<BookOf> {
        if let Good::Book(b) = self {
            Some(b)
        } else {
            None
        }
    }
}

impl Serialize for Good {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.key())
    }
}

impl<'de> Deserialize<'de> for Good {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Name;
        impl serde::de::Visitor<'_> for Name {
            type Value = Good;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a good's name or book:<topic>:<level>")
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Good, E> {
                Good::parse(v).ok_or_else(|| E::custom(format!("no such good: {v}")))
            }
        }
        d.deserialize_str(Name)
    }
}

named_enum! {
/// `PricedGood`: every good but Coins (`Exclude<Good, 'coins'>`), the goods with a price: the plain
/// goods here, and in the TypeScript every Book too (T135.8), which the Rust names as a `Good`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(
    type = r#""food" | "wood" | "stone" | "ironOre" | "iron" | "goldOre" | "spear" | "sword" | "shield" | "armour" | "coal" | "steel" | "steelSword" | "steelShield" | "steelArmour" | "tools" | "bow" | "crossbow" | "arrows" | `book:${string}`"#
)]
pub enum PricedGood {
    Food = "food",
    Wood = "wood",
    Stone = "stone",
    IronOre = "ironOre",
    Iron = "iron",
    GoldOre = "goldOre",
    Spear = "spear",
    Sword = "sword",
    Shield = "shield",
    Armour = "armour",
    Coal = "coal",
    Steel = "steel",
    SteelSword = "steelSword",
    SteelShield = "steelShield",
    SteelArmour = "steelArmour",
    Tools = "tools",
    Bow = "bow",
    Crossbow = "crossbow",
    Arrows = "arrows",
}
}

/// A place on the resident's own tile that goods are taken from or put (`GoodsSpot`), or a vessel
/// beside them (`CONTEXT.md`: Beside a vessel).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum GoodsSpot {
    Ground,
    Storage { storage_id: String },
    Site { site_id: String },
    Carriage { carriage_id: String },
    Resident { resident_id: String },
    Vessel { vessel_id: String },
}

/// Where a store or fetch order takes goods to or from (`GoodsPlace`): a storage, a carriage, or a
/// vessel, loaded from beside it (`CONTEXT.md`: Beside a vessel).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum GoodsPlace {
    Storage { storage_id: String },
    Carriage { carriage_id: String },
    Vessel { vessel_id: String },
}

/// Goods lying on the ground on one tile (`CONTEXT.md`: Pile).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct Pile {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub goods: Stock,
}
