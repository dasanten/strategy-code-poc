//! The loads the crews of a resting city gather on the piles at their workplaces (`CONTEXT.md`:
//! Carrying the output). A measured day counts what they made as if it had come home
//! (`measure::adds`). Played in full it lies on the pile until there is a full load of it, for days
//! at a camp with few hands, and the city's plan goes by its storage. So as the days go by, what would
//! still lie there does ([`gather`]), and what was in somebody's hands comes home ([`come_home`], #1837).

use csp_shared::balance::{MAP_SIZE, WALK_TICKS_PER_TILE, WORK_FOOD_KEPT};
use csp_shared::footprint::covers;
use csp_shared::terrain::wrap_distance;
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{
    Building, CityCount, GatheredLoad, Good, Resident, ResidentOrder, Resting, Stock, WorldState,
};
use indexmap::IndexMap;

use super::days::whole;
use crate::npc_behaviour::workplace_of;
use crate::queries::building::{building_pile, workplace_good, workplace_node};
use crate::queries::goods::units_that_fit;
use crate::queries::names::{held, placed};
use crate::survival::drop_goods;
use crate::wear::settle_holder;
use crate::world_index::{
    building_by_id, building_index, pile_by_id, pile_mut, resident_by_id, resident_mut,
};

/// Whether the crew of a workplace carries the pile `id`, which grew by `goods`, off once it holds
/// a full load (the Work default): someone works there, and it is not one yet. It may take longer
/// than a day.
pub fn gathers_a_load(world: &WorldState, now: &CityCount, id: &str, goods: &Stock) -> bool {
    let tick = world.tick as f64;
    // all: one pile, looked up as a day ends.
    let Some(pile) = pile_by_id(world, id) else { return false };
    let works = |r: &&Resident| {
        let Some((at, _)) = works_at(r) else { return false };
        building_by_id(world, &at)
            .is_some_and(|b| covers(placed(b), pile.x as i32, pile.y as i32, MAP_SIZE))
    };
    now.residents
        .keys()
        .filter_map(|r| resident_by_id(world, r))
        .filter(works)
        .any(|r| goods.iter().all(|(g, _)| held(&now.piles[id], *g) < full_load(r, *g, tick)))
}

/// The workplace a resident works by their Work default or a work-at order, and what they make there
/// by the order: also while they carry a load of it home or walk back to it (#1870: a town's lone
/// woodcutter on their way home with a load as its day ended left its camp without a crew, so the
/// day counted the camp's Wood as come home every day).
fn works_at(r: &Resident) -> Option<(String, Option<Good>)> {
    match &r.order {
        Some(ResidentOrder::WorkAt(o)) => Some((o.building_id.clone(), o.makes)),
        _ => workplace_of(r).map(|at| (at, None)),
    }
}

/// The units of a good that make a full load for a resident: what fits, with what of it they carry
/// put away.
fn full_load(r: &Resident, good: Good, tick: f64) -> f64 {
    units_that_fit(r, good, tick) + held(&r.carried, good)
}

/// What a pile keeps of a good when a load is taken off it.
fn keeps(good: Good) -> f64 {
    if good == Good::Food {
        WORK_FOOD_KEPT
    } else {
        0.0
    }
}

/// The loads the crews gather, from what the day did at each of their workplaces but those whose pile
/// just grows (`grown`). `home` says where the day counts a good that came home.
pub fn loads_of(
    world: &WorldState,
    (start, now): (&CityCount, &CityCount),
    grown: &IndexMap<String, Stock>,
    home: impl Fn(Good) -> Option<String>,
) -> Vec<GatheredLoad> {
    let tick = world.tick as f64;
    // Each workplace with who works there, and what they make.
    let mut crews: IndexMap<String, (Option<Good>, Vec<&Resident>)> = IndexMap::new();
    for r in now.residents.keys().filter_map(|id| resident_by_id(world, id)) {
        if let Some((at, makes)) = works_at(r) {
            let crew = crews.entry(at).or_insert((makes, Vec::new()));
            crew.0 = crew.0.or(makes);
            crew.1.push(r);
        }
    }
    // A pile carried off whole is another one with the next unit. Where one went and no more than one
    // came, they are of the same workplace; of several nobody knows which.
    let gone = |good: Good| {
        let mut went = other_piles(start, now, good);
        let was = went.next().filter(|_| went.next().is_none());
        was.filter(|_| other_piles(now, start, good).count() <= 1)
    };
    let load = |(id, (makes, crew)): (String, (Option<Good>, Vec<&Resident>))| {
        let place = building_by_id(world, &id)?;
        let good = workplace_good(world, place, makes)?;
        // Whoever can carry least has a full load first: of those at work there, else of those
        // carrying a load of it home, with it put away. Who is on the way with the crew's Food
        // carries no load.
        let at_work = |r: &&&Resident| matches!(r.order, Some(ResidentOrder::WorkAt(_)));
        let working = crew.iter().any(|r| at_work(&r));
        let gathers = |r: &&&Resident| {
            if working {
                at_work(r)
            } else {
                held(&r.carried, good) > 0.0
            }
        };
        let full = crew.iter().filter(gathers).map(|r| full_load(r, good, tick));
        let full = full.fold(f64::INFINITY, f64::min);
        // all: one pile of a city, as its day ends.
        let pile = building_pile(world, place).filter(|p| now.piles.contains_key(&p.id));
        let lies = pile.map_or(0.0, |p| held(&p.goods, good));
        if !(1.0..f64::INFINITY).contains(&full)
            || lies >= full + keeps(good)
            || pile.is_some_and(|p| grown.contains_key(&p.id))
        {
            return None;
        }
        // What was begun the day before is none of this one's, as the day counts it.
        let begun = |c: &CityCount| -> f64 {
            let of = crew.iter().filter_map(|r| c.residents.get(&r.id));
            of.map(|r| held(&r.half_made, good)).sum()
        };
        let a_day = match (dug(world, (start, now), place), pile) {
            (Some(n), _) => (n + begun(now) - begun(start)).max(0.0),
            (None, Some(p)) => match start.piles.get(&p.id) {
                Some(was) => lies - held(was, good),
                None => lies - gone(good).unwrap_or(0.0),
            },
            (None, None) => -gone(good)?,
        };
        // Less than there was: a load went.
        let a_day = if a_day < 0.0 { a_day + full } else { a_day };
        (a_day > 0.0).then_some(())?;
        Some(GatheredLoad { workplace: id, good, a_day, full, storage: home(good)? })
    };
    crews.into_iter().filter_map(load).collect()
}

/// How much of a good lies on each pile that `of` has and `not` hasn't.
fn other_piles<'a>(
    of: &'a CityCount,
    not: &'a CityCount,
    good: Good,
) -> impl Iterator<Item = f64> + 'a {
    let other = of.piles.iter().filter(|(id, _)| !not.piles.contains_key(*id));
    other.map(move |(_, goods)| held(goods, good)).filter(|n| *n > 0.0)
}

/// What the day dug at a workplace on a vein, as its stock says: also where the pile went whole and
/// nothing lies there yet.
fn dug(
    world: &WorldState,
    (start, now): (&CityCount, &CityCount),
    place: &Building,
) -> Option<f64> {
    let id = &workplace_node(world, place)?.id;
    Some((start.nodes.get(id)? - now.nodes.get(id)?).max(0.0))
}

/// What the days from `from` to `to` counted as come home lies at the workplaces of the crews instead,
/// for as long as it is no full load. A full one is home once somebody had the time to walk there
/// with it.
pub fn gather(world: &mut WorldState, loads: &[GatheredLoad], (from, to): (f64, f64)) {
    for l in loads {
        let Some(place) = building_by_id(world, &l.workplace) else { continue };
        let Some(b) = building_index(world, &l.storage) else { continue };
        let at = (place.x, place.y);
        // all: one pile, looked up as a day is added.
        let pile = building_pile(world, place);
        let lies = pile.map_or(0.0, |p| held(&p.goods, l.good));
        let pile = pile.map(|p| p.id.clone());
        let home = (world.buildings[b].x as i32, world.buildings[b].y as i32);
        let tiles = wrap_distance(MAP_SIZE, (at.0 as i32, at.1 as i32), home);
        // In days, as the crow flies.
        let walk = tiles * WALK_TICKS_PER_TILE / TICKS_PER_GAME_DAY;
        let Some(stock) = &mut world.buildings[b].stock else { continue };
        // Never more than there is: the city used the rest.
        let gathers = whole(l.a_day, from, to).min(held(stock, l.good).floor());
        // The loads that were full a walk ago, of which the last unit stays, as the pile does.
        let was = lies + l.a_day * (to - from - walk);
        let loads = ((was - keeps(l.good)) / l.full + 1e-9).floor().max(0.0);
        let goes = (loads * l.full).min(lies + gathers - 1.0).max(0.0);
        add(stock, l.good, goes - gathers);
        settle_holder(world, &l.storage);
        if gathers >= goes {
            let more = Stock::from([(l.good, gathers - goes)]);
            drop_goods(world, at.0, at.1, &more, MAP_SIZE);
        } else if let Some(id) = pile {
            add(&mut pile_mut(world, &id).expect("the pile").goods, l.good, gathers - goes);
            settle_holder(world, &id);
        }
    }
}

/// Loads of the crews that were in the hands of one of them as the city went to rest, each with who
/// has it, how much of what, for which storage, and after how many days they are there. Of Food
/// nobody knows what is a load and what are their meals; what they have equipped is theirs (#1870: a
/// town's soldiers' Bows went home with its smithy's load).
fn in_hands<'w, 'r>(
    world: &'w WorldState,
    rest: &'r Resting,
) -> impl Iterator<Item = (&'r String, &'r GatheredLoad, f64, f64)> + use<'w, 'r> {
    let loads = || rest.day.loads.iter().enumerate().filter(|(_, l)| l.good != Good::Food);
    // Two workplaces of one good: it is one load in their hands all the same.
    let first = move |i: usize, good: Good| loads().all(|(j, l)| j >= i || l.good != good);
    let of_crew = move |r: &Resident, good: Good| {
        works_at(r).is_some_and(|(at, _)| loads().any(|(_, l)| l.good == good && l.workplace == at))
    };
    loads().filter(move |(i, l)| first(*i, l.good)).flat_map(move |(_, l)| {
        let home = building_by_id(world, &l.storage).map(|b| (b.x as i32, b.y as i32));
        rest.day.stood.iter().filter_map(move |(id, at)| {
            let r = resident_by_id(world, id).filter(|r| of_crew(r, l.good))?;
            let has = held(&r.carried, l.good) - equipped(r, l.good);
            let tiles = wrap_distance(MAP_SIZE, (at.x as i32, at.y as i32), home?);
            (has > 0.0).then_some((id, l, has, tiles * WALK_TICKS_PER_TILE / TICKS_PER_GAME_DAY))
        })
    })
}

/// How many of a good a resident has equipped.
fn equipped(r: &Resident, good: Good) -> f64 {
    let e = &r.equipped;
    [e.weapon, e.shield, e.armour].into_iter().filter(|g| *g == Some(good)).count() as f64
}

/// Whoever had a load in their hands as the city went to rest is home with it once they had the time
/// to walk there, between `from` and `to` in days since. They stand where they stood all the same.
pub fn come_home(world: &mut WorldState, rest: &Resting, (from, to): (f64, f64)) {
    let home = in_hands(world, rest).filter(|(.., walk)| *walk > from && *walk <= to);
    let home: Vec<_> = home.map(|(id, l, n, _)| (id, l, n)).collect();
    for (id, l, n) in home {
        let Some(b) = building_index(world, &l.storage) else { continue };
        let Some(stock) = &mut world.buildings[b].stock else { continue };
        add(stock, l.good, n);
        let r = resident_mut(world, id).expect("who has the load");
        add(&mut r.carried, l.good, -n);
        settle_holder(world, id);
    }
}

/// What of it is in the storage `id` after so many days.
pub fn home_by(world: &WorldState, rest: &Resting, id: &str, days: f64) -> Stock {
    let mut out = Stock::new();
    for (_, l, n, _) in
        in_hands(world, rest).filter(|(_, l, _, walk)| l.storage == id && *walk <= days)
    {
        *out.entry(l.good).or_default() += n;
    }
    out
}

fn add(stock: &mut Stock, good: Good, n: f64) {
    let left = held(stock, good) + n;
    if left > 0.0 {
        stock.insert(good, left);
    } else {
        stock.shift_remove(&good);
    }
}
