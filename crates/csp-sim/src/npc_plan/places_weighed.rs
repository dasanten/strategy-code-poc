//! What a place at a workplace is worth to a hand of an NPC city (`CONTEXT.md`: Stance; ADR 0039): how
//! the share-out (`npc_plan::share_out`) and the question what a spare hand would do next weigh it.

use std::collections::{HashMap, HashSet};

use csp_shared::balance::NpcJobWeights;
use csp_shared::terrain::wrap_distance;
use csp_shared::world::{BuildingKind, City, CityJob, Good, WorldState};

use super::Places;
use crate::npc_chain::{chain_good, chain_input, chain_store_index, holds_batch, Shortage};
use crate::npc_scores::{
    blended_score, job_score, job_weights, place_cost, Considerations, ScoredJob,
};
use crate::queries::names::held_in;

/// What weighs on a job at a workplace besides what it is for (`CONTEXT.md`: Stance; ADR 0039): the
/// way from the storage, the danger places by it, and the crew already there.
pub(super) struct Weighs<'a> {
    city: &'a City,
    pub(super) weights: NpcJobWeights,
    /// Where its storage stands.
    from: Option<(f64, f64)>,
    /// How much the city lacks of each good it is short of.
    share_of: HashMap<Good, f64>,
    size: i32,
}

impl<'a> Weighs<'a> {
    pub(super) fn of(world: &WorldState, city: &'a City, short: &[Shortage], size: i32) -> Self {
        let store = chain_store_index(world, city);
        Weighs {
            city,
            weights: job_weights(city),
            from: store.map(|s| (world.buildings[s].x, world.buildings[s].y)),
            share_of: short.iter().map(|s| (s.good, s.share)).collect(),
            size,
        }
    }

    /// `mine` when the one weighing it is of the crew there.
    pub(super) fn at(
        &self,
        world: &WorldState,
        held: &Places,
        b: usize,
        mine: bool,
    ) -> Considerations {
        let place = &world.buildings[b];
        let Some(from) = self.from else { return Considerations::default() };
        let tile = |(x, y): (f64, f64)| (x as i32, y as i32);
        let to = (place.x, place.y);
        Considerations {
            distance: wrap_distance(self.size, tile(from), tile(to)),
            danger: crate::npc_threat::danger_by_way(self.city, from, to, self.size),
            crew: (held.taken(place) - i64::from(mine)) as f64,
        }
    }

    pub(super) fn cost(&self, world: &WorldState, held: &Places, b: usize) -> f64 {
        place_cost(self.at(world, held, b, false), &self.weights)
    }

    /// What a job at the workplace `place` is worth to who holds it: what its good lacks, less what
    /// the place costs, or only going back.
    pub(super) fn held(&self, world: &WorldState, held: &Places, place: Option<usize>) -> f64 {
        let place = place.filter(|&b| world.buildings[b].kind != BuildingKind::Farm);
        let good = place.and_then(|b| chain_good(world, &world.buildings[b]));
        let (Some(place), Some(good)) = (place, good) else {
            return job_score(ScoredJob::Short { share: 0.0 });
        };
        let Some(&share) = self.share_of.get(&good) else { return job_score(ScoredJob::Back) };
        let at = self.at(world, held, place, true);
        blended_score(ScoredJob::Short { share }, at, &self.weights)
    }
}

/// What the next spare hand of the city would work for, of all that leads to what it is `short` of:
/// what the place that scores highest makes (`share_out`). Only asked, as a city goes to rest
/// (`resting::asks`).
pub fn next_for(world: &WorldState, city: &City, short: &[Shortage], size: i32) -> Option<Good> {
    let plan = world.city_plans.get(&city.id)?;
    let own: Vec<usize> = crate::npc_chain::own_workplace_indices(world, city)
        .into_iter()
        .filter(|&b| {
            world.buildings[b].site.is_none()
                && !crate::npc_growth::on_dry_node(world, &world.buildings[b])
        })
        .collect();
    let place_of = |job: &CityJob| {
        own.iter().copied().find(|&b| Some(&world.buildings[b].id) == job.building_id.as_ref())
    };
    let mut held = Places::new(world, &[]);
    plan.jobs.values().filter_map(place_of).for_each(|b| held.take(&world.buildings[b]));
    let weighs = Weighs::of(world, city, short, size);
    let cost = |world: &WorldState, held: &Places, b: usize| weighs.cost(world, held, b);
    let storage = chain_store_index(world, city);
    let best = short.iter().filter_map(|s| {
        let b = short_place(world, city, s.good, &own, &held, storage, &cost)?;
        let job = ScoredJob::Short { share: s.share };
        Some((blended_score(job, weighs.at(world, &held, b, false), &weighs.weights), b))
    });
    // The first of equals, as it ranks its offers.
    let best = best.reduce(|best, next| if next.0 > best.0 { next } else { best });
    chain_good(world, &world.buildings[best?.1])
}

/// The workplace a spare hand goes to for a good short (`shortPlace`): of the city's finished
/// workplaces, one with room that makes it; for a good a workplace processes, only while the
/// storage holds a batch of its input, else the workplace of an input it lacks.
pub(super) fn short_place(
    world: &WorldState,
    city: &City,
    good: Good,
    own: &[usize],
    held: &Places,
    storage: Option<usize>,
    cost: &dyn Fn(&WorldState, &Places, usize) -> f64,
) -> Option<usize> {
    let stock = storage.and_then(|s| world.buildings[s].stock.as_ref());
    #[allow(clippy::too_many_arguments)]
    fn work_for(
        world: &WorldState,
        city: &City,
        g: Good,
        own: &[usize],
        held: &Places,
        stock: Option<&csp_shared::world::Stock>,
        seen: &mut HashSet<Good>,
        cost: &dyn Fn(&WorldState, &Places, usize) -> f64,
    ) -> Option<usize> {
        if !seen.insert(g) {
            return None;
        }
        if let Some(input) = chain_input(world, city, g).filter(|i| !holds_batch(stock, i)) {
            for (from, n) in &input {
                if held_in(stock, *from) >= *n {
                    continue;
                }
                if let Some(place) = work_for(world, city, *from, own, held, stock, seen, cost) {
                    return Some(place);
                }
            }
            return None;
        }
        // Of those with room, the one that costs least; the first of equals (ADR 0039).
        let mut best: Option<(usize, f64)> = None;
        for &b in own {
            if chain_good(world, &world.buildings[b]) != Some(g)
                || held.room(&world.buildings[b]) <= 0.0
            {
                continue;
            }
            let c = cost(world, held, b);
            if best.is_none_or(|(_, least)| c < least) {
                best = Some((b, c));
            }
        }
        best.map(|(b, _)| b)
    }
    work_for(world, city, good, own, held, stock, &mut HashSet::new(), cost)
}
