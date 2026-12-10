//! How much the cities of a run rest, by kind of city, what wakes them and what keeps them up: kept
//! by the long runs (`npc_test_world::Runner`) and said at their end. Test-only.

use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};

use csp_shared::balance::NPC_TOWN;
use csp_shared::world::{City, TradeOrgCity, WorldState};
use serde::{Deserialize, Serialize};

use super::{days::rest_of, Noted, RestScratch, DAY};

/// What was seen of the cities of one kind.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    /// The ticks they went through, each city's counted, and those of them at rest.
    pub ticks: u64,
    pub rested: u64,
    /// How often they woke, by why.
    pub wakes: BTreeMap<String, u64>,
    /// What a rest was to end by, as they went to it.
    pub ends: BTreeMap<String, u64>,
    /// What kept them from resting or measuring a day, at each turn of the day.
    pub kept: BTreeMap<String, u64>,
}

/// How a run's cities rested, by kind.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Census {
    pub kinds: BTreeMap<String, Seen>,
}

/// The kinds told apart: an NPC city is a town from as many residents as one is founded with.
pub fn kind_of(world: &WorldState, c: &City) -> &'static str {
    match c.trade_org {
        Some(TradeOrgCity::Hq) => return "HQ",
        Some(TradeOrgCity::Post) => return "trading post",
        None if c.realm_id.is_some() => return "Player's city",
        None => (),
    }
    // all: the residents of a city, resting or awake.
    let n = world.residents.iter().filter(|r| r.city_id.as_ref() == Some(&c.id)).count();
    match n as f64 {
        n if n >= 2.0 * NPC_TOWN.residents => "big NPC town",
        n if n >= NPC_TOWN.residents => "NPC town",
        _ => "NPC village",
    }
}

impl Census {
    /// After each tick.
    pub fn tick(&mut self, world: &WorldState, scratch: &mut RestScratch) {
        let noted = scratch.log.replace(Vec::new()).unwrap_or_default();
        // A city's kind is looked up once an hour, and whenever something came of it.
        let hour = (DAY / 24).max(1);
        if world.tick.is_multiple_of(hour) {
            // all: the cities resting or awake.
            for c in &world.cities {
                let seen = self.kinds.entry(kind_of(world, c).into()).or_default();
                seen.ticks += hour;
                seen.rested += if rest_of(world, &c.id).is_some() { hour } else { 0 };
            }
        }
        for n in noted {
            let (Noted::Kept(id, _) | Noted::Woke(id, _) | Noted::Ends(id, _)) = &n;
            // all: one city, by its id.
            let Some(c) = world.cities.iter().find(|c| c.id == *id) else { continue };
            let seen = self.kinds.entry(kind_of(world, c).into()).or_default();
            let (of, what) = match n {
                Noted::Kept(_, by) => (&mut seen.kept, by.to_string()),
                Noted::Woke(_, why) => (&mut seen.wakes, format!("{why:?}")),
                Noted::Ends(_, by) => (&mut seen.ends, by.to_string()),
            };
            *of.entry(what).or_default() += 1;
        }
    }

    /// Adds what another run saw.
    pub fn add(&mut self, other: Census) {
        for (kind, s) in other.kinds {
            let seen = self.kinds.entry(kind).or_default();
            seen.ticks += s.ticks;
            seen.rested += s.rested;
            for (into, from) in
                [(&mut seen.wakes, s.wakes), (&mut seen.ends, s.ends), (&mut seen.kept, s.kept)]
            {
                for (what, n) in from {
                    *into.entry(what).or_default() += n;
                }
            }
        }
    }

    /// The city-days of all kinds, and the share of them rested.
    pub fn rested(&self) -> (f64, f64) {
        let sum = |of: fn(&Seen) -> u64| self.kinds.values().map(of).sum::<u64>() as f64;
        let ticks = sum(|s| s.ticks);
        (ticks / DAY as f64, sum(|s| s.rested) / ticks.max(1.0))
    }
}

impl Display for Census {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let (days, share) = self.rested();
        writeln!(f, "rest: {:.0} % of {days:.0} city-days", 100.0 * share)?;
        for (kind, s) in &self.kinds {
            let share = 100.0 * s.rested as f64 / s.ticks.max(1) as f64;
            writeln!(f, "rest: {kind}: {share:.0} % of {:.0}", s.ticks as f64 / DAY as f64)?;
            for (what, of) in [("wakes", &s.wakes), ("rests until", &s.ends), ("kept up", &s.kept)]
            {
                let mut most: Vec<_> = of.iter().map(|(by, n)| (*n, by)).collect();
                most.sort_by(|a, b| b.cmp(a));
                let all: Vec<String> = most.iter().map(|(n, by)| format!("{by} {n}")).collect();
                if !all.is_empty() {
                    writeln!(f, "rest:   {what}: {}", all.join(", "))?;
                }
            }
        }
        Ok(())
    }
}
