//! Does the Food get used? (T135.12, `docs/context/research.md`: research uses up what a realm makes
//! too much of): a game season of an NPC village and town left alone, with forest, stone and iron
//! ore in reach, and where their Food went: made, eaten, spoiled and researched, how many adults had
//! nothing to do, and how far they got towards Iron and a smithy. `--nocapture` shows the numbers.
//!
//! The Food is counted where the city holds it: its buildings' stock, piles on its buildings and
//! its residents' hands. Eaten is what its residents and horses eat a day (`FOOD_PER_DAY`,
//! `HORSE_FOOD_PER_DAY`), spoiled the day's share of what it held (`FOOD_SPOIL_PER_DAY`), researched
//! the Food of the levels it knows and of the progress it made. Made is what is left to balance
//! the books: it is net of anything that went out another way, as to a founding party.

use csp_shared::balance::{
    NpcCitySize, FOOD_PER_DAY, FOOD_SPOIL_PER_DAY, HORSE_FOOD_PER_DAY, NPC_TOWN, NPC_VILLAGE,
};
use csp_shared::footprint::covers;
use csp_shared::terrain::TerrainMap;
use csp_shared::time::{GAME_DAYS_PER_YEAR, TICKS_PER_GAME_DAY};
use csp_shared::world::{
    Building, BuildingKind, CityJobKind, Good, ResourceKind, Topic, WorldState,
};

use super::add_node;
use crate::invariants::check_all;
use crate::npc_behaviour::npc_home;
use crate::npc_chain::own_workplaces;
use crate::npc_cities::found_npc_city;
use crate::npc_growth::food_below_reserve;
use crate::npc_plan::food_short;
use crate::npc_test_world::{plains, Runner};
use crate::queries::city::city_residents;
use crate::queries::names::placed;
use crate::random::Mulberry32;
use crate::research::knowledge::known_topics;
use crate::world::create_world;

/// A game season: a quarter of a game year.
const SEASON_DAYS: usize = (GAME_DAYS_PER_YEAR / 4.0) as usize;

/// A city of `size` alone on a Plains map, with a forest, a stone and an iron ore node 50 tiles out.
fn city_with_nodes(size: &NpcCitySize) -> (WorldState, TerrainMap, String) {
    let mut terrain = plains(240);
    let mut world = create_world(&terrain, 1);
    let mut m = Mulberry32::new(5.0);
    let city = found_npc_city(&mut world, &terrain, size, 60, 60, &mut || m.next(), None);
    let home = npc_home(&world, &city).expect("a home").clone();
    let (hx, hy) = (home.x, home.y);
    add_node(&mut world, &mut terrain, ResourceKind::Forest, hx + 50.0, hy);
    add_node(&mut world, &mut terrain, ResourceKind::Stone, hx, hy + 50.0);
    add_node(&mut world, &mut terrain, ResourceKind::IronOre, hx + 50.0, hy + 50.0);
    (world, terrain, city)
}

/// The `good` the city holds: its buildings' stock, piles on its buildings, its residents' hands.
pub(super) fn held_by(world: &WorldState, city: &str, good: Good) -> f64 {
    let size = csp_shared::balance::MAP_SIZE;
    let ours: Vec<_> =
        world.buildings.iter().filter(|b| b.city_id.as_deref() == Some(city)).collect();
    let stock: f64 = ours.iter().filter_map(|b| b.stock.as_ref()?.get(&good).copied()).sum();
    let on = |x: f64, y: f64| ours.iter().any(|b| covers(placed(b), x as i32, y as i32, size));
    let piles: f64 = world
        .piles
        .iter()
        .filter(|p| on(p.x, p.y))
        .filter_map(|p| p.goods.get(&good).copied())
        .sum();
    let hands: f64 = world
        .residents
        .iter()
        .filter(|r| r.city_id.as_deref() == Some(city))
        .filter_map(|r| r.carried.get(&good).copied())
        .sum();
    stock + piles + hands
}

/// The Food the knower's research has used up: of the levels it knows and its progress.
pub(super) fn researched_food(world: &WorldState, knower: &str) -> f64 {
    let Some(r) = world.research.get(knower) else { return 0.0 };
    let known: f64 = r
        .known
        .iter()
        .flat_map(|(&t, &level)| (1..=level).map(move |l| (t, l)))
        .map(|(t, l)| crate::research::level_cost(t, l).1.get(&Good::Food).copied().unwrap_or(0.0))
        .sum();
    known + r.progress.values().filter_map(|p| p.used.get(&Good::Food).copied()).sum::<f64>()
}

/// What a city's grown residents do on a day: (grown residents, idle, researching, hands at its
/// mines or -1 with no mine).
pub(super) type Counts = (f64, f64, f64, f64);

/// Where a city's Food went over a run, and what its people did.
#[derive(Default)]
pub(super) struct Books {
    pub days: usize,
    pub residents_before: usize,
    pub residents_after: usize,
    pub held_before: f64,
    pub held_after: f64,
    pub eaten: f64,
    pub spoiled: f64,
    pub researched: f64,
    /// Grown residents counted each day, those idle and those researching, all told.
    pub adult_days: f64,
    pub idle_days: f64,
    pub scholar_days: f64,
    /// Hands at its mines counted each day, all told, and the days it had a mine.
    pub mine_hands: f64,
    pub mine_days: f64,
    /// The game day each topic was first known, in the order learned.
    pub learned: Vec<(Topic, usize)>,
    /// The game day its first smithy and smelter stood finished.
    pub smelter_day: Option<usize>,
    pub smithy_day: Option<usize>,
    /// The game day its scholars first used up Food.
    pub research_from: Option<usize>,
    pub iron_after: f64,
    pub ore_after: f64,
}

impl Books {
    pub fn made(&self) -> f64 {
        self.held_after - self.held_before + self.eaten + self.spoiled + self.researched
    }

    pub fn report(&self, name: &str) -> String {
        let per_day = |x: f64| x / self.days.max(1) as f64;
        let made = self.made();
        let learned: Vec<String> =
            self.learned.iter().map(|(t, d)| format!("{} d{d}", t.spec().label)).collect();
        let share = |x: f64| 100.0 * x / self.adult_days.max(1.0);
        let day = |d: Option<usize>| d.map_or("-".to_string(), |d| format!("d{d}"));
        format!(
            "{name}: {} days, residents {} -> {}\n  Food held {:.0} -> {:.0}; made {made:.0} \
             ({:.1}/day), eaten {:.0} ({:.0}%), spoiled {:.0} ({:.0}%), researched {:.0} ({:.0}%), \
             left over {:.0} ({:.0}%)\n  adults idle {:.1}%, researching {:.1}% ({:.1} of {:.1} a day); mine hands {:.1} \
             on {} days; research from {}, smelter {}, smithy {}; Iron {:.0}, iron ore {:.0} held at the end\n  \
             learned: {}\n",
            self.days,
            self.residents_before,
            self.residents_after,
            self.held_before,
            self.held_after,
            per_day(made),
            self.eaten,
            100.0 * self.eaten / made,
            self.spoiled,
            100.0 * self.spoiled / made,
            self.researched,
            100.0 * self.researched / made,
            self.held_after - self.held_before,
            100.0 * (self.held_after - self.held_before) / made,
            share(self.idle_days),
            share(self.scholar_days),
            per_day(self.scholar_days),
            per_day(self.adult_days),
            self.mine_hands / self.mine_days.max(1.0),
            self.mine_days,
            day(self.research_from),
            day(self.smelter_day),
            day(self.smithy_day),
            self.iron_after,
            self.ore_after,
            learned.join(", "),
        )
    }
}

/// Its buildings: those in its area and its workplaces outside it.
fn ours<'w>(world: &'w WorldState, city: &str) -> Vec<&'w Building> {
    let mut v: Vec<&Building> =
        world.buildings.iter().filter(|b| b.city_id.as_deref() == Some(city)).collect();
    if let Some(c) = world.cities.iter().find(|c| c.id == city) {
        for b in own_workplaces(world, c) {
            if !v.iter().any(|o| o.id == b.id) {
                v.push(b);
            }
        }
    }
    v
}

/// What an NPC city's plan has its grown residents do: (adults, idle, researching, hands at its
/// mines or -1 with none).
fn plan_counts(world: &WorldState, city: &str) -> Counts {
    let Some(plan) = world.city_plans.get(city) else { return (0.0, 0.0, 0.0, 0.0) };
    let count = |k: CityJobKind| plan.jobs.values().filter(|j| j.kind == k).count() as f64;
    let mines: Vec<&str> = ours(world, city)
        .into_iter()
        .filter(|b| b.kind == BuildingKind::Mine && b.site.is_none())
        .map(|b| b.id.as_str())
        .collect();
    let at_mines = plan
        .jobs
        .values()
        .filter(|j| j.building_id.as_deref().is_some_and(|b| mines.contains(&b)))
        .count() as f64;
    let mine = if mines.is_empty() { -1.0 } else { at_mines };
    if std::env::var("FOOD_USE_TRACE").is_ok()
        && world.tick.is_multiple_of(5 * TICKS_PER_GAME_DAY as u64)
    {
        trace(world, city, plan);
    }
    (plan.jobs.len() as f64, count(CityJobKind::Idle), count(CityJobKind::Research), mine)
}

/// A line on how its research goes: its Academy, topics, scholars and Food.
fn trace(world: &WorldState, city: &str, plan: &csp_shared::world::CityPlan) {
    let c = world.cities.iter().find(|c| c.id == city).expect("the city");
    let academy = ours(world, city).into_iter().find(|b| b.kind == BuildingKind::Academy);
    let state = academy.map_or("none".to_string(), |a| {
        let on_pile = world
            .piles
            .iter()
            .filter(|p| p.x == a.x && p.y == a.y)
            .map(|p| format!("{:?}", p.goods))
            .collect::<String>();
        format!(
            "{} topic {:?} pile {on_pile}",
            if a.site.is_some() { "site" } else { "stands" },
            a.topic
        )
    });
    let mut kinds: Vec<(String, usize)> = Vec::new();
    for j in plan.jobs.values() {
        let k = format!("{:?}", j.kind);
        match kinds.iter_mut().find(|(n, _)| *n == k) {
            Some(e) => e.1 += 1,
            None => kinds.push((k, 1)),
        }
    }
    let built: Vec<String> = ours(world, city)
        .into_iter()
        .filter(|b| {
            !matches!(
                b.kind,
                BuildingKind::House | BuildingKind::Wall | BuildingKind::Gate | BuildingKind::Road
            )
        })
        .map(|b| format!("{:?}{}", b.kind, if b.site.is_some() { "(site)" } else { "" }))
        .collect();
    eprintln!(
        "day {:.0}: Food {:.0} (stored {:.0}, reserve {:.0}) short {} below reserve {}; plan topic {:?}; academy {state}; jobs {kinds:?}; built {built:?}",
        world.tick as f64 / TICKS_PER_GAME_DAY,
        held_by(world, city, Good::Food),
        crate::queries::names::held(&crate::queries::npc_trade::npc_city_stock(world, c), Good::Food),
        crate::queries::names::held(&crate::queries::npc_trade::npc_reserve(world, c), Good::Food),
        food_short(world, c),
        food_below_reserve(world, c),
        plan.research,
    );
}

fn finished(world: &WorldState, city: &str, kind: BuildingKind) -> bool {
    ours(world, city).into_iter().any(|b| b.kind == kind && b.site.is_none())
}

/// Runs the city `days` game days, every invariant holding each day, and keeps its books.
pub(super) fn keep_books(
    world: &mut WorldState,
    terrain: &TerrainMap,
    city: &str,
    knower: &str,
    days: usize,
    step: &mut dyn FnMut(&mut WorldState, &TerrainMap),
    counts: &dyn Fn(&WorldState, &str) -> Counts,
) -> Books {
    let mut b = Books {
        residents_before: city_residents(world, city).len(),
        held_before: held_by(world, city, Good::Food),
        ..Books::default()
    };
    let researched_before = researched_food(world, knower);
    for day in 0..days {
        for _ in 0..TICKS_PER_GAME_DAY as usize {
            step(world, terrain);
            for (t, _) in known_topics(world, knower) {
                if !b.learned.iter().any(|(k, _)| *k == t) {
                    b.learned.push((t, day + 1));
                }
            }
        }
        let held = held_by(world, city, Good::Food);
        let residents = city_residents(world, city).len() as f64;
        let horses =
            world.horses.iter().filter(|h| h.city_id.as_deref() == Some(city)).count() as f64;
        b.eaten += residents * FOOD_PER_DAY + horses * HORSE_FOOD_PER_DAY;
        b.spoiled += held * FOOD_SPOIL_PER_DAY;
        let (adults, idle, scholars, mine) = counts(world, city);
        b.adult_days += adults;
        b.idle_days += idle;
        b.scholar_days += scholars;
        if mine >= 0.0 {
            b.mine_hands += mine;
            b.mine_days += 1.0;
        }
        if b.research_from.is_none() && researched_food(world, knower) > researched_before {
            b.research_from = Some(day + 1);
        }
        if b.smelter_day.is_none() && finished(world, city, BuildingKind::Smelter) {
            b.smelter_day = Some(day + 1);
        }
        if b.smithy_day.is_none() && finished(world, city, BuildingKind::Smithy) {
            b.smithy_day = Some(day + 1);
        }
        assert_eq!(check_all(world, terrain), [], "day {}", day + 1);
        b.days = day + 1;
    }
    b.held_after = held_by(world, city, Good::Food);
    b.researched = researched_food(world, knower) - researched_before;
    b.residents_after = city_residents(world, city).len();
    b.iron_after = held_by(world, city, Good::Iron);
    b.ore_after = held_by(world, city, Good::IronOre);
    b
}

/// The days to run: `FOOD_USE_DAYS` for a shorter look by hand, a season by default.
pub(super) fn days_to_run() -> usize {
    std::env::var("FOOD_USE_DAYS").ok().and_then(|d| d.parse().ok()).unwrap_or(SEASON_DAYS)
}

#[test]
#[ignore = "about 2 min alone; T135.12's numbers, --nocapture"]
fn where_an_npc_village_and_towns_food_goes_in_a_season() {
    let mut text = String::new();
    for (name, size) in [("village", &NPC_VILLAGE), ("town", &NPC_TOWN)] {
        let (mut world, terrain, city) = city_with_nodes(size);
        let mut runner = Runner::new(&terrain);
        let mut step = |w: &mut WorldState, t: &TerrainMap| runner.step(w, t);
        let b =
            keep_books(&mut world, &terrain, &city, &city, days_to_run(), &mut step, &plan_counts);
        text += &b.report(name);
        eprint!("{}", b.report(name));
    }
    eprint!("\n{text}");
}

mod player;
