//! What a city's decisions hang on (`CONTEXT.md`: Waking, "its NPC plan picks something new"):
//! while the answers stay the same, the next day goes like the last. Only read, nothing decided:
//! the planning pass itself runs on waking.

use csp_shared::balance::NPC_PLAN_TICKS;
use csp_shared::terrain::TerrainMap;
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{Building, City, CityProject, Good, Resting, Stance, Stock, WorldState};

use super::sells::could_sell;
use crate::npc_behaviour::npc_home;
use crate::npc_chain::{
    chain_good, chain_input, chain_store_index, holds_batch, own_workplaces, shortages, SurplusWork,
};
use crate::npc_founding::{founding_lacks, holds_food_first, is_full};
use crate::npc_growth::{city_grows, city_project, farms_full, no_farm};
use crate::npc_plan::{farmers_wanted, food_short, next_for};
use crate::npc_repair::repair_due;
use crate::npc_retaliate::turns_on;
use crate::npc_roads::spares_for_a_road;
use crate::npc_stance::{pick_stance, stance_of};
use crate::npc_threat::fade;
use crate::queries::building::materials_needed;
use crate::queries::city::city_residents;
use crate::queries::city::for_sale;
use crate::queries::city_area::{free_housing, has_food_surplus};
use crate::queries::names::held;
use crate::queries::residents::{can_work, is_down};
use crate::random::hash_str;
use crate::repair::{repair_materials_needed, worn_of_city};
use crate::world_index::{building_by_id, city_by_id, city_mut};

/// The answers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Asks {
    /// A pair that has waited long enough can have a child now.
    births: bool,
    /// Of each site and repair, the goods it waits for that the city has some of, and whether it
    /// has all it waits for: then its builders go for them.
    sites: Vec<(Vec<Good>, bool)>,
    /// What its plan goes by, at a city the game runs.
    plan: Option<PlanAsks>,
}

#[derive(Debug, Clone, PartialEq)]
struct PlanAsks {
    food: FoodAsks,
    project: Option<CityProject>,
    /// The goods it is short of, the shortest first apart.
    shortest: Option<Good>,
    short: Vec<Good>,
    /// What the next spare hand would work for.
    next: Option<Good>,
    /// Of those it lacks, the ones a workplace of its own can process now: it has a batch of what they
    /// are made of.
    processes: Vec<Good>,
    /// What its founding party lacks, and whether it could set out.
    founding: Vec<Good>,
    founds: (bool, bool),
    /// The goods its spare hands work for beyond its reserve.
    surplus: Vec<Good>,
    /// Repairs its builders and its road crew could take on.
    repairs: (bool, bool),
    /// It has what a road takes to spare.
    roads: bool,
    /// Buildings of the Trade Organization's that it repairs itself.
    worn: bool,
    sells: Vec<Good>,
    /// The stance its next first planning pass of a day picks.
    stance: Stance,
}

/// What a city's plan goes by that its Food alone decides.
#[derive(Debug, Clone, PartialEq)]
pub struct FoodAsks {
    short: bool,
    surplus: bool,
    farmers: i64,
}

fn food_asks(world: &WorldState, city: &City) -> FoodAsks {
    FoodAsks {
        short: food_short(world, city),
        surplus: has_food_surplus(world, city),
        farmers: farmers_wanted(world, city) as i64,
    }
}

/// What the plan of an NPC city goes by with `more` Food in its storage.
fn with_food(world: &mut WorldState, city: &City, more: f64) -> Option<FoodAsks> {
    let store = chain_store_index(world, city)?;
    let before = world.buildings[store].stock.clone();
    *world.buildings[store].stock.get_or_insert_default().entry(Good::Food).or_default() += more;
    let said = food_asks(world, city);
    world.buildings[store].stock = before;
    Some(said)
}

/// What an NPC city's plan goes by where its Food is at its highest of the day. Food comes in by
/// the load, not evenly over the day, so a plan that holds at the turn of a day may be made anew
/// within it. The measured day says how high it rose (`MeasuredDay::food_peak`); with `next`, the load
/// on the fullest of its piles comes in too.
pub fn asks_at_peak(
    world: &mut WorldState,
    city: &str,
    rest: &Resting,
    next: bool,
) -> Option<FoodAsks> {
    world.city_plans.get(city)?;
    // all: one city, looked up as it goes to rest.
    let city = world.cities.iter().find(|c| c.id == city)?.clone();
    let piles = world.piles.iter().filter(|p| next && rest.piles.contains(&p.id));
    let peak = piles.map(|p| held(&p.goods, Good::Food)).fold(rest.day.food_peak, f64::max);
    with_food(world, &city, peak)
}

/// How many of a city's planning passes (`npc_plan::plan_due`) fall after tick `from` up to tick `to`.
fn passes_between(city: &str, from: u64, to: u64) -> f64 {
    let at = |tick: u64| ((tick as f64 + f64::from(hash_str(city))) / NPC_PLAN_TICKS).floor();
    (at(to) - at(from)).max(0.0)
}

/// The game days of the planning passes a city at rest since `since` did not hold by now: its threats
/// faded at each (`npc_threat::fade`).
fn days_of_passes(world: &WorldState, city: &str, since: u64) -> f64 {
    passes_between(city, since, world.tick) * NPC_PLAN_TICKS / TICKS_PER_GAME_DAY
}

/// A city that rested since `since` wakes with its threats and danger places faded as its planning
/// passes would have let them fade meanwhile. Seeing nobody, it took no threat on: whoever comes into
/// its reach or near enough to see it wakes it.
pub fn fade_while_resting(world: &mut WorldState, city: &str, since: u64) {
    let days = days_of_passes(world, city, since);
    if let Some(c) = city_mut(world, city).filter(|c| for_sale(c) && days > 0.0) {
        fade(c, days, &[]);
    }
}

/// The stance an NPC city picks at its next first planning pass of a day (`npc_stance`), with its
/// threats faded as they will be by then: an Organization it turns on, else its needs'.
fn stance_picked(world: &WorldState, city: &City, size: i32, since: u64) -> Stance {
    if !for_sale(city) {
        return Stance::Grow;
    }
    let mut city = city.clone();
    let days = days_of_passes(world, &city.id, since);
    fade(&mut city, days, &[]);
    if turns_on(world, &city).is_some() {
        return Stance::Retaliate;
    }
    pick_stance(world, &city, size)
}

impl Asks {
    /// Whether the city picks another stance at its next first planning pass of a day than it holds
    /// now: a decision of its plan its day does not know (#1870).
    pub fn picks_another_stance(&self, city: &City) -> bool {
        self.plan.as_ref().is_some_and(|p| for_sale(city) && p.stance != stance_of(city))
    }
}

/// The goods of `goods`, each once, in a fixed order.
fn set(goods: impl Iterator<Item = Good>) -> Vec<Good> {
    let mut out: Vec<Good> = goods.collect();
    out.sort();
    out.dedup();
    out
}

/// What the city's decisions hang on, in the world as it is.
pub fn asks(world: &WorldState, terrain: &TerrainMap, city: &str, rest: &Resting) -> Asks {
    // all: one city, looked up as it goes to rest.
    let Some(city) = city_by_id(world, city) else {
        return Asks::default();
    };
    Asks {
        births: births(world, city),
        sites: sites(world, rest),
        plan: plan_asks(world, terrain, city, rest.since),
    }
}

/// What a site or a building under repair still needs.
pub fn needs_of(b: &Building) -> Stock {
    if b.site.is_some() {
        materials_needed(b)
    } else {
        repair_materials_needed(b)
    }
}

fn sites(world: &WorldState, rest: &Resting) -> Vec<(Vec<Good>, bool)> {
    let buildings: Vec<&Building> =
        rest.buildings.iter().filter_map(|id| building_by_id(world, id)).collect();
    let mut has = Stock::new();
    for (good, n) in buildings.iter().filter_map(|b| b.stock.as_ref()).flatten() {
        *has.entry(*good).or_default() += n;
    }
    let waits = |b: &&Building| {
        (b.site.is_some() || b.repair.is_some()).then(|| {
            let needs: Vec<(Good, f64)> =
                needs_of(b).into_iter().filter(|(_, n)| *n > 0.0).collect();
            let some = needs.iter().filter(|(g, _)| held(&has, *g) >= 1.0).map(|(g, _)| *g);
            (set(some), needs.iter().all(|(g, n)| held(&has, *g) >= *n))
        })
    };
    buildings.iter().filter_map(waits).collect()
}

fn births(world: &WorldState, city: &City) -> bool {
    let people = city_residents(world, &city.id);
    let waits = |p: &csp_shared::world::Pair| {
        world.tick as f64 - p.since >= csp_shared::balance::PAIRING_WAIT_DAYS * TICKS_PER_GAME_DAY
    };
    let on_the_way = people.iter().filter(|r| r.carrying.is_some()).count() as f64;
    people.iter().any(|r| r.carrying.is_none() && r.pair.as_ref().is_some_and(waits))
        && free_housing(world, &city.id) - on_the_way > 0.0
        && has_food_surplus(world, city)
}

fn plan_asks(
    world: &WorldState,
    terrain: &TerrainMap,
    city: &City,
    since: u64,
) -> Option<PlanAsks> {
    let plan = world.city_plans.get(&city.id)?;
    let home = npc_home(world, &city.id)?;
    let size = terrain.size;
    let tick = world.tick as f64;
    let adults: Vec<usize> = crate::queries::city::living_in(world, &city.id)
        .into_iter()
        .filter(|&i| {
            let r = &world.residents[i];
            r.city_id.as_ref() == Some(&city.id)
                && r.owner.is_none()
                && can_work(r.born_at, tick)
                && !is_down(r.down_until)
        })
        .collect();
    let food_short = food_short(world, city);
    let builds = !food_short || no_farm(world, city) || farms_full(world, city);
    let grows = city_grows(world, city, &adults);
    let project = builds.then(|| city_project(world, city, home, terrain, grows)).flatten();
    let short = shortages(world, city, size, project.as_ref());
    let store = chain_store_index(world, city);
    let surplus = SurplusWork::of(world, city, store.map(|s| &world.buildings[s]));
    let own = own_workplaces(world, city);
    let founding: Vec<Good> =
        founding_lacks(world, city, Some(home), size).iter().map(|s| s.good).collect();
    let stock = store.and_then(|s| world.buildings[s].stock.as_ref());
    let processes = short.iter().map(|s| s.good).chain(founding.iter().copied()).filter(|good| {
        chain_input(world, city, *good).is_some_and(|input| holds_batch(stock, &input))
            && own.iter().any(|b| b.site.is_none() && chain_good(world, b) == Some(*good))
    });
    let processes = set(processes);
    let wanted = own
        .into_iter()
        .filter(|b| surplus.full(world, b).is_some())
        .filter_map(|b| chain_good(world, b));
    Some(PlanAsks {
        food: food_asks(world, city),
        shortest: short.first().map(|s| s.good),
        short: set(short.iter().map(|s| s.good)),
        next: next_for(world, city, &short, size),
        processes,
        founding: set(founding.into_iter()),
        founds: (holds_food_first(world, city), is_full(world, city, plan)),
        surplus: set(wanted),
        repairs: (repair_due(world, city, store, false), repair_due(world, city, store, true)),
        roads: spares_for_a_road(world, city, store),
        worn: city.trade_org.is_some()
            && !(worn_of_city(world, &city.id, false).is_empty()
                && worn_of_city(world, &city.id, true).is_empty()),
        sells: could_sell(world, city, &adults, size),
        stance: stance_picked(world, city, size, since),
        project,
    })
}
