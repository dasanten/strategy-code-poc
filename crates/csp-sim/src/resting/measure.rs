//! What a city holds and what a day of it made (`CONTEXT.md`: Measured day): the count of
//! everything its home routine works on, taken at the start and the end of its measured day, and
//! from the two what each further day adds ([`day_of`]).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::Hash;

use csp_shared::balance::{
    FOOD_SPOIL_PER_DAY, HORSE_FILL_PER_FOOD, PATCH_SIZE, REST_HANDS_MOVED,
    TRAINING_WEAR_BLOWS_PER_DAY,
};
use csp_shared::world::{
    Building, BuildingCount, CityCount, CityRest, GatheredLoad, Good, HorseCount, MeasuredDay,
    Measuring, Resident, ResidentCount, ResidentOrder, StatRecord, Stock, Tile, WorldState,
};
use indexmap::IndexMap;

use super::home::AtHome;
use super::loads::{gathers_a_load, loads_of};
use crate::gathering::patch_now;
use crate::queries::building::{is_stone, recipe_for, recipe_input, recipe_output, workplace_good};
use crate::queries::names::{good_name, held, kind_name};
use crate::queries::reach::Reaches;
use crate::queries::residents::{can_work, is_down};
use crate::ruins::standing;
use crate::survival::FILL_PER_FOOD;
use crate::world_index::{building_by_id, resident_by_id};

/// What a building counts for among those that stand. One of stone counts twice: a wooden wall built
/// up in stone within a day leaves as many buildings and sites as there were.
fn stands(b: &Building) -> i64 {
    if standing(b) {
        1 + i64::from(is_stone(b.kind, b.material))
    } else {
        0
    }
}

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
    let count_wear = |holder: &str, c: &mut CityCount| c.wear.extend(wear_of(world, holder));
    for (i, b) in world.buildings.iter().enumerate() {
        let Some(c) = reaches.city_of_building(world, i).and_then(|c| out.get_mut(c)) else {
            continue;
        };
        c.standing += stands(b);
        let work = b.site.as_ref().or(b.repair.as_ref());
        c.sites += i64::from(work.is_some());
        let count = BuildingCount {
            stock: b.stock.clone().unwrap_or_default(),
            delivered: work.map(|s| s.delivered.clone()).unwrap_or_default(),
            work: work.map_or(0.0, |s| s.work),
            decay: b.decay.unwrap_or(0.0),
            bred: b.breedings.iter().flatten().map(|k| (pair_of(k), k.progress)).collect(),
        };
        if b.stock.is_some() || count != BuildingCount::default() {
            c.buildings.insert(b.id.clone(), count);
        }
        c.research.extend(super::research::count(world, b));
        count_wear(&b.id, c);
    }
    for p in &world.piles {
        if let Some(c) = reaches.city_at(p.x as i32, p.y as i32).and_then(|c| out.get_mut(c)) {
            c.piles.insert(p.id.clone(), p.goods.clone());
            count_wear(&p.id, c);
        }
    }
    let home = AtHome::new(world, reaches);
    let taken = home.taken_along();
    for k in &world.carriages {
        let at = place_of(reaches, &taken, &k.id, (k.city_id.as_deref(), k.x, k.y));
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
        if let Some(c) = home.city(r).and_then(|c| out.get_mut(c)) {
            c.residents.insert(r.id.clone(), count_resident(world, r));
            count_wear(&r.id, c);
        }
    }
    for h in &world.horses {
        let at = place_of(reaches, &taken, &h.id, (h.city_id.as_deref(), h.x, h.y));
        if let Some(c) = at.and_then(|c| out.get_mut(c)) {
            c.horses.insert(h.id.clone(), HorseCount { hunger: h.hunger, health: h.health });
        }
    }
    for (id, c) in &mut out {
        c.jobs = jobs_of(world, id, |r| c.residents.contains_key(r));
    }
    out
}

/// The city whose reach a horse or carriage is in (`Reaches::city_of`). On the land between a city and
/// its workplaces none, if somebody sent out takes it along.
fn place_of<'a>(
    reaches: &'a Reaches,
    taken: &HashSet<&str>,
    id: &str,
    (city, x, y): (Option<&str>, f64, f64),
) -> Option<&'a str> {
    let city = city.filter(|_| !taken.contains(id));
    reaches.city_of(city, x, y)
}

/// How worn the used gear of one resident, building, pile or carriage is, by its id.
pub fn wear_of(world: &WorldState, holder: &str) -> Option<(String, IndexMap<Good, f64>)> {
    let worn = world.wear.get(holder)?;
    Some((holder.to_string(), worn.iter().map(|(g, pieces)| (*g, pieces.iter().sum())).collect()))
}

/// How many of an NPC city's residents at home do each job of its plan now, by kind and place.
fn jobs_of(
    world: &WorldState,
    city: &str,
    at_home: impl Fn(&String) -> bool,
) -> IndexMap<String, i64> {
    let mut out = IndexMap::new();
    let jobs = world.city_plans.get(city).into_iter().flat_map(|p| &p.jobs);
    for (_, job) in jobs.filter(|(id, _)| at_home(id)) {
        let place = job.building_id.as_ref().and_then(|b| building_by_id(world, b));
        let at = place.map_or("", |b| kind_name(b.kind));
        *out.entry(format!("{:?} {at}", job.kind)).or_default() += 1;
    }
    out
}

/// Whether the hands of a city are shared out as at the other time, but for `REST_HANDS_MOVED`.
fn same_hands(then: &IndexMap<String, i64>, now: &IndexMap<String, i64>) -> bool {
    moved(then, now) as f64 <= REST_HANDS_MOVED * now.values().sum::<i64>() as f64
}

/// Whether a city that was awake for a visit still goes the way of its measured day: it has the
/// same buildings, sites, residents and hands at each job, and nobody starves by now (`CONTEXT.md`:
/// Back to rest).
pub fn still_holds(world: &WorldState, city: &str, day: &MeasuredDay, parts: &Parts) -> bool {
    let starves = |id: &String| resident_by_id(world, id).is_none_or(|r| r.hunger <= 0.0);
    parts.standing == day.standing
        && parts.sites == day.sites
        && parts.stood.len() == day.stood.len()
        && parts.stood.keys().all(|id| day.stood.contains_key(id))
        && !parts.stood.keys().any(starves)
        && same_hands(&day.jobs, &jobs_of(world, city, |r| parts.stood.contains_key(r)))
}

/// What the resident's work has made of the next unit or batch so far, its input taken off: what
/// shows only once it is whole, which may take longer than a day.
fn half_made(world: &WorldState, r: &Resident) -> Stock {
    let mut out = Stock::new();
    match &r.order {
        Some(ResidentOrder::Gather(o)) => {
            out.insert(o.good, o.progress);
        }
        Some(ResidentOrder::WorkAt(o)) if !o.mends => {
            let Some(place) = building_by_id(world, &o.building_id) else { return out };
            match recipe_for(place.kind, o.makes.map(good_name)) {
                Some(recipe) => {
                    for (g, n) in recipe_output(recipe) {
                        *out.entry(g).or_default() += n * o.progress;
                    }
                    for (g, n) in recipe_input(recipe) {
                        *out.entry(g).or_default() -= n * o.progress;
                    }
                }
                None => {
                    if let Some(good) = workplace_good(world, place, o.makes) {
                        out.insert(good, o.progress);
                    }
                }
            }
        }
        _ => (),
    }
    out.retain(|_, n| *n != 0.0);
    out
}

/// What of a city rests with it, and how many of its buildings stand or are built at.
#[derive(Debug, Clone, Default)]
pub struct Parts {
    pub standing: i64,
    pub sites: i64,
    pub stood: IndexMap<String, Tile>,
    pub buildings: Vec<String>,
    pub piles: Vec<String>,
    pub horses: Vec<String>,
    pub carriages: Vec<String>,
}

/// What of each of `cities` would rest now: all that is in its reach, and those at home in it. In
/// one pass, as `count_cities`, and only as a city goes to rest.
// all: what is in a city's reach, for the cities about to rest.
pub fn parts_of(
    world: &WorldState,
    reaches: &Reaches,
    cities: &BTreeSet<String>,
) -> HashMap<String, Parts> {
    let mut out: HashMap<String, Parts> =
        cities.iter().map(|c| (c.clone(), Parts::default())).collect();
    if out.is_empty() {
        return out;
    }
    for (i, b) in world.buildings.iter().enumerate() {
        if let Some(c) = reaches.city_of_building(world, i).and_then(|c| out.get_mut(c)) {
            c.standing += stands(b);
            c.sites += i64::from(b.site.is_some() || b.repair.is_some());
            c.buildings.push(b.id.clone());
        }
    }
    for p in &world.piles {
        if let Some(c) = reaches.city_at(p.x as i32, p.y as i32).and_then(|c| out.get_mut(c)) {
            c.piles.push(p.id.clone());
        }
    }
    let home = AtHome::new(world, reaches);
    let taken = home.taken_along();
    for k in &world.carriages {
        let at = place_of(reaches, &taken, &k.id, (k.city_id.as_deref(), k.x, k.y));
        if let Some(c) = at.and_then(|c| out.get_mut(c)) {
            c.carriages.push(k.id.clone());
        }
    }
    for h in &world.horses {
        let at = place_of(reaches, &taken, &h.id, (h.city_id.as_deref(), h.x, h.y));
        if let Some(c) = at.and_then(|c| out.get_mut(c)) {
            c.horses.push(h.id.clone());
        }
    }
    for r in &world.residents {
        if let Some(c) = home.city(r).and_then(|c| out.get_mut(c)) {
            c.stood.insert(r.id.clone(), Tile { x: r.x, y: r.y });
        }
    }
    out
}

/// A pair of horses bred in a stable, as a count names it.
pub fn pair_of(k: &csp_shared::world::KeptBreeding) -> String {
    k.horse_ids.join(" ")
}

/// What a resident carries, needs and knows.
pub fn count_resident(world: &WorldState, r: &Resident) -> ResidentCount {
    ResidentCount {
        hunger: r.hunger,
        health: r.health,
        carried: r.carried.clone(),
        half_made: half_made(world, r),
        skills: r.skills.clone(),
        trained: StatRecord {
            strength: r.stats.strength.trained,
            endurance: r.stats.endurance.trained,
            agility: r.stats.agility.trained,
            intellect: r.stats.intellect.trained,
        },
    }
}

/// The Food in the storages among these buildings.
fn stored_food<'a>(world: &WorldState, ids: impl Iterator<Item = &'a String>) -> f64 {
    let storages = ids
        .filter_map(|id| building_by_id(world, id))
        .filter(|b| b.kind == csp_shared::world::BuildingKind::Storage && b.site.is_none());
    storages.filter_map(|b| b.stock.as_ref()).map(|s| held(s, Good::Food)).sum()
}

/// Notes how low the stocks of every measuring city are now, and how high its Food.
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
        m.most_food = m.most_food.max(stored_food(world, m.least.keys()));
    }
    world.city_rests = rests;
}

/// Whether the day from `start` to `now` is one the next can go like (`CONTEXT.md`: Measured day):
/// the same people and horses were there at both ends, nobody grew up, went Down or starved, no
/// building was begun, finished, repaired or fell, and it has something in store to live on.
/// What was otherwise, if it is not.
pub fn otherwise(
    world: &WorldState,
    start: &CityCount,
    now: &CityCount,
    since: u64,
) -> Option<&'static str> {
    fn same_keys<V>(a: &IndexMap<String, V>, b: &IndexMap<String, V>) -> bool {
        a.len() == b.len() && a.keys().all(|k| b.contains_key(k))
    }
    let steady = |id: &String| {
        let Some(r) = resident_by_id(world, id) else { return false };
        let grew = can_work(r.born_at, world.tick as f64) != can_work(r.born_at, since as f64);
        !is_down(r.down_until) && !grew && r.hunger > 0.0 && r.health >= start.residents[id].health
    };
    let repaired = |(id, b): (&String, &BuildingCount)| {
        start.buildings.get(id).is_some_and(|was| b.decay < was.decay)
    };
    // What they ate came from no storage but from their hands, which a further day can't repeat.
    let stores_nothing = now.buildings.values().all(|b| b.stock.values().all(|n| *n <= 0.0));
    match now {
        _ if stores_nothing && !now.residents.is_empty() => Some("it has nothing in store"),
        _ if start.standing != now.standing => Some("a building finished or fell"),
        _ if start.sites != now.sites => Some("a site was begun or finished"),
        _ if super::research::changed(start, now) => Some("a topic was finished or switched"),
        _ if books_of(start) != books_of(now) => Some("a Book was written or moved"),
        _ if !same_hands(&start.jobs, &now.jobs) => Some("its hands were shared out anew"),
        _ if now.buildings.iter().any(repaired) => Some("a building was repaired"),
        _ if !same_keys(&start.residents, &now.residents) => Some("its people changed"),
        _ if !same_keys(&start.horses, &now.horses) => Some("its horses changed"),
        _ if !now.residents.keys().all(steady) => Some("somebody starved, fell or grew up"),
        _ => None,
    }
}

/// Where each Book in the count lies, by place and title (`otherwise`): a Book is only written
/// (`books-only-written`), so a day in which one was written, carried or put down is no day the
/// next can go like; repeated, it would copy the Book (T135.12).
fn books_of(count: &CityCount) -> Vec<(String, Good, f64)> {
    let mut out = Vec::new();
    let mut add = |at: String, stock: &Stock| {
        for (&g, &n) in stock {
            if g.book().is_some() && n != 0.0 {
                out.push((at.clone(), g, n));
            }
        }
    };
    for (id, b) in &count.buildings {
        add(format!("b/{id}"), &b.stock);
        add(format!("d/{id}"), &b.delivered);
    }
    for (id, s) in &count.piles {
        add(format!("p/{id}"), s);
    }
    for (id, s) in &count.carriages {
        add(format!("c/{id}"), s);
    }
    for (id, r) in &count.residents {
        add(format!("r/{id}"), &r.carried);
    }
    out
}

/// The day `m` measured, with what the city holds `now` (`CONTEXT.md`: Measured day).
pub fn day_of(world: &WorldState, m: &Measuring, now: &CityCount) -> MeasuredDay {
    let began = |id: &str| m.start.buildings.get(id).map(|b| b.stock.clone()).unwrap_or_default();
    let least = m.least.iter().map(|(id, least)| (id.clone(), less(least, &began(id))));
    let stood = now.residents.keys().filter_map(|id| {
        let r = resident_by_id(world, id)?;
        Some((id.clone(), Tile { x: r.x, y: r.y }))
    });
    let (adds, loads) = adds(world, &m.start, now);
    MeasuredDay {
        from: m.since,
        to: world.tick,
        adds,
        least: least.filter(|(_, l)| !l.is_empty()).collect(),
        food_peak: (m.most_food - stored_food(world, m.least.keys())).max(0.0),
        standing: now.standing,
        sites: now.sites,
        jobs: now.jobs.clone(),
        loads,
        until: 0,
        stood: stood.collect(),
    }
}

/// The most of its life a piece of `good` wears away in a game day of work or training.
fn wears_a_day(good: Good) -> f64 {
    let a_day = if good == Good::Tools { 1.0 } else { TRAINING_WEAR_BLOWS_PER_DAY };
    crate::wear::lasts(good).map_or(0.0, |life| a_day / life)
}

/// What each further day like the one from `start` to `now` adds. One day alone says it only
/// roughly: whoever comes home with a load just after its end, has half a batch made or ate a meal
/// more than they needed would show up, day after day, as goods that never are. So what hands,
/// work under way and hunger gained is counted as goods at the place that gained or lost most of
/// them, and stays as it is itself, but for the loads the crews gather, which come with it
/// (`loads::gather`).
fn adds(world: &WorldState, start: &CityCount, now: &CityCount) -> (CityCount, Vec<GatheredLoad>) {
    let mut day = change(start, now);
    let mut on_its_way = Stock::new();
    let mut put = |good: Good, n: f64| *on_its_way.entry(good).or_default() += n;
    for r in day.residents.values_mut() {
        for (good, n) in r.carried.drain(..).chain(r.half_made.drain(..)) {
            put(good, n);
        }
        put(Good::Food, std::mem::take(&mut r.hunger) / FILL_PER_FOOD);
    }
    for h in day.horses.values_mut() {
        put(Good::Food, std::mem::take(&mut h.hunger) / HORSE_FILL_PER_FOOD);
    }
    for load in day.carriages.drain(..).map(|(_, load)| load) {
        load.into_iter().for_each(|(good, n)| put(good, n));
    }
    // A pile is a stop on the way to a storage: one that shrinks or comes and goes is emptied by
    // whoever hauls it, and one its workplace's crew still gathers a load on will be. Only one
    // that just grows does so every day.
    day.piles.retain(|id, goods| {
        let grows = start.piles.contains_key(id)
            && goods.values().all(|n| *n >= 0.0)
            && !gathers_a_load(world, now, id, goods);
        if !grows {
            goods.iter().for_each(|(good, n)| put(*good, *n));
        }
        grows
    });
    // Worn gear breaks by the day on its own (`days::wear`), so a piece that broke in this one is
    // not missing. Only what a resident wears by work or training goes on; the rest only moved.
    day.wear.retain(|holder, worn| {
        if !now.residents.contains_key(holder) {
            return false;
        }
        for (good, n) in worn.iter_mut() {
            if *n < 0.0 {
                put(*good, 1.0);
                *n = (*n + 1.0).max(0.0);
            }
            *n = n.min(wears_a_day(*good));
        }
        true
    });
    // What spoils goes on by the day too (`spoilage`).
    for (id, b) in &now.buildings {
        let food = b.stock.get(&Good::Food).copied().unwrap_or(0.0);
        if food > 0.0 {
            let spoiled = food * FOOD_SPOIL_PER_DAY / (1.0 - FOOD_SPOIL_PER_DAY);
            *day.buildings.entry(id.clone()).or_default().stock.entry(Good::Food).or_default() +=
                spoiled;
        }
    }
    for b in day.buildings.values_mut() {
        b.decay = 0.0;
    }
    let comes_home = |day: &CityCount, good: Good| {
        // Where the day changed most of it, else where most of it lies, else, a good the city had
        // none of before, where most of everything lies.
        let of =
            |b: Option<&BuildingCount>| b.and_then(|b| b.stock.get(&good)).copied().unwrap_or(0.0);
        let all = |id: &String| now.buildings[id].stock.values().sum::<f64>();
        let key =
            |id: &String| (of(day.buildings.get(id)).abs(), of(now.buildings.get(id)), all(id));
        let some = now.buildings.keys().filter(|id| key(id) != (0.0, 0.0, 0.0));
        some.max_by(|a, b| key(a).partial_cmp(&key(b)).unwrap_or(std::cmp::Ordering::Equal))
            .cloned()
    };
    let loads = loads_of(world, (start, now), &day.piles, |good| comes_home(&day, good));
    for (good, n) in on_its_way {
        if n == 0.0 {
            continue;
        }
        if let Some(id) = comes_home(&day, good) {
            *day.buildings.entry(id).or_default().stock.entry(good).or_default() += n;
        }
    }
    // Most of a city never changes: only what does is kept, and saved.
    let nothing = BuildingCount::default();
    day.buildings.retain(|_, b| {
        b.stock.retain(|_, n| *n != 0.0);
        *b != nothing
    });
    (day, loads)
}

/// How many hands do another job in `now` than in `start`. Whoever is in only one of the two set out
/// or came home, and moved from no job to another.
fn moved(start: &IndexMap<String, i64>, now: &IndexMap<String, i64>) -> i64 {
    let more = |now: &IndexMap<String, i64>, start: &IndexMap<String, i64>| -> i64 {
        let had = |job: &String| start.get(job).copied().unwrap_or(0);
        now.iter().map(|(job, n)| (n - had(job)).max(0)).sum()
    };
    more(now, start).min(more(start, now))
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
        half_made: Stock::new(),
        skills: IndexMap::new(),
        trained: StatRecord { strength: 0.0, endurance: 0.0, agility: 0.0, intellect: 0.0 },
    };
    let building = |n: &BuildingCount, b: &BuildingCount| BuildingCount {
        stock: less(&n.stock, &b.stock),
        delivered: less(&n.delivered, &b.delivered),
        work: n.work - b.work,
        decay: n.decay - b.decay,
        bred: each(&b.bred, &n.bred, &0.0, |n, b| n - b),
    };
    let resident = |n: &ResidentCount, b: &ResidentCount| ResidentCount {
        hunger: n.hunger - b.hunger,
        health: n.health - b.health,
        carried: less(&n.carried, &b.carried),
        half_made: less(&n.half_made, &b.half_made),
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
        sites: now.sites - before.sites,
        // How its hands were shared out is no amount: `holds` asks for the same.
        jobs: IndexMap::new(),
        buildings: each(&before.buildings, &now.buildings, &BuildingCount::default(), building),
        piles: each(&before.piles, &now.piles, &empty, less),
        carriages: each(&before.carriages, &now.carriages, &empty, less),
        nodes: each(&before.nodes, &now.nodes, &0.0, |n, b| n - b),
        patches: each(&before.patches, &now.patches, &0.0, |n, b| n - b),
        residents: each(&before.residents, &now.residents, &nobody, resident),
        horses: each(&before.horses, &now.horses, &no_horse, horse),
        wear: each(&before.wear, &now.wear, &IndexMap::new(), less),
        research: each(&before.research, &now.research, &0.0, |n, b| n - b),
    }
}
