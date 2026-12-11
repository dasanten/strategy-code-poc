//! The world's territory (`CONTEXT.md`: Territory), brought up to date once a game hour. Derived from the
//! world, never saved; shown only, so being up to a game hour old matters to no rule.

use std::collections::HashMap;

use csp_shared::terrain::TerrainMap;
use csp_shared::time::TICKS_PER_GAME_HOUR;
use csp_shared::world::{CityRest, WorldState};

use crate::queries::territory::{
    city_organization, city_source, city_strength, guarded_workplaces, territory_from,
    ControlSource, Spread, Territory,
};

/// What a source projected when territory was last worked out.
#[derive(Debug, Clone)]
struct Kept {
    source: ControlSource,
    spread: Spread,
    /// The tick its city went to rest at, if it rested then.
    rested: Option<u64>,
}

/// Keeps the world's territory (`TerritoryTracker`). After the first time only the land around what
/// changed is worked out again. Of a city at rest since the last time only the people are counted: its
/// buildings stand as they did, but those of its people who are away may die, and others may come to
/// live in it (ADR 0049).
#[derive(Debug, Clone, Default)]
pub struct TerritoryTracker {
    pub current: Option<Territory>,
    /// The sources it was worked out from, by their id and whose they are.
    kept: HashMap<(String, String), Kept>,
}

impl TerritoryTracker {
    /// Brings the territory up to date when a game hour has passed since the last time; true if it
    /// did.
    pub fn update(&mut self, world: &WorldState, terrain: &TerrainMap) -> bool {
        let fresh = self
            .current
            .as_ref()
            .is_some_and(|t| (world.tick as f64 - t.tick as f64) < TICKS_PER_GAME_HOUR);
        if fresh {
            return false;
        }
        let size = terrain.size;
        let mut before = std::mem::take(&mut self.kept);
        let mut gone: Vec<ControlSource> = Vec::new();
        // What was looked at again: the source now, since when its city rests, and what was kept.
        let mut looked_at: Vec<(ControlSource, Option<u64>, Option<Kept>)> = Vec::new();
        // all: a city holds its land, resting or not; of one that rests only the people are counted.
        for city in &world.cities {
            let key = (city.id.clone(), city_organization(city).to_string());
            let rested = match world.city_rests.get(&city.id) {
                Some(CityRest::Resting(r)) => Some(r.since),
                Some(CityRest::Measuring(_) | CityRest::Measured(_)) | None => None,
            };
            match before.remove(&key) {
                Some(k)
                    if rested.is_some()
                        && k.rested == rested
                        && k.source.strength == city_strength(world, city, size) =>
                {
                    self.kept.insert(key, k);
                }
                was => match city_source(world, city, size) {
                    Some(source) => looked_at.push((source, rested, was)),
                    None => gone.extend(was.map(|k| k.source)),
                },
            }
        }
        for source in guarded_workplaces(world, size) {
            let was = before.remove(&(source.id.clone(), source.owner.clone()));
            looked_at.push((source, None, was));
        }
        gone.extend(before.into_values().map(|k| k.source));
        let mut come: Vec<(String, String)> = Vec::new();
        for (source, rested, was) in looked_at {
            let key = (source.id.clone(), source.owner.clone());
            let spread = match was {
                Some(k) if k.source == source => k.spread,
                was => {
                    gone.extend(was.map(|k| k.source));
                    come.push(key.clone());
                    Spread::of(&source, size)
                }
            };
            self.kept.insert(key, Kept { source, spread, rested });
        }
        match self.current.as_mut().filter(|t| t.size == size && !t.crowded()) {
            Some(current) => {
                let sources: Vec<(&ControlSource, Spread)> =
                    self.kept.values().map(|k| (&k.source, k.spread)).collect();
                let come: Vec<&ControlSource> = come.iter().map(|k| &self.kept[k].source).collect();
                current.bring_to(world.tick, &sources, &gone.iter().collect::<Vec<_>>(), &come);
            }
            None => {
                let sources: Vec<ControlSource> =
                    self.kept.values().map(|k| k.source.clone()).collect();
                self.current = Some(territory_from(world.tick, size, &sources));
            }
        }
        true
    }
}

#[cfg(test)]
mod tests;
