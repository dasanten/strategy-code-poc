//! NPC cities research (`docs/context/research.md`: NPC cities research, A daughter city, The
//! Trade Organization; ADR 0050). Each NPC city is a realm of its own here, its knowledge kept
//! under its city's id. It builds an Academy (`wants_academy`, a project of `npc_growth`), its
//! planning pass picks the topic (`pick_topic`) and puts scholars in it from its spare hands
//! (`plan_scholars`), and between passes it hands them the game's Research default
//! (`start_research`). What the topic still takes is in its reserve (`topic_goods`). A daughter
//! knows what its mother knew at the founding, a city that becomes self-managed what its realm
//! knew (`inherit_knowledge`). The Trade Organization researches nothing.

use std::collections::HashSet;

use csp_shared::balance::{
    ACADEMY_MAX_SCHOLARS, MAP_SIZE, NPC_SCHOLAR_SHARE, NPC_SCHOLAR_START_DAYS,
};
use csp_shared::world::{
    Building, BuildingKind, City, CityJob, CityJobKind, Good, Resident, Stance, Stock, Task,
    Temperament, Topic, WorldState,
};
use serde_json::json;

use crate::npc_behaviour::{default_script, npc_home, Jobs};
use crate::research::{goods_for, is_academy, knows, level_cost, next_level, topic_problem};
use crate::world_index::building_index;

/// The Academies, finished or begun, in the city's area: like a workplace an Academy has no owner
/// and belongs to no city (`docs/context/research.md`: Academy), so its city finds it there, as
/// it does its training ground. The map is the game's (`MAP_SIZE`): the reserve, which asks too,
/// knows no other. The city's buildings are read once for all Academies (`in_city_area` reads
/// them for each): it is asked once a tick for each awake city (T135.10).
fn academies<'w>(world: &'w WorldState, city: &City) -> impl Iterator<Item = &'w Building> {
    use crate::queries::city::is_city_building;
    use csp_shared::balance::CITY_AREA_MARGIN;
    use csp_shared::footprint::near_footprint;
    let own: Vec<_> = crate::world_index::city_buildings(world, &city.id)
        .filter(|b| is_city_building(b))
        .map(crate::queries::names::placed)
        .collect();
    let margin = CITY_AREA_MARGIN as i32;
    crate::world_index::buildings_of_kinds(world, &[BuildingKind::Academy]).map(|(_, b)| b).filter(
        move |b| {
            let at = (b.x as i32, b.y as i32);
            own.iter().any(|&p| near_footprint(p, at, margin, MAP_SIZE))
        },
    )
}

/// The city's Academy: its first finished, standing one.
pub fn npc_academy<'w>(world: &'w WorldState, city: &City) -> Option<&'w Building> {
    academies(world, city).find(|b| is_academy(b))
}

/// Whether it has an Academy, finished or begun.
fn has_academy(world: &WorldState, city: &City) -> bool {
    academies(world, city).next().is_some()
}

/// Whether an NPC city wants to build its Academy now (`docs/context/research.md`: NPC cities
/// research): it has none, finished or begun, holds a food surplus with its Food at its reserve,
/// and there is a topic it could research. Its hands go to what is short first: while a good it
/// can make is short it builds none, unless research is the way to a short good it can't make yet
/// (decided overnight, T135.9). Never a Trade Org city.
pub fn wants_academy(world: &WorldState, city: &City, size: i32) -> bool {
    if city.trade_org.is_some()
        || has_academy(world, city)
        || !crate::queries::city::has_food_surplus(world, city)
        || crate::npc_growth::food_below_reserve(world, city)
    {
        return false;
    }
    let short = crate::npc_chain::short_goods(world, city, size, None);
    if short.is_empty() {
        return pick_topic(world, city, size).is_some();
    }
    short_way(world, city, size, &short).is_some()
}

/// Whether research is the way to a good an NPC city is short of and can't make yet: then its
/// Academy doesn't wait for its founding party's Wood and Stone (`lacks_past_party`).
pub fn researches_for_short(world: &WorldState, city: &City) -> bool {
    let short = crate::npc_chain::short_goods(world, city, MAP_SIZE, None);
    short_way(world, city, MAP_SIZE, &short).is_some()
}

/// The first topic on the way to a short good the city can't make yet, if it could take one up.
fn short_way(world: &WorldState, city: &City, size: i32, short: &[Good]) -> Option<Topic> {
    let home = npc_home(world, &city.id).map(|h| (h.x as i32, h.y as i32))?;
    let picker = Picker { world, city, home, size };
    short.iter().filter_map(|&g| topic_making(g)).find_map(|t| picker.way_to(t))
}

/// The topics a stance puts first, then a temperament (`docs/context/research.md`: NPC cities
/// research: what suits its temperament and stance). Smithing leads each temperament's list: it is
/// the gate to Tools, Spears and most later topics (decided overnight, T135.9).
fn stance_topics(stance: Option<Stance>) -> &'static [Topic] {
    match stance {
        Some(Stance::Fortify) => &[Topic::Masonry, Topic::Towers, Topic::Archery],
        Some(Stance::Trade) => &[Topic::Minting, Topic::Boats],
        Some(Stance::Retaliate) => &[Topic::Arms, Topic::Archery, Topic::Siege],
        Some(Stance::Grow) | Some(Stance::Expand) => &[Topic::CropRotation],
        None => &[],
    }
}

fn temperament_topics(temperament: Option<Temperament>) -> &'static [Topic] {
    match temperament {
        Some(Temperament::Militarist) => &[
            Topic::Smithing,
            Topic::Arms,
            Topic::Drill,
            Topic::Archery,
            Topic::Steel,
            Topic::Siege,
            Topic::Crossbows,
            Topic::Catapults,
        ],
        Some(Temperament::Merchant) => {
            &[Topic::Smithing, Topic::Minting, Topic::Boats, Topic::Ships, Topic::CropRotation]
        }
        Some(Temperament::Settler) | None => &[
            Topic::Smithing,
            Topic::CropRotation,
            Topic::Masonry,
            Topic::IronPloughs,
            Topic::Towers,
        ],
    }
}

/// What picks a topic for a city: what it knows and whether a topic's goods can come.
struct Picker<'w> {
    world: &'w WorldState,
    city: &'w City,
    home: (i32, i32),
    size: i32,
}

impl Picker<'_> {
    /// Whether every good the topic's next level takes is held or can come to the city
    /// (`npc_supply`): a topic waiting on a good it has no way to get would hold its Academy for
    /// ever.
    fn goods_can_come(&self, topic: Topic) -> bool {
        let level = next_level(self.world, &self.city.id, topic);
        let (_, goods) = level_cost(topic, level);
        let stock = crate::queries::npc_trade::npc_city_stock(self.world, self.city);
        goods.iter().all(|(&g, &n)| {
            crate::queries::names::held(&stock, g) >= n
                || crate::npc_supply::can_come(self.world, self.city, self.home, g, self.size)
        })
    }

    /// Whether the city could take the topic up now.
    fn takes(&self, topic: Topic) -> bool {
        topic_problem(self.world, &self.city.id, topic).is_none() && self.goods_can_come(topic)
    }

    /// The first topic on the way to `topic` it could take up now (`docs/context/research.md`:
    /// Topic tree): the topic itself, or the first need it lacks, its needs in order. None once it
    /// knows it, or with no way there.
    fn way_to(&self, topic: Topic) -> Option<Topic> {
        if !topic.spec().improvement() && knows(self.world, &self.city.id, topic) {
            return None;
        }
        if topic_problem(self.world, &self.city.id, topic).is_none() {
            return self.goods_can_come(topic).then_some(topic);
        }
        topic
            .spec()
            .needs
            .iter()
            .filter(|&&n| !knows(self.world, &self.city.id, n))
            .find_map(|&n| self.way_to(n))
    }
}

/// The unlocking topic that lets a realm make `good`, if one does.
fn topic_making(good: Good) -> Option<Topic> {
    Topic::ALL.iter().copied().find(|t| !t.spec().improvement() && t.spec().makes.contains(&good))
}

/// The topic an NPC city's planner picks for its Academy (`docs/context/research.md`: NPC cities
/// research): first the way to a good it is short of and can't make yet; else the topic it works
/// on, while it can go on with it; else what suits its stance and temperament, then any other
/// unlocking topic; then the improvement topic whose next level costs least. Only topics whose
/// goods can come. None for a Trade Org city, which researches nothing.
pub fn pick_topic(world: &WorldState, city: &City, size: i32) -> Option<Topic> {
    if city.trade_org.is_some() {
        return None;
    }
    let home = npc_home(world, &city.id).map(|h| (h.x as i32, h.y as i32))?;
    let picker = Picker { world, city, home, size };
    let short = crate::npc_chain::short_goods(world, city, size, None);
    if let Some(t) = short_way(world, city, size, &short) {
        return Some(t);
    }
    let current = world.city_plans.get(&city.id).and_then(|p| p.research);
    if let Some(t) = current.filter(|&t| picker.takes(t)) {
        return Some(t);
    }
    // A topic it holds a Book of, which costs it a fraction (`docs/context/research.md`: Book).
    if let Some(t) = book_topic(world, city).filter(|&t| picker.takes(t)) {
        return Some(t);
    }
    let preferred = stance_topics(city.stance)
        .iter()
        .chain(temperament_topics(city.temperament))
        .chain(Topic::ALL.iter().filter(|t| !t.spec().improvement()));
    let mut seen = HashSet::new();
    for &t in preferred {
        if seen.insert(t) {
            if let Some(way) = picker.way_to(t) {
                return Some(way);
            }
        }
    }
    Topic::ALL.iter().copied().filter(|t| t.spec().improvement() && picker.takes(*t)).min_by(
        |a, b| {
            let cost = |t: Topic| level_cost(t, next_level(world, &city.id, t)).0;
            cost(*a).total_cmp(&cost(*b))
        },
    )
}

/// A topic whose next level a Book in its storages helps with, the first in the order of `Topic`:
/// an NPC city learns from the Books it holds (`docs/context/research.md`: NPC cities research).
fn book_topic(world: &WorldState, city: &City) -> Option<Topic> {
    let stock = crate::queries::npc_trade::npc_city_stock(world, city);
    Topic::ALL.iter().copied().find(|&t| {
        let level = next_level(world, &city.id, t);
        stock.iter().any(|(&g, &n)| n >= 1.0 && crate::research::books::helps(g, t, level))
    })
}

/// What its Academy's topic still takes, for its reserve (`docs/context/research.md`: NPC cities
/// research: it keeps the goods its topic takes in its reserve): what is left of the level, less
/// what lies at the Academy already. Nothing without a finished Academy or a topic.
pub fn topic_goods(world: &WorldState, city: &City) -> Stock {
    let Some(topic) = world.city_plans.get(&city.id).and_then(|p| p.research) else {
        return Stock::new();
    };
    let Some(academy) = npc_academy(world, city) else { return Stock::new() };
    if topic_problem(world, &city.id, topic).is_some() {
        return Stock::new();
    }
    let level = next_level(world, &city.id, topic);
    let cost = crate::research::books::cost_at(world, academy, topic, level);
    let progress = world
        .research
        .get(&city.id)
        .and_then(|r| r.progress.get(&topic))
        .cloned()
        .unwrap_or_default();
    goods_for(&cost, &progress, cost.0)
        .into_iter()
        .map(|(g, n)| (g, (n - crate::research::held_at(world, academy, g)).max(0.0)))
        .filter(|&(_, n)| n > 0.0)
        .collect()
}

/// Picks its Academy's topic at a planning pass (`pick_topic`) and keeps it in its plan.
pub fn plan_topic(world: &mut WorldState, city: &City, size: i32) {
    let topic = if has_academy(world, city) || wants_academy(world, city, size) {
        pick_topic(world, city, size)
    } else {
        None
    };
    if let Some(plan) = world.city_plans.get_mut(&city.id) {
        plan.research = topic;
    }
}

/// Puts scholars in its Academy at a planning pass (`docs/context/research.md`: NPC cities
/// research: scholars come from its spare hands, after Food and what is short). From `spare`, the
/// spare hands nothing short had a use for, those who were its scholars first, then the idle and
/// those working for surplus; never its road crew or scouts. While its Food is above its reserve it
/// keeps one scholar in five of its grown residents (`NPC_SCHOLAR_SHARE`, Daniel, 2026-12-17):
/// past its spare hands, from its farmers beyond those that feed it, never from those working for
/// other goods: one in five is the most it aims for, fewer when its farms spare no more. Up to
/// `ACADEMY_MAX_SCHOLARS`, none while its Food runs short, and below its reserve no new one and
/// none past what its spare hands give. Returns them.
pub fn plan_scholars(
    world: &WorldState,
    city: &City,
    spare: &[usize],
    jobs: &mut Jobs,
    old_jobs: &Jobs,
    food_short: bool,
) -> Vec<usize> {
    let Some(academy) = npc_academy(world, city) else { return Vec::new() };
    let topic = world.city_plans.get(&city.id).and_then(|p| p.research);
    if topic.is_none() || city.trade_org.is_some() || food_short {
        return Vec::new();
    }
    let was = |i: usize| {
        old_jobs.get(&world.residents[i].id).is_some_and(|j| {
            j.kind == CityJobKind::Research && j.building_id.as_deref() == Some(&academy.id)
        })
    };
    let scouts = world.city_plans.get(&city.id).and_then(|p| p.scouts.as_ref());
    let kind = |i: usize| jobs.get(&world.residents[i].id).map(|j| j.kind);
    let free = |i: usize| {
        let r = &world.residents[i];
        r.carrying.is_none()
            && !scouts.is_some_and(|s| s.contains_key(&r.id))
            && jobs.get(&r.id).is_none_or(|j| {
                matches!(
                    j.kind,
                    CityJobKind::Idle
                        | CityJobKind::Work
                        | CityJobKind::Farm
                        | CityJobKind::Research
                ) && !crate::npc_founding::called_home(j)
            })
    };
    let food = ScholarFood::of(world, city);
    let new_ones = food != ScholarFood::Below;
    // A spare hand at a farm farms past those that feed it: they went to it for surplus Food.
    let farms = |i: usize| kind(i) == Some(CityJobKind::Farm);
    let idle = |i: usize| kind(i).is_none_or(|k| k != CityJobKind::Work && k != CityJobKind::Farm);
    let works = |i: usize| kind(i) == Some(CityJobKind::Work);
    // Those called home for its founding party and its scouts out or on their way home aside, its
    // scholars go on, and the idle join them; of those at surplus work, half at most, rounded up,
    // and none working for a good still below its reserve (Tools for its workers): the others go on
    // with it (decided overnight, T135.9).
    let hands: Vec<usize> = spare.iter().copied().filter(|&i| free(i)).collect();
    let mut working: Vec<usize> = hands.iter().copied().filter(|&i| !was(i) && works(i)).collect();
    let half = working.len().div_ceil(2);
    // A scholar the pass put back at a farm farms there, but while one in five apply.
    let mut picked: Vec<usize> = hands.iter().copied().filter(|&i| was(i) && !farms(i)).collect();
    if !new_ones {
        // Below its reserve those past what its spare hands give stop at once.
        let at_work = hands.iter().filter(|&&i| works(i)).count();
        let given = hands.iter().filter(|&&i| idle(i)).count() + at_work.div_ceil(2);
        picked.truncate(given);
    } else {
        let share = scholar_share(world, city);
        let farmed: Vec<usize> = hands.iter().copied().filter(|&i| was(i) && farms(i)).collect();
        let room = share.saturating_sub(picked.len()).min(farmed.len());
        picked.extend(&farmed[..room]);
        picked.extend(hands.iter().copied().filter(|&i| !was(i) && idle(i)));
        // Those working for the good it holds most of past its reserve first.
        let stock = crate::queries::npc_trade::npc_city_stock(world, city);
        let reserve = crate::queries::npc_trade::npc_reserve(world, city);
        let past = |i: usize| {
            let good = jobs
                .get(&world.residents[i].id)
                .and_then(|j| j.building_id.as_deref())
                .and_then(|b| building_index(world, b))
                .and_then(|b| crate::npc_chain::chain_good(world, &world.buildings[b]));
            good.map_or(0.0, |g| {
                use crate::queries::names::held;
                held(&stock, g) - held(&reserve, g)
            })
        };
        working.retain(|&i| !was(i) && past(i) >= 0.0);
        working.sort_by(|&a, &b| past(b).total_cmp(&past(a)));
        let more = half.saturating_sub(picked.len()).min(working.len());
        picked.extend(working.drain(..more));
        // Well above its reserve, up to one in five of its grown residents from its farmers past
        // those that feed it.
        if food == ScholarFood::Above {
            let farmers = hands.iter().copied().filter(|&i| !was(i) && farms(i));
            let room = share.saturating_sub(picked.len());
            picked.extend(farmers.take(room));
        }
    }
    // With none, one scholar still while research is the way to a good it is short of and can't
    // make yet, from those working at a workplace other than a farm: a small city is short of Wood
    // or Stone nearly always, and without one it would never learn the way to what it can't make
    // (T135.9, Daniel to confirm).
    if picked.is_empty() && new_ones && researches_for_short(world, city) {
        let worker = jobs
            .iter()
            .filter(|(_, j)| j.kind == CityJobKind::Work)
            .filter(|(_, j)| {
                j.building_id.as_deref().and_then(|b| building_index(world, b)).is_none_or(|b| {
                    world.buildings[b].kind != csp_shared::world::BuildingKind::Farm
                })
            })
            .filter_map(|(id, _)| crate::world_index::resident_index(world, id))
            .filter(|&i| world.residents[i].carrying.is_none())
            .min_by_key(|&i| !was(i));
        picked.extend(worker);
    }
    picked.truncate(ACADEMY_MAX_SCHOLARS as usize);
    for &i in &picked {
        let job = CityJob {
            kind: CityJobKind::Research,
            building_id: Some(academy.id.clone()),
            target_id: None,
            stable_id: None,
            ground_id: None,
            subject: None,
        };
        jobs.insert(world.residents[i].id.clone(), job);
    }
    picked
}

/// How an NPC city's Food stands for its scholars (`plan_scholars`): below its reserve, above it
/// by less than `NPC_SCHOLAR_START_DAYS` of its eating, or above that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScholarFood {
    Below,
    Near,
    Above,
}

impl ScholarFood {
    fn of(world: &WorldState, city: &City) -> Self {
        use crate::queries::names::held;
        use crate::queries::npc_trade::{npc_city_stock, npc_reserve};
        if crate::npc_growth::food_below_reserve(world, city) {
            return ScholarFood::Below;
        }
        let food = held(&npc_city_stock(world, city), Good::Food);
        let reserve = held(&npc_reserve(world, city), Good::Food);
        let gap = crate::queries::city::city_food_use(world, city, NPC_SCHOLAR_START_DAYS);
        if food > reserve + gap {
            ScholarFood::Above
        } else {
            ScholarFood::Near
        }
    }
}

/// One scholar in five of an NPC city's grown residents (`NPC_SCHOLAR_SHARE`), rounded down, up to
/// the room in its Academy.
fn scholar_share(world: &WorldState, city: &City) -> usize {
    let tick = world.tick as f64;
    let grown = crate::queries::city::city_residents(world, &city.id)
        .iter()
        .filter(|r| crate::queries::residents::can_work(r.born_at, tick))
        .count();
    ((grown as f64 * NPC_SCHOLAR_SHARE).floor() as usize).min(ACADEMY_MAX_SCHOLARS as usize)
}

/// The Academy a resident researches at by the Research default, if any.
fn researching_at(r: &Resident) -> Option<&str> {
    let s = r.script.as_ref().filter(|s| s.task == Some(Task::Research))?;
    s.memory.get("academyId").and_then(|v| v.as_str())
}

/// Whether its scholars stop researching this tick whatever their plan says: its Food runs short
/// (`docs/context/research.md`: NPC cities research: after Food). Asked once a city a tick.
pub fn research_halted(world: &WorldState, city: &City) -> bool {
    city.trade_org.is_none() && has_academy(world, city) && crate::npc_plan::food_short(world, city)
}

/// Whether a resident researches by the Research default.
pub fn researches(r: &Resident) -> bool {
    researching_at(r).is_some()
}

/// Between passes: whether a scholar stops (`step_npc_cities`, when the pass just ran). One whose
/// job is no longer research at that Academy, and every scholar while its Academy's topic is not
/// the one its plan picked, so they start again with it.
pub fn stops_research(
    world: &WorldState,
    city: &City,
    r: &Resident,
    job: Option<&CityJob>,
) -> bool {
    let Some(at) = researching_at(r) else { return false };
    let kept = job
        .is_some_and(|j| j.kind == CityJobKind::Research && j.building_id.as_deref() == Some(at));
    if !kept {
        return true;
    }
    let picked = world.city_plans.get(&city.id).and_then(|p| p.research);
    let academy = building_index(world, at).map(|b| &world.buildings[b]);
    picked.is_some() && academy.is_some_and(|a| a.topic != picked)
}

/// Hands a scholar with nothing to do the game's Research default at the Academy their job names,
/// with the topic its plan picked (`docs/context/research.md`: NPC cities research). False while
/// the Academy isn't finished or standing, and while its Food runs short (`research_halted`).
pub fn start_research(world: &mut WorldState, city: &City, i: usize, job: &CityJob) -> bool {
    if research_halted(world, city) {
        return false;
    }
    let Some(b) = job.building_id.as_deref().and_then(|id| building_index(world, id)) else {
        return false;
    };
    let academy = &world.buildings[b];
    if !is_academy(academy) {
        return false;
    }
    let topic = world.city_plans.get(&city.id).and_then(|p| p.research).map(|t| t.name());
    let memory = json!({
        "academyId": academy.id,
        "at": { "x": academy.x, "y": academy.y },
        "topic": topic,
    });
    world.residents[i].script = Some(default_script(Task::Research, memory));
    true
}

/// What `from` (a realm or an NPC city) knows, `to` (an NPC city) knows from now on too, each
/// topic at the higher of their levels (`docs/context/research.md`: A daughter city; NPC cities
/// research: a self-managed city goes on with its realm's knowledge). Progress stays with `from`,
/// and what `to` had begun of a level it knows now is over.
pub fn inherit_knowledge(world: &mut WorldState, from: &str, to: &str) {
    let known: Vec<(Topic, u32)> = crate::research::knowledge::known_topics(world, from);
    if known.is_empty() {
        return;
    }
    let entry = world.research.entry(to.to_string()).or_default();
    for (topic, level) in known {
        let had = entry.known.get(&topic).copied().unwrap_or(0);
        if level > had {
            entry.known.insert(topic, level);
            entry.progress.shift_remove(&topic);
        }
    }
}

#[cfg(test)]
mod tests;

/// For tests of other rules: the city knows every topic that makes a good, as a city with its
/// buildings will once they are locked (T135.10), so research is no way to what it is short of;
/// none with an effect of its own (Crop rotation), which would change the staging.
#[cfg(test)]
pub fn know_unlocking(world: &mut WorldState, city_id: &str) {
    let known = &mut world.research.entry(city_id.to_string()).or_default().known;
    for t in Topic::ALL.iter().filter(|t| !t.spec().makes.is_empty()) {
        known.insert(*t, 1);
    }
}

/// For tests of other rules: a finished Academy in the city's layout, so the staged city builds
/// none (its scholars still come from its spare hands).
#[cfg(test)]
pub fn give_academy(
    world: &mut WorldState,
    terrain: &csp_shared::terrain::TerrainMap,
    city_id: &str,
) {
    let city = world.cities.iter().find(|c| c.id == city_id).expect("a city").clone();
    let home = npc_home(world, city_id).expect("a home").clone();
    let (x, y) =
        crate::npc_growth::house_tile(world, &city, &home, terrain, None, BuildingKind::Academy)
            .expect("room for an Academy");
    let id = format!("academy-{city_id}");
    let academy =
        crate::test_support::building(&id, BuildingKind::Academy, None, f64::from(x), f64::from(y));
    world.buildings.push(academy);
}
