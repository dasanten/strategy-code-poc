//! Adding the days of a resting city (`CONTEXT.md`: Measured day): what its measured day adds,
//! once for each game day gone by, and the part of a day when it wakes in the middle of one.

use csp_shared::balance::{trained_cap, FOOD_SPOIL_PER_DAY, MAX_HEALTH, PATCH_SIZE, SKILL_MAX};
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{CityRest, Good, Patch, ResidentOrder, Resting, Stock, WorldState};

use super::loads::{come_home, gather, home_by};
use super::measure::pair_of;
use crate::breeding::STABLE_BREED_TICKS;
use crate::equipment::settle_equipment;
use crate::gathering::patch_now;
use crate::goods_made::GoodsMade;
use crate::queries::balance::skill_value;
use crate::queries::breeding::kept_breeding;
use crate::queries::goods::take_out;
use crate::queries::names::held;
use crate::wear::settle_holder;
use crate::world_index::{building_index, horse_mut, node_mut, pile_mut, resident_index};

/// Whole units of something that comes at `a_day` between two moments, counted in days of the
/// world: over many days they add up to its pace however small it is (goods are whole units), and
/// over many short rests as over one long one, as each goes on counting where the last one ended.
pub fn whole(a_day: f64, from: f64, to: f64) -> f64 {
    (a_day * to).round() - (a_day * from).round()
}

/// Adds to a stock, never below nothing.
fn add_goods(stock: &mut Stock, good: Good, n: f64, made: &mut GoodsMade) {
    let left = (held(stock, good) + n).max(0.0);
    if left > 0.0 {
        stock.insert(good, left);
    } else {
        stock.shift_remove(&good);
    }
    made.note(&Stock::from([(good, n)]));
}

/// Adds what the city's home routine does between two moments of its rest, `from` and `to` in days
/// since it went to rest. False when a worn piece broke that the city has no other of: the next day
/// goes another way.
pub fn add(
    world: &mut WorldState,
    rest: &Resting,
    (from, to): (f64, f64),
    made: &mut GoodsMade,
) -> bool {
    let adds = &rest.day.adds;
    let share = to - from;
    come_home(world, rest, (from, to));
    let since = rest.since as f64 / TICKS_PER_GAME_DAY;
    let (from, to) = (since + from, since + to);
    for (id, a) in &adds.buildings {
        let Some(i) = building_index(world, id) else { continue };
        let b = &mut world.buildings[i];
        if let Some(stock) = &mut b.stock {
            for (good, n) in &a.stock {
                add_goods(stock, *good, whole(*n, from, to), made);
            }
        }
        if let Some(site) = b.site.as_mut().or(b.repair.as_mut()) {
            for (good, n) in &a.delivered {
                add_goods(&mut site.delivered, *good, whole(*n, from, to), made);
            }
            site.work = (site.work + a.work * share).max(0.0);
        }
        for k in b.breedings.iter_mut().flatten() {
            // In whole ticks, as they breed; the last one, with the foal, is played.
            let n = a.bred.get(&pair_of(k)).map_or(0.0, |n| whole(n.max(0.0), from, to));
            k.progress = (k.progress + n).min(f64::max(STABLE_BREED_TICKS - 1.0, k.progress));
        }
        if !a.bred.is_empty() {
            tell_breeders(world, rest, i);
        }
    }
    gather(world, &rest.day.loads, (from, to));
    for (id, goods) in &adds.piles {
        let Some(p) = pile_mut(world, id) else { continue };
        for (good, n) in goods {
            add_goods(&mut p.goods, *good, whole(*n, from, to), made);
        }
    }
    for (id, n) in &adds.nodes {
        let Some(node) = node_mut(world, id) else { continue };
        if let Some(stock) = &mut node.stock {
            let taken = (-whole(*n, from, to)).clamp(0.0, stock.left);
            stock.left -= taken;
            stock.made += taken;
        }
    }
    for (at, n) in &adds.patches {
        add_patch(world, at, n * share);
    }
    for (id, a) in &adds.residents {
        let Some(i) = resident_index(world, id) else { continue };
        let r = &mut world.residents[i];
        r.health = (r.health + a.health * share).clamp(0.0, MAX_HEALTH);
        for (skill, n) in &a.skills {
            let most = skill_value(&SKILL_MAX, *skill);
            let had = r.skills.get(skill).copied().unwrap_or(0.0);
            r.skills.insert(*skill, (had + n * share).clamp(0.0, most.max(had)));
        }
        for (stat, n) in [
            (&mut r.stats.strength, a.trained.strength),
            (&mut r.stats.endurance, a.trained.endurance),
            (&mut r.stats.agility, a.trained.agility),
            (&mut r.stats.intellect, a.trained.intellect),
        ] {
            stat.trained = (stat.trained + n * share).clamp(0.0, trained_cap(stat.base));
        }
    }
    super::research::add(world, &adds.research, share);
    for (id, a) in &adds.horses {
        if let Some(h) = horse_mut(world, id) {
            h.health = (h.health + a.health * share).clamp(0.0, MAX_HEALTH);
        }
    }
    let mut in_full = true;
    for (id, worn) in &adds.wear {
        for (good, n) in worn {
            in_full &= wear(world, rest, id, *good, n * share);
        }
    }
    for id in adds.buildings.keys().chain(adds.piles.keys()).chain(adds.wear.keys()) {
        settle_holder(world, id);
    }
    in_full
}

/// Whoever breeds a pair in the stable has it as far as the stable does.
fn tell_breeders(world: &mut WorldState, rest: &Resting, stable: usize) {
    let stable = &world.buildings[stable];
    for id in rest.day.stood.keys() {
        let Some(i) = resident_index(world, id) else { continue };
        let Some(ResidentOrder::Breed(o)) = &mut world.residents[i].order else { continue };
        if o.stable_id == stable.id {
            o.progress = kept_breeding(stable, &o.horse_ids).map_or(o.progress, |k| k.progress);
        }
    }
}

/// Gathers `n` more from the patch at `x,y`, or lets it grow back by itself where a day gathered
/// less than grew.
fn add_patch(world: &mut WorldState, at: &str, n: f64) {
    let Some((Ok(x), Ok(y))) = at.split_once(',').map(|(x, y)| (x.parse(), y.parse())) else {
        return;
    };
    if n <= 0.0 {
        return;
    }
    let tick = world.tick;
    let slot = world.patches.binary_search_by(|p| (p.y, p.x).cmp(&(y, x)));
    let left = slot.map_or(PATCH_SIZE, |i| patch_now(&world.patches[i], tick));
    let patch = Patch { x, y, left: (left - n).max(0.0), at: tick };
    match slot {
        Ok(i) => world.patches[i] = patch,
        Err(i) => world.patches.insert(i, patch),
    }
}

/// Wears what the resident `id` uses of `good` by a share `n` of its life. Worn out it breaks, and
/// they take another from the city's stocks; false when there is none.
fn wear(world: &mut WorldState, rest: &Resting, id: &str, good: Good, n: f64) -> bool {
    let Some(i) = resident_index(world, id).filter(|_| n > 0.0) else { return true };
    if held(&world.residents[i].carried, good) < 1.0 {
        return true;
    }
    let pieces = world.wear.entry(id.to_string()).or_default().entry(good).or_default();
    if pieces.is_empty() {
        pieces.push(0.0);
    }
    pieces[0] += n;
    if pieces[0] < 1.0 {
        return true;
    }
    pieces.remove(0);
    if pieces.is_empty() {
        let worn = world.wear.get_mut(id).expect("their gear");
        worn.shift_remove(&good);
        if worn.is_empty() {
            world.wear.shift_remove(id);
        }
    }
    let r = &mut world.residents[i];
    take_out(&mut r.carried, good, 1.0);
    let spare = rest.buildings.iter().find_map(|b| {
        let i = building_index(world, b)?;
        held(world.buildings[i].stock.as_ref()?, good).ge(&1.0).then_some(i)
    });
    if let Some(stock) = spare.and_then(|i| world.buildings[i].stock.as_mut()) {
        take_out(stock, good, 1.0);
        *world.residents[i].carried.entry(good).or_default() += 1.0;
    }
    settle_equipment(&mut world.residents[i]);
    spare.is_some()
}

/// What `ask` says of the world as it will be `days` days into the city's rest on `rest`, by its
/// stocks, its buildings' condition and the time; the world is as it was afterwards.
pub fn in_days<T>(
    world: &mut WorldState,
    rest: &Resting,
    days: u64,
    ask: impl FnOnce(&mut WorldState) -> T,
) -> T {
    let mut kept = Vec::new();
    let n = days as f64;
    for id in &rest.buildings {
        let Some(i) = building_index(world, id) else { continue };
        let from_hands = home_by(world, rest, id, n);
        let b = &mut world.buildings[i];
        kept.push((i, b.stock.clone(), b.decay, b.site.clone(), b.repair.clone()));
        if let Some(stock) = b.stock.as_mut().filter(|_| !from_hands.is_empty()) {
            from_hands
                .iter()
                .for_each(|(good, n)| add_goods(stock, *good, *n, &mut GoodsMade::default()));
        }
        if let Some(a) = rest.day.adds.buildings.get(id) {
            let mut made = GoodsMade::default();
            if let Some(stock) = &mut b.stock {
                for (good, a_day) in &a.stock {
                    add_goods(stock, *good, (a_day * n).round(), &mut made);
                }
                if let Some(food) = stock.get_mut(&Good::Food) {
                    // Half the days' own Food had half the time to spoil.
                    *food = (*food * (1.0 - FOOD_SPOIL_PER_DAY * n)).round().max(0.0);
                }
            }
            if let Some(site) = b.site.as_mut().or(b.repair.as_mut()) {
                for (good, a_day) in &a.delivered {
                    add_goods(&mut site.delivered, *good, (a_day * n).round(), &mut made);
                }
                site.work += a.work * n;
            }
        }
        if crate::repair::decays(b) {
            if let Some(lasts) = crate::repair::decay_days(b.kind) {
                b.decay = Some((b.decay.unwrap_or(0.0) + n / lasts).min(1.0));
            }
        }
    }
    let tick = world.tick;
    world.tick += days * super::DAY;
    let said = ask(world);
    world.tick = tick;
    for (i, stock, decay, site, repair) in kept {
        let b = &mut world.buildings[i];
        (b.stock, b.decay, b.site, b.repair) = (stock, decay, site, repair);
    }
    said
}

/// The city's rest, if it rests.
pub fn rest_of<'w>(world: &'w WorldState, city: &str) -> Option<&'w Resting> {
    match world.city_rests.get(city) {
        Some(CityRest::Resting(r)) => Some(r),
        Some(CityRest::Measuring(_) | CityRest::Measured(_)) | None => None,
    }
}
