//! What a city holds and what a day of it changed (`CONTEXT.md`: Measured day): the count of
//! everything its home routine works on, taken at the start and the end of its measured day.

use std::collections::BTreeSet;
use std::hash::Hash;

use csp_shared::balance::PATCH_SIZE;
use csp_shared::world::{
    BuildingCount, CityCount, CityRest, Good, HorseCount, MeasuredDay, Measuring, Resident,
    ResidentCount, StatRecord, Stock, Tile, WorldState,
};
use indexmap::IndexMap;

use super::home::at_home;
use crate::gathering::patch_now;
use crate::queries::reach::Reaches;
use crate::queries::residents::{can_work, is_down};
use crate::ruins::standing;
use crate::world_index::{building_by_id, resident_by_id};

/// What each of `cities` holds now, in their order. All in one pass, as it goes through the whole
/// world; asked only at the turn of a day.
// all: what stands and lies in a city's reach; a city that rests is not asked for.
pub fn count_cities(
    world: &WorldState,
    reaches: &Reaches,
    cities: &BTreeSet<String>,
) -> IndexMap<String, CityCount> {
    let mut out: IndexMap<String, CityCount> =
        cities.iter().map(|c| (c.clone(), CityCount::default())).collect();
    if out.is_empty() {
        return out;
    }
    let count_wear = |holder: &str, c: &mut CityCount| {
        if let Some(wear) = world.wear.get(holder) {
            let worn = wear.iter().map(|(g, pieces)| (*g, pieces.iter().sum())).collect();
            c.wear.insert(holder.to_string(), worn);
        }
    };
    for (i, b) in world.buildings.iter().enumerate() {
        let Some(c) = reaches.city_of_building(world, i).and_then(|c| out.get_mut(c)) else {
            continue;
        };
        c.standing += i64::from(standing(b));
        let work = b.site.as_ref().or(b.repair.as_ref());
        let count = BuildingCount {
            stock: b.stock.clone().unwrap_or_default(),
            delivered: work.map(|s| s.delivered.clone()).unwrap_or_default(),
            work: work.map_or(0.0, |s| s.work),
            decay: b.decay.unwrap_or(0.0),
        };
        if b.stock.is_some() || count != BuildingCount::default() {
            c.buildings.insert(b.id.clone(), count);
        }
        count_wear(&b.id, c);
    }
    for p in &world.piles {
        if let Some(c) = reaches.city_at(p.x as i32, p.y as i32).and_then(|c| out.get_mut(c)) {
            c.piles.insert(p.id.clone(), p.goods.clone());
            count_wear(&p.id, c);
        }
    }
    for k in &world.carriages {
        let at = reaches.city_of(k.city_id.as_deref(), k.x, k.y);
        if let Some(c) = at.and_then(|c| out.get_mut(c)) {
            c.carriages.insert(k.id.clone(), k.load.clone());
            count_wear(&k.id, c);
        }
    }
    for n in &world.nodes {
        let Some(stock) = &n.stock else { continue };
        if let Some(c) = reaches.city_at(n.x as i32, n.y as i32).and_then(|c| out.get_mut(c)) {
            c.nodes.insert(n.id.clone(), stock.left);
        }
    }
    for p in &world.patches {
        if let Some(c) = reaches.city_at(p.x, p.y).and_then(|c| out.get_mut(c)) {
            c.patches.insert(format!("{},{}", p.x, p.y), PATCH_SIZE - patch_now(p, world.tick));
        }
    }
    for r in &world.residents {
        if let Some(c) = at_home(reaches, r).and_then(|c| out.get_mut(c)) {
            c.residents.insert(r.id.clone(), count_resident(r));
            count_wear(&r.id, c);
        }
    }
    for h in &world.horses {
        let at = reaches.city_of(h.city_id.as_deref(), h.x, h.y);
        if let Some(c) = at.and_then(|c| out.get_mut(c)) {
            c.horses.insert(h.id.clone(), HorseCount { hunger: h.hunger, health: h.health });
        }
    }
    out
}

/// What a resident carries, needs and knows.
fn count_resident(r: &Resident) -> ResidentCount {
    ResidentCount {
        hunger: r.hunger,
        health: r.health,
        carried: r.carried.clone(),
        skills: r.skills.clone(),
        trained: StatRecord {
            strength: r.stats.strength.trained,
            endurance: r.stats.endurance.trained,
            agility: r.stats.agility.trained,
            intellect: r.stats.intellect.trained,
        },
    }
}

/// Notes how low and how full the buildings of every measuring city are now.
pub fn note_levels(world: &mut WorldState) {
    let mut rests = std::mem::take(&mut world.city_rests);
    for rest in rests.values_mut() {
        let CityRest::Measuring(m) = rest else { continue };
        for (id, least) in &mut m.least {
            let Some(b) = building_by_id(world, id) else { continue };
            let held = |g: &Good| b.stock.as_ref().and_then(|s| s.get(g)).copied().unwrap_or(0.0);
            for (good, n) in least.iter_mut() {
                *n = n.min(held(good));
            }
        }
        for (id, most) in &mut m.most {
            let Some(b) = building_by_id(world, id) else { continue };
            *most = most.max(b.stock.iter().flat_map(|s| s.values()).sum());
        }
    }
    world.city_rests = rests;
}

/// Whether the day from `start` to `now` is one the next can go like (`CONTEXT.md`: Measured day):
/// the same people and horses were there at both ends, nobody grew up or went Down, and as many
/// buildings stand.
pub fn holds(world: &WorldState, start: &CityCount, now: &CityCount, since: u64) -> bool {
    fn same_keys<V>(a: &IndexMap<String, V>, b: &IndexMap<String, V>) -> bool {
        a.len() == b.len() && a.keys().all(|k| b.contains_key(k))
    }
    let steady = |id: &String| {
        let Some(r) = resident_by_id(world, id) else { return false };
        let grew = can_work(r.born_at, world.tick as f64) != can_work(r.born_at, since as f64);
        !is_down(r.down_until) && !grew
    };
    start.standing == now.standing
        && same_keys(&start.residents, &now.residents)
        && same_keys(&start.horses, &now.horses)
        && now.residents.keys().all(steady)
}

/// The result of the day `m` measured, with what the city holds `now` (`CONTEXT.md`: Measured day).
pub fn day_of(world: &WorldState, m: &Measuring, now: &CityCount) -> MeasuredDay {
    let began = |id: &str| m.start.buildings.get(id).map(|b| b.stock.clone()).unwrap_or_default();
    let least = m.least.iter().map(|(id, least)| (id.clone(), less(least, &began(id))));
    let most = m
        .most
        .iter()
        .map(|(id, most)| (id.clone(), most - began(id).values().sum::<f64>()))
        .filter(|(_, n)| *n > 0.0);
    let stood = now.residents.keys().filter_map(|id| {
        let r = resident_by_id(world, id)?;
        Some((id.clone(), Tile { x: r.x, y: r.y }))
    });
    MeasuredDay {
        from: m.since,
        to: world.tick,
        change: change(&m.start, now),
        least: least.filter(|(_, l)| !l.is_empty()).collect(),
        most: most.collect(),
        stood: stood.collect(),
    }
}

/// The keys of both, each once, `before`'s first.
fn keys_of<'a, K: Hash + Eq, V>(
    before: &'a IndexMap<K, V>,
    now: &'a IndexMap<K, V>,
) -> impl Iterator<Item = &'a K> {
    before.keys().chain(now.keys().filter(|k| !before.contains_key(*k)))
}

/// `now` less `before`, what did not change left out.
fn less<K: Hash + Eq + Copy>(
    now: &IndexMap<K, f64>,
    before: &IndexMap<K, f64>,
) -> IndexMap<K, f64> {
    let of = |m: &IndexMap<K, f64>, k: &K| m.get(k).copied().unwrap_or(0.0);
    let changes = keys_of(before, now).map(|k| (*k, of(now, k) - of(before, k)));
    changes.filter(|(_, n)| *n != 0.0).collect()
}

/// `now` less `before` by id, as `less` says it of two, with `none` for what one has not got; what
/// comes to `none` did not change and is left out.
fn each<V: PartialEq>(
    before: &IndexMap<String, V>,
    now: &IndexMap<String, V>,
    none: &V,
    less: impl Fn(&V, &V) -> V,
) -> IndexMap<String, V> {
    let of = |k: &String| less(now.get(k).unwrap_or(none), before.get(k).unwrap_or(none));
    keys_of(before, now).map(|k| (k.clone(), of(k))).filter(|(_, v)| v != none).collect()
}

/// What the city holds `now` less what it held at `before`.
pub fn change(before: &CityCount, now: &CityCount) -> CityCount {
    let empty = Stock::new();
    let nobody = ResidentCount {
        hunger: 0.0,
        health: 0.0,
        carried: Stock::new(),
        skills: IndexMap::new(),
        trained: StatRecord { strength: 0.0, endurance: 0.0, agility: 0.0, intellect: 0.0 },
    };
    let building = |n: &BuildingCount, b: &BuildingCount| BuildingCount {
        stock: less(&n.stock, &b.stock),
        delivered: less(&n.delivered, &b.delivered),
        work: n.work - b.work,
        decay: n.decay - b.decay,
    };
    let resident = |n: &ResidentCount, b: &ResidentCount| ResidentCount {
        hunger: n.hunger - b.hunger,
        health: n.health - b.health,
        carried: less(&n.carried, &b.carried),
        skills: less(&n.skills, &b.skills),
        trained: StatRecord {
            strength: n.trained.strength - b.trained.strength,
            endurance: n.trained.endurance - b.trained.endurance,
            agility: n.trained.agility - b.trained.agility,
            intellect: n.trained.intellect - b.trained.intellect,
        },
    };
    let horse = |n: &HorseCount, b: &HorseCount| HorseCount {
        hunger: n.hunger - b.hunger,
        health: n.health - b.health,
    };
    let no_horse = HorseCount { hunger: 0.0, health: 0.0 };
    CityCount {
        standing: now.standing - before.standing,
        buildings: each(&before.buildings, &now.buildings, &BuildingCount::default(), building),
        piles: each(&before.piles, &now.piles, &empty, less),
        carriages: each(&before.carriages, &now.carriages, &empty, less),
        nodes: each(&before.nodes, &now.nodes, &0.0, |n, b| n - b),
        patches: each(&before.patches, &now.patches, &0.0, |n, b| n - b),
        residents: each(&before.residents, &now.residents, &nobody, resident),
        horses: each(&before.horses, &now.horses, &no_horse, horse),
        wear: each(&before.wear, &now.wear, &IndexMap::new(), less),
    }
}
