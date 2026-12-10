//! Resting is a shortcut, never a rule of its own (`CONTEXT.md`: Resting city): a city that rests
//! fares as it would have fared played in full.
//!
//! No two full plays fare the same either. One unit of Food more or less sends one more hand to
//! the farms for good (an NPC city keeps its farmers), a load comes home the evening before or
//! the morning after. So the city is played in full eight times from the same save, each with a
//! few units of Food more or less in its storage, and what the rested one holds must lie **between
//! the least and the most any of them held from two days before to two days after**, give or take
//! [`UNITS`] units and [`SHARE`] of it (one measured day's work is that far from an average day's).
//! What it built since is counted with its goods: on which day a load of Food comes home decides
//! whether a town begins a stable or saves its Wood for a founding party (the town below, played
//! in full from its 58th day, begins one with 5 Food more and none with up to 10 less). It has as
//! many buildings, give or take one,
//! and the same residents, each born on the same day.

use csp_shared::balance::NPC_TOWN;
use csp_shared::terrain::{tile_index, Terrain, TerrainMap};
use csp_shared::world::{Good, ResourceKind, ResourceNode, RunningScript, Stock, Task, WorldState};

use super::*;
use crate::game_test_world::Game;
use crate::goods_made::tally_goods;
use crate::npc_cities::found_npc_city;
use crate::npc_test_world::{plains, village};
use crate::queries::building::build_materials_of;
use crate::queries::residents::can_work;
use crate::random::Mulberry32;
use crate::ruins::standing;
use crate::test_support::world_with_city;
use crate::world::create_world;

/// How far from the full plays a rested city may be: so many units of a good and this share of it.
const UNITS: f64 = 3.0;
const SHARE: f64 = 0.1;
/// Points of the hunger meter, the residents' average, beyond what it was at any hour of those days:
/// it goes up and down by 30 in one, and a city that woke for a visitor eats at other hours.
const HUNGER: f64 = 5.0;
/// Share of the residents' average skill.
const SKILL: f64 = 0.05;
/// Food more or less in the storages of the full plays.
const FOOD: [f64; 8] = [0.0, 1.0, -1.0, 2.0, -2.0, 3.0, -3.0, 5.0];
/// Of the quick runs, which are so held to less.
const FEW: &[f64] = &[0.0, 1.0, -1.0];

/// A generated NPC town with a forest, stone and iron 60 tiles away.
fn town() -> (WorldState, TerrainMap) {
    let mut terrain = plains(400);
    let mut world = create_world(&terrain, 1);
    let mut m = Mulberry32::new(5.0);
    let city = found_npc_city(&mut world, &terrain, &NPC_TOWN, 140, 140, &mut || m.next(), None);
    let home = crate::npc_behaviour::npc_home(&world, &city).expect("a home");
    let (hx, hy) = (home.x, home.y);
    for (kind, ground, x, y) in [
        (ResourceKind::Forest, Terrain::Forest, hx + 60.0, hy),
        (ResourceKind::Stone, Terrain::Hills, hx, hy + 60.0),
        (ResourceKind::IronOre, Terrain::Hills, hx + 60.0, hy + 60.0),
    ] {
        let id = format!("{kind:?}");
        let richness = Default::default();
        world.nodes.push(ResourceNode { id, kind, x, y, richness, stock: None });
        terrain.tiles[tile_index(terrain.size, x as i32, y as i32)] = ground as u8;
    }
    (world, terrain)
}

/// One way the city's days go: rested or in full, with what it held after each day.
struct Play {
    game: Game,
    start: Start,
    days: Vec<Fares>,
    /// The least and the most average hunger since the day began.
    fed: (f64, f64),
}

/// The world as the plays part: the tick, who lived there and what its buildings were built of.
struct Start {
    since: f64,
    there: BTreeSet<String>,
    built: Stock,
}

/// The materials in the finished buildings.
fn built(world: &WorldState) -> Stock {
    let mut out = Stock::new();
    for b in world.buildings.iter().filter(|b| standing(b)) {
        for (good, n) in build_materials_of(b.kind, b.material) {
            *out.entry(good).or_default() += n;
        }
    }
    out
}

/// How the city fares.
#[derive(Debug, Clone)]
struct Fares {
    /// All there is of each good, and what was built in since the start.
    goods: Stock,
    /// The residents' averages.
    hunger: f64,
    /// The least and the most that was at any hour of the day that ended.
    fed: (f64, f64),
    skills: f64,
    standing: f64,
    decay: f64,
    residents: f64,
    /// When each resident was born, in days: their ages. But for who joined it, grown up, from
    /// elsewhere: which drifter comes hangs on the world's next id.
    born: Vec<i64>,
}

/// The residents' average hunger.
fn hunger(world: &WorldState) -> f64 {
    world.residents.iter().map(|r| r.hunger).sum::<f64>() / world.residents.len() as f64
}

impl Fares {
    fn of(world: &WorldState, Start { since, there, built: before }: &Start) -> Self {
        let n = world.residents.len() as f64;
        let own = world.residents.iter().filter(|r| r.born_at >= *since || there.contains(&r.id));
        let mut born: Vec<i64> = own.map(|r| (r.born_at / TICKS_PER_GAME_DAY) as i64).collect();
        born.sort();
        let mut goods = tally_goods(world);
        for (good, n) in built(world) {
            *goods.entry(good).or_default() += n - before.get(&good).copied().unwrap_or(0.0);
        }
        Fares {
            goods,
            hunger: hunger(world),
            fed: (hunger(world), hunger(world)),
            skills: world.residents.iter().flat_map(|r| r.skills.values()).sum::<f64>() / n,
            standing: world.buildings.iter().filter(|b| standing(b)).count() as f64,
            decay: world.buildings.iter().filter_map(|b| b.decay).sum(),
            residents: n,
            born,
        }
    }
}

impl Play {
    fn new(world: WorldState, terrain: &TerrainMap, all_awake: bool) -> Self {
        let mut game = Game::new(world, terrain.clone()).checking(&[
            "city-rests-sound",
            "measured-days-true",
            "goods-in-whole-units",
        ]);
        game.fed = false;
        game.scratch.rest.all_awake = all_awake;
        let there = game.world.residents.iter().map(|r| r.id.clone()).collect();
        let since = game.world.tick as f64;
        let start = Start { since, there, built: built(&game.world) };
        let days = vec![Fares::of(&game.world, &start)];
        Play { game, start, days, fed: (f64::INFINITY, f64::NEG_INFINITY) }
    }

    /// One tick. Whoever joined a Player's city gets the Work default, as its Player would give
    /// it: without it they starve.
    fn tick(&mut self) {
        self.game.tick();
        let world = &mut self.game.world;
        if world.tick.is_multiple_of(TICKS_PER_GAME_HOUR as u64) {
            let now = hunger(world);
            self.fed = (self.fed.0.min(now), self.fed.1.max(now));
        }
        if world.tick.is_multiple_of(DAY) {
            self.days.push(Fares { fed: self.fed, ..Fares::of(world, &self.start) });
            self.fed = (f64::INFINITY, f64::NEG_INFINITY);
        }
        if !world.city_plans.is_empty() {
            return;
        }
        let working = |s: &RunningScript| s.task == Some(Task::Work);
        let work = world.residents.iter().find_map(|r| r.script.clone().filter(working));
        let tick = world.tick as f64;
        for r in world.residents.iter_mut().filter(|r| r.city_id.is_some() && r.script.is_none()) {
            if r.order.is_none() && can_work(r.born_at, tick) {
                let script = work.clone().expect("a script");
                r.script = Some(RunningScript { memory: Default::default(), ..script });
            }
        }
    }

    fn rests(&self) -> bool {
        self.game.world.city_rests.values().any(|r| matches!(r, CityRest::Resting(_)))
    }
}

/// The only city of a world, played in full for `warm` days and on until it goes to rest, then for
/// `days` more, rested whenever it can be and in full, and compared after each of `at`. Returns
/// how many of the days it rested.
fn compare(world: WorldState, terrain: &TerrainMap, warm: u64, at: &[usize], food: &[f64]) -> f64 {
    let mut before = Play::new(world, terrain, true);
    for _ in 0..warm * DAY {
        before.tick();
    }
    let mut rested = Play::new(before.game.world, terrain, false);
    while !rested.rests() {
        rested.tick();
        assert!(rested.game.world.tick < (warm + 60) * DAY, "the city never rests");
    }
    // From here on, with its first day of rest before it.
    let rests = std::mem::take(&mut rested.game.world);
    let wakes = std::mem::take(&mut rested.game.scratch);
    let mut rested = Play::new(rests, terrain, false);
    rested.game.scratch = wakes;
    let days = *at.last().expect("a day to compare");
    let in_full: Vec<Vec<Fares>> = food
        .iter()
        .map(|more| {
            let mut world = rested.game.world.clone();
            world.city_rests.clear();
            world.rest_changes += 1;
            let most =
                world.buildings.iter_mut().filter_map(|b| b.stock.as_mut()).max_by(|a, b| {
                    let food = |s: &Stock| s.get(&Good::Food).copied().unwrap_or(0.0);
                    food(a).total_cmp(&food(b))
                });
            *most.expect("a storage").entry(Good::Food).or_default() += more;
            let mut play = Play::new(world, terrain, true);
            for _ in 0..(days as u64 + 2) * DAY {
                play.tick();
            }
            play.days
        })
        .collect();
    let mut resting = 0;
    for _ in 0..days as u64 * DAY {
        rested.tick();
        resting += u64::from(rested.rests());
    }
    for &day in at {
        same_within(&rested.days[day], &in_full, day);
    }
    let resting = resting as f64 / TICKS_PER_GAME_DAY;
    eprintln!("rested {resting:.1} of {days} days, {:?}", rested.game.scratch.rest.wakes);
    resting
}

/// Whether the rested city fares as the full plays after `day` days, within the tolerance above.
fn same_within(rested: &Fares, in_full: &[Vec<Fares>], day: usize) {
    let near = |of: &dyn Fn(&Fares) -> f64| {
        let days = in_full.iter().flat_map(|play| &play[day.saturating_sub(2)..=day + 2]);
        days.map(of).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), n| (a.min(n), b.max(n)))
    };
    let check = |what: &str, of: &dyn Fn(&Fares) -> f64, units: f64, share: f64| {
        let ((least, most), n) = (near(of), of(rested));
        assert!(
            n >= least - units - share * least && n <= most + units + share * most,
            "after {day} days the rested city has {n} {what}, played in full {least} to {most}"
        );
    };
    let mut goods: BTreeSet<Good> = rested.goods.keys().copied().collect();
    goods.extend(in_full.iter().flat_map(|play| play[day].goods.keys()));
    for good in goods {
        let held = |f: &Fares| f.goods.get(&good).copied().unwrap_or(0.0);
        check(&format!("{good:?}"), &held, UNITS, SHARE);
    }
    let hours = in_full.iter().flat_map(|play| &play[day.saturating_sub(2)..=day + 2]);
    let (least, most) = hours
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), f| (a.min(f.fed.0), b.max(f.fed.1)));
    let hunger = rested.hunger;
    assert!(
        hunger >= least - HUNGER && hunger <= most + HUNGER,
        "after {day} days the rested city has {hunger} hunger, played in full {least} to {most}"
    );
    check("skill", &|f| f.skills, 0.0, SKILL);
    check("residents", &|f| f.residents, 0.0, 0.0);
    check("buildings", &|f| f.standing, 1.0, 0.0);
    check("decay", &|f| f.decay, 0.0, 0.01);
    assert!(
        in_full.iter().any(|play| play[day].born == rested.born),
        "after {day} days the rested city's residents are others: {:?}, played in full {:?}",
        rested.born,
        in_full[0][day].born
    );
}

#[test]
fn a_rested_village_fares_as_one_played_in_full() {
    let v = village(None);
    assert!(compare(v.world, &v.terrain, 0, &[1, 5], FEW) >= 1.9);
}

#[test]
fn a_rested_players_city_fares_as_one_played_in_full() {
    let (world, terrain) = world_with_city();
    assert!(compare(world, &terrain, 0, &[1], FEW) >= 0.9);
}

#[test]
#[ignore = "51 s alone; see #1789"]
fn a_village_rested_for_a_month_fares_as_one_played_in_full() {
    let v = village(None);
    assert!(compare(v.world, &v.terrain, 0, &[1, 5, 30], &FOOD) >= 11.0);
    let v = village(None);
    assert!(compare(v.world, &v.terrain, 40, &[1, 5, 30], &FOOD) >= 11.0);
}

#[test]
#[ignore = "45 s alone; see #1789"]
fn a_players_city_rested_for_a_month_fares_as_one_played_in_full() {
    let (world, terrain) = world_with_city();
    assert!(compare(world, &terrain, 0, &[1, 5, 30], &FOOD) >= 11.0);
}

/// It grows all the time, and rests between two projects.
#[test]
#[ignore = "68 s alone; see #1789"]
fn a_town_rested_for_a_month_fares_as_one_played_in_full() {
    let (world, terrain) = town();
    assert!(compare(world, &terrain, 6, &[1, 5, 30], &FOOD) >= 3.0);
}
