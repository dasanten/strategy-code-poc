//! Cities on their way to rest (`docs/context/resting-cities.md`, ADR 0049): what the world keeps
//! of them is sound, and a measured day's result is what really changed in that day.

use csp_shared::balance::PATCH_SIZE;
use csp_shared::terrain::TerrainMap;
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{
    CityCount, CityRest, Good, MeasuredDay, ResidentCount, Resting, Stock, WorldState,
};
use indexmap::IndexMap;

use super::shared::Out;
use super::{invariant, js_number, ledgered, violation, Invariant, Ledgers};
use crate::gathering::patch_left;
use crate::queries::residents::age_in_years;
use crate::resting::MeasuredNow;
use crate::world_index::{building_by_id, resident_by_id};

pub(super) const INVARIANTS: &[Invariant] = &[
    invariant("city-rests-sound", city_rests_sound),
    ledgered("measured-days-true", measured_days_true),
];

/// Only a city that is there rests, measures or has measured a day; a day runs from one turn of
/// the day to the next, one being measured is not over, and what it sank by is counted from what
/// it began with. A resting city has had each of its days added and none too many, has not slept
/// past the tick its day holds until, and is whole (`rests_whole`).
pub fn city_rests_sound(world: &WorldState, _: &TerrainMap) -> Out {
    let day = TICKS_PER_GAME_DAY as u64;
    let mut out = Vec::new();
    let down: Vec<_> = world.residents.iter().filter(|r| r.down_until.is_some()).collect();
    for (id, rest) in &world.city_rests {
        let mut fail =
            |m: String| out.push(violation("city-rests-sound", format!("{id} {m}"), &[id]));
        if !crate::world_index::city_index(world, &id[..]).is_some() {
            fail("is no city, but has a day measured".into());
        }
        match rest {
            CityRest::Measuring(m) => {
                if !m.since.is_multiple_of(day) || m.since > world.tick {
                    fail(format!("measures a day from tick {}", m.since));
                } else if world.tick >= m.since + day {
                    fail(format!("still measures the day from tick {}", m.since));
                }
            }
            CityRest::Measured(d) => day_sound(world, d, &mut fail),
            CityRest::Resting(r) => {
                day_sound(world, &r.day, &mut fail);
                if r.since > world.tick || r.days != (world.tick - r.since) / day {
                    fail(format!("rests since tick {} with {} days added", r.since, r.days));
                }
                if r.until <= world.tick {
                    fail(format!("rests past tick {}, which its day holds until", r.until));
                }
                rests_whole(world, r, &mut fail);
                for who in down.iter().filter(|d| d.city_id.as_ref() == Some(id)) {
                    fail(format!("rests, but {} is Down", who.id));
                }
            }
        }
    }
    out
}

fn day_sound(world: &WorldState, d: &MeasuredDay, fail: &mut impl FnMut(String)) {
    let day = TICKS_PER_GAME_DAY as u64;
    if d.to != d.from + day || !d.from.is_multiple_of(day) || d.to > world.tick {
        fail(format!("has a measured day from tick {} to {}", d.from, d.to));
    }
    if d.least.values().flat_map(|s| s.values()).any(|n| *n > 0.0) {
        fail("has a measured day that was never as it began".into());
    }
}

/// Everything that rests is there, nobody at rest is Down, starving or past their years, and no
/// stock is below nothing: the city woke before that.
fn rests_whole(world: &WorldState, r: &Resting, fail: &mut impl FnMut(String)) {
    let tick = world.tick as f64;
    for (id, at) in &r.day.stood {
        let Some(who) = resident_by_id(world, id) else {
            fail(format!("rests with {id}, who is no more"));
            continue;
        };
        if (who.x, who.y) != (at.x, at.y) {
            fail(format!("rests, but {id} moved"));
        }
        if who.down_until.is_some() || who.hunger <= 0.0 {
            fail(format!("rests, but {id} starves"));
        }
        if age_in_years(who.born_at, tick) >= who.lifespan {
            fail(format!("rests, but {id} is past their years"));
        }
    }
    for id in &r.buildings {
        let Some(b) = building_by_id(world, id) else {
            fail(format!("rests with building {id}, which is no more"));
            continue;
        };
        if b.stock.iter().flat_map(|s| s.values()).any(|n| *n < 0.0) {
            fail(format!("rests, but {id} holds less than nothing"));
        }
    }
    let there = |ids: &[String], is: &dyn Fn(&str) -> bool| ids.iter().all(|id| is(id));
    if !there(&r.piles, &|id| crate::world_index::pile_index(world, &id[..]).is_some())
        || !there(&r.horses, &|id| crate::world_index::horse_index(world, &id[..]).is_some())
        || !there(&r.carriages, &|id| world.carriages.iter().any(|k| k.id == id))
    {
        fail("rests with something that is no more".into());
    }
}

/// What each city held when its measured day began, with the day's result, is what it holds at the
/// tick the day ended: every good in every place, every node and patch, and everyone's hunger,
/// skills and gear.
pub fn measured_days_true(world: &WorldState, ledgers: &Ledgers) -> Out {
    let mut out = Vec::new();
    for MeasuredNow { city: id, start, change } in ledgers.measured {
        let mut off = Off(Vec::new());
        compare(world, start, change, &mut off);
        for (what, want, is) in off.0 {
            let (want, is) = (js_number(want), js_number(is));
            let m = format!("{id}'s measured day leaves {what} at {want}, but it is {is}");
            out.push(violation("measured-days-true", m, &[id]));
        }
    }
    out
}

/// What start and result together do not make what there is: what, how much they make, and how
/// much there is.
struct Off(Vec<(String, f64, f64)>);

impl Off {
    /// `start` and `change` together are `is`, up to what adding fractions loses.
    fn same(&mut self, what: impl Fn() -> String, start: f64, change: f64, is: f64) {
        if (start + change - is).abs() > 1e-6 {
            self.0.push((what(), start + change, is));
        }
    }

    fn goods(&mut self, id: &str, of: [Option<&IndexMap<Good, f64>>; 3]) {
        let mut goods: Vec<Good> = of.iter().flatten().flat_map(|s| s.keys().copied()).collect();
        goods.sort();
        goods.dedup();
        for g in goods {
            let [start, change, is] = of.map(|s| s.and_then(|s| s.get(&g)).copied().unwrap_or(0.0));
            self.same(|| format!("the {g:?} of {id}"), start, change, is);
        }
    }
}

fn compare(world: &WorldState, start: &CityCount, change: &CityCount, off: &mut Off) {
    for id in ids(&start.buildings, &change.buildings) {
        let b = building_by_id(world, id);
        let (a, c) = (start.buildings.get(id), change.buildings.get(id));
        let site = b.and_then(|b| b.site.as_ref().or(b.repair.as_ref()));
        let stock = b.and_then(|b| b.stock.as_ref());
        off.goods(id, [a.map(|x| &x.stock), c.map(|x| &x.stock), stock]);
        let delivered = site.map(|s| &s.delivered);
        off.goods(id, [a.map(|x| &x.delivered), c.map(|x| &x.delivered), delivered]);
    }
    for id in ids(&start.piles, &change.piles) {
        let is = crate::world_index::pile_index(world, &id[..])
            .map(|i| &world.piles[i])
            .map(|p| &p.goods);
        off.goods(id, [start.piles.get(id), change.piles.get(id), is]);
    }
    for id in ids(&start.carriages, &change.carriages) {
        let is = world.carriages.iter().find(|k| k.id == *id).map(|k| &k.load);
        off.goods(id, [start.carriages.get(id), change.carriages.get(id), is]);
    }
    for id in ids(&start.residents, &change.residents) {
        let Some(r) = resident_by_id(world, id) else {
            off.same(|| format!("{id} there"), 1.0, 0.0, 0.0);
            continue;
        };
        let (a, c) = (start.residents.get(id), change.residents.get(id));
        let carried = |x: Option<&ResidentCount>| x.map(|x| x.carried.clone());
        let (a_carried, c_carried): (Option<Stock>, Option<Stock>) = (carried(a), carried(c));
        off.goods(id, [a_carried.as_ref(), c_carried.as_ref(), Some(&r.carried)]);
        let hunger = |x: Option<&ResidentCount>| x.map_or(0.0, |x| x.hunger);
        off.same(|| format!("{id}'s hunger"), hunger(a), hunger(c), r.hunger);
        for (skill, is) in &r.skills {
            let of = |x: Option<&ResidentCount>| {
                x.and_then(|x| x.skills.get(skill)).copied().unwrap_or(0.0)
            };
            off.same(|| format!("{id}'s {skill:?}"), of(a), of(c), *is);
        }
    }
    let of = |m: &IndexMap<String, f64>, id: &str| m.get(id).copied().unwrap_or(0.0);
    for id in ids(&start.nodes, &change.nodes) {
        let n = crate::world_index::node_index(world, &id[..])
            .map(|i| &world.nodes[i])
            .and_then(|n| n.stock.as_ref());
        let left = n.map_or(0.0, |s| s.left);
        off.same(|| format!("node {id}"), of(&start.nodes, id), of(&change.nodes, id), left);
    }
    for at in ids(&start.patches, &change.patches) {
        let Some((Ok(x), Ok(y))) = at.split_once(',').map(|(x, y)| (x.parse(), y.parse())) else {
            continue;
        };
        let taken = PATCH_SIZE - patch_left(world, x, y);
        let (a, c) = (of(&start.patches, at), of(&change.patches, at));
        off.same(|| format!("what was gathered at {at}"), a, c, taken);
    }
    for id in ids(&start.wear, &change.wear) {
        let is: Option<IndexMap<Good, f64>> = world
            .wear
            .get(id)
            .map(|w| w.iter().map(|(g, pieces)| (*g, pieces.iter().sum())).collect());
        let what = format!("{id}, worn");
        off.goods(&what, [start.wear.get(id), change.wear.get(id), is.as_ref()]);
    }
}

/// The ids in either, each once.
fn ids<'a, V>(
    a: &'a IndexMap<String, V>,
    b: &'a IndexMap<String, V>,
) -> impl Iterator<Item = &'a String> {
    a.keys().chain(b.keys().filter(|k| !a.contains_key(*k)))
}
