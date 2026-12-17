//! A city played rested and in full from the same world, and how far apart the two come out:
//! resting is a shortcut, never a rule of its own (`CONTEXT.md`: Resting city). Test-only.
//!
//! No two full plays fare the same either. One unit of Food more or less sends one more hand to
//! the farms for good (an NPC city keeps its farmers), a load comes home the evening before or
//! the morning after. So the city is played in full several times from the same save, each with a
//! few units of Food more or less in its storage, and what the rested one holds must lie **between
//! the least and the most any of them held from two days before to two days after**, give or take
//! [`UNITS`] units and [`SHARE`] of it (one measured day's work is that far from an average day's).
//! What it built since is counted with its goods: on which day a load of Food comes home decides
//! whether a town begins a stable or saves its Wood for a founding party (the town of
//! `shortcut_tests`, played in full from its 58th day, begins one with 5 Food more and none with
//! up to 10 less). It has as many buildings, give or take one, and the same residents, each born on
//! the same day.

use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};

use csp_shared::balance::{MAX_HUNGER, MEAL_UNITS};
use csp_shared::terrain::TerrainMap;
use csp_shared::world::{Good, RunningScript, Stock, Task, WorldState};
use serde::{Deserialize, Serialize};

use super::census::kind_of;
use super::*;
use crate::game_test_world::Game;
use crate::goods_made::tally_goods;
use crate::queries::building::build_materials_of;
use crate::queries::residents::can_work;
use crate::ruins::standing;
use crate::script_runner::Waiting;
use crate::survival::FILL_PER_FOOD;

/// How far from the full plays a rested city may be: so many units of a good and this share of it.
const UNITS: f64 = 3.0;
const SHARE: f64 = 0.1;
/// Points of the hunger meter, the residents' average, beyond what it was at any hour of those days:
/// it goes up and down by 30 in one, and a city that woke for a visitor eats at other hours. Those
/// at home and those out travelling each have their own: at rest the meters at home stand still at
/// the turn of the day while the travellers' run on, and together they are at no hour of a full day.
const HUNGER: f64 = 5.0;
/// Share of the residents' average skill.
const SKILL: f64 = 0.05;
/// Food more or less in the storages of the full plays.
pub const FOOD: [f64; 8] = [0.0, 1.0, -1.0, 2.0, -2.0, 3.0, -3.0, 5.0];
/// Of the quick runs, which are so held to less.
pub const FEW: &[f64] = &[0.0, 1.0, -1.0];

/// No hour of the day looked at.
const NOT_YET: [(f64, f64); 2] = [(f64::INFINITY, f64::NEG_INFINITY); 2];

/// One way the city's days go: rested or in full, with what it held after each day.
pub struct Play {
    pub game: Game,
    start: Start,
    pub days: Vec<Fares>,
    /// The least and the most average hunger since the day began, of those at home and those away.
    fed: [(f64, f64); 2],
}

/// The world as the plays part.
struct Start {
    /// The city looked at, when the world has others.
    city: Option<String>,
    since: f64,
    /// Who lived there.
    there: BTreeSet<String>,
    /// Who of them was out travelling while it rested.
    away: BTreeSet<String>,
    /// What its buildings were built of.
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

/// The world with nothing in it but one city: its residents, wherever they are, its buildings and
/// carriages, the piles in its reach and those at its workplaces out of it: a hand at a mine far
/// out leaves a full load there (#1884: played in full a town's miner had, rested he still carried
/// it).
// all: one city of a world, once a day of a comparison.
pub(super) fn only(world: &WorldState, size: i32, city: &str) -> WorldState {
    let reaches = Reaches::of(world, size);
    let mut out = world.clone();
    let of = |id: &Option<String>| id.as_deref() == Some(city);
    let workplaces: BTreeSet<(i32, i32)> = world
        .cities
        .iter()
        .filter(|c| c.id == city)
        .flat_map(|c| c.workplace_ids.iter().flatten())
        .filter_map(|id| world.buildings.iter().find(|b| &b.id == id))
        .map(|b| (b.x as i32, b.y as i32))
        .collect();
    out.residents.retain(|r| of(&r.city_id));
    out.buildings.retain(|b| of(&b.city_id));
    out.carriages.retain(|c| of(&c.city_id));
    out.piles.retain(|p| {
        let at = (p.x as i32, p.y as i32);
        reaches.city_at(at.0, at.1) == Some(city) || workplaces.contains(&at)
    });
    out.vessels.clear();
    out
}

/// How the city fares.
#[derive(Debug, Clone)]
pub struct Fares {
    /// All there is of each good, and what was built in since the start.
    goods: Stock,
    /// The average of the residents at home, and of those who were away at the start.
    pub(super) hunger: [f64; 2],
    /// The least and the most that was at any hour of the day that ended.
    fed: [(f64, f64); 2],
    /// The residents' averages.
    skills: f64,
    standing: f64,
    decay: f64,
    residents: f64,
    /// The research work all realms put in, finished levels counted whole (`research_done`).
    research: f64,
    /// When each resident was born, in days: their ages. But for who joined it, grown up, from
    /// elsewhere: which drifter comes hangs on the world's next id.
    born: Vec<i64>,
}

/// The average hunger of everyone, or of one city's residents: those at home, and those away.
// all: the residents of a city, once an hour of a comparison.
fn hunger(world: &WorldState, city: Option<&str>, away: &BTreeSet<String>) -> [f64; 2] {
    [false, true].map(|out| {
        let of = world.residents.iter().filter(|r| city.is_none() || r.city_id.as_deref() == city);
        let of = of.filter(|r| away.contains(&r.id) == out);
        let (sum, n) = of.fold((0.0, 0.0), |(sum, n), r| (sum + r.hunger, n + 1.0));
        sum / f64::max(n, 1.0)
    })
}

impl Fares {
    fn of(world: &WorldState, size: i32, start: &Start) -> Self {
        match &start.city {
            Some(city) => Fares::of_all(&only(world, size, city), start),
            None => Fares::of_all(world, start),
        }
    }

    // all: the world holds one city.
    fn of_all(world: &WorldState, start: &Start) -> Self {
        let Start { since, there, away, built: before, .. } = start;
        let n = f64::max(world.residents.len() as f64, 1.0);
        let own = world.residents.iter().filter(|r| r.born_at >= *since || there.contains(&r.id));
        let mut born: Vec<i64> = own.map(|r| (r.born_at / TICKS_PER_GAME_DAY) as i64).collect();
        born.sort();
        let mut goods = tally_goods(world);
        for (good, n) in built(world) {
            *goods.entry(good).or_default() += n;
        }
        for (good, n) in before {
            *goods.entry(*good).or_default() -= n;
        }
        let hungry = hunger(world, None, away);
        Fares {
            goods,
            hunger: hungry,
            fed: hungry.map(|n| (n, n)),
            skills: world.residents.iter().flat_map(|r| r.skills.values()).sum::<f64>() / n,
            standing: world.buildings.iter().filter(|b| standing(b)).count() as f64,
            decay: world.buildings.iter().filter_map(|b| b.decay).sum(),
            residents: world.residents.len() as f64,
            research: super::research::done(world),
            born,
        }
    }
}

impl Play {
    /// The world from now on, looking at `city` of it, or at all of it when it has one only.
    pub fn new(
        world: WorldState,
        terrain: &TerrainMap,
        city: Option<&str>,
        all_awake: bool,
    ) -> Self {
        let mut game = Game::new(world, terrain.clone()).checking(&[
            "city-rests-sound",
            "measured-days-true",
            "goods-in-whole-units",
        ]);
        game.fed = false;
        game.scratch.waiting = Waiting::of(&game.world);
        game.scratch.rest.all_awake = all_awake;
        let mut start = Start {
            city: city.map(str::to_string),
            since: game.world.tick as f64,
            there: game.world.residents.iter().map(|r| r.id.clone()).collect(),
            away: BTreeSet::new(),
            built: Stock::new(),
        };
        start.built = match city {
            Some(city) => built(&only(&game.world, terrain.size, city)),
            None => built(&game.world),
        };
        let days = vec![Fares::of(&game.world, terrain.size, &start)];
        Play { game, start, days, fed: NOT_YET }
    }

    /// The same, with `away` out travelling while the city rests.
    pub(super) fn with_away(mut self, away: &BTreeSet<String>) -> Self {
        self.start.away = away.clone();
        self.days = vec![Fares::of(&self.game.world, self.game.terrain.size, &self.start)];
        self
    }

    /// One tick. Whoever joined the Player's city of a world of one gets the Work default, as its
    /// Player would give it: without it they starve.
    pub fn tick(&mut self) {
        self.game.tick();
        let world = &mut self.game.world;
        if world.tick.is_multiple_of(TICKS_PER_GAME_HOUR as u64) {
            let now = hunger(world, self.start.city.as_deref(), &self.start.away);
            for (fed, now) in self.fed.iter_mut().zip(now) {
                *fed = (fed.0.min(now), fed.1.max(now));
            }
        }
        if world.tick.is_multiple_of(DAY) {
            let fares = Fares::of(world, self.game.terrain.size, &self.start);
            self.days.push(Fares { fed: self.fed, ..fares });
            self.fed = NOT_YET;
        }
        if self.start.city.is_some() || !world.city_plans.is_empty() {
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

    /// Whether the city rests now.
    pub fn rests(&self) -> bool {
        let rests = |r: &CityRest| matches!(r, CityRest::Resting(_));
        match &self.start.city {
            Some(city) => self.game.world.city_rests.get(city).is_some_and(rests),
            None => self.game.world.city_rests.values().any(rests),
        }
    }
}

/// Adds `more` Food to the storage of the city, or of the world, that holds most.
pub fn more_food(world: &mut WorldState, city: Option<&str>, more: f64) {
    let of = world.buildings.iter_mut();
    let of = of.filter(|b| city.is_none() || b.city_id.as_deref() == city);
    let food = |s: &Stock| s.get(&Good::Food).copied().unwrap_or(0.0);
    let most = of.filter_map(|b| b.stock.as_mut()).max_by(|a, b| food(a).total_cmp(&food(b)));
    let held = most.expect("a storage").entry(Good::Food).or_default();
    *held = (*held + more).max(0.0);
}

/// Who of `city` (or of every city) rests at home: their hunger meters stand still at the turn of
/// the day until the city wakes.
pub fn at_home(world: &WorldState, city: Option<&str>) -> BTreeSet<String> {
    let rests = world.city_rests.iter().filter(|(id, _)| city.is_none_or(|c| c == id.as_str()));
    let stood = rests.filter_map(|(_, rest)| match rest {
        CityRest::Resting(rest) => Some(rest.day.stood.keys().cloned()),
        CityRest::Measuring(_) | CityRest::Measured(_) => None,
    });
    stood.flatten().collect()
}

/// The meals of the full play with `more` Food (Daniel, 2026-12-12; #1884): but in the one with
/// none more, each of `home` is set elsewhere on their meal round, up to one meal on, at a place of
/// it fixed by `more`. At rest their meters stand still at the turn of the day, so the rested city
/// wakes with each of them up to a meal from where the day played in full would have them, and
/// they eat at other hours (a village's builder gathered 15 Wood that none of the full plays did).
/// A fed meter goes round between a meal below full and full; one hungrier than that stays as it is.
pub fn other_meals(world: &mut WorldState, home: &BTreeSet<String>, more: f64) {
    if more == 0.0 {
        return;
    }
    let meal = MEAL_UNITS * FILL_PER_FOOD;
    let fed = MAX_HUNGER - meal;
    let mut m = crate::random::Mulberry32::new(1000.0 + more);
    for r in world.residents.iter_mut().filter(|r| home.contains(&r.id)) {
        let on = m.next() * meal;
        if r.hunger >= fed {
            r.hunger = fed + (r.hunger - fed + on).rem_euclid(meal);
        }
    }
}

/// Where a rested city came out furthest from the full plays: what of it, and how much of the
/// tolerance that takes. 0 is between them, over 1 is too far.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Worst {
    pub of: f64,
    pub what: String,
}

impl Worst {
    fn see(&mut self, of: f64, what: impl FnOnce() -> String) {
        if of > self.of {
            *self = Worst { of, what: what() };
        }
    }

    /// The further of the two.
    pub fn or(self, other: Worst) -> Worst {
        if other.of > self.of {
            other
        } else {
            self
        }
    }
}

/// The share of the tolerance by which `n` is below `least` or above `most`.
pub fn beyond(n: f64, (least, most): (f64, f64), units: f64, share: f64) -> f64 {
    let (by, may) = if n < least {
        (least - n, units + share * least)
    } else if n > most {
        (n - most, units + share * most)
    } else {
        return 0.0;
    };
    by / may.max(f64::MIN_POSITIVE)
}

/// How far from the full plays the rested city fares after `day` days.
pub fn apart(rested: &Fares, in_full: &[Vec<Fares>], day: usize) -> Worst {
    let near = || in_full.iter().flat_map(|play| &play[day.saturating_sub(2)..=day + 2]);
    let range = |of: &dyn Fn(&Fares) -> f64| {
        near().map(of).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), n| (a.min(n), b.max(n)))
    };
    let mut worst = Worst::default();
    let mut check = |what: &str, of: &dyn Fn(&Fares) -> f64, units: f64, share: f64| {
        let ((least, most), n) = (range(of), of(rested));
        worst.see(beyond(n, (least, most), units, share), || {
            format!("after {day} days {n:.2} {what}, played in full {least:.2} to {most:.2}")
        });
    };
    let mut goods: BTreeSet<Good> = rested.goods.keys().copied().collect();
    goods.extend(in_full.iter().flat_map(|play| play[day].goods.keys()));
    for good in goods {
        let held = |f: &Fares| f.goods.get(&good).copied().unwrap_or(0.0);
        check(&format!("{good:?}"), &held, UNITS, SHARE);
    }
    check("skill", &|f| f.skills, 0.0, SKILL);
    check("residents", &|f| f.residents, 0.0, 0.0);
    check("research", &|f| f.research, 0.0, SHARE);
    check("buildings", &|f| f.standing, 1.0, 0.0);
    check("decay", &|f| f.decay, 0.0, 0.01);
    for (i, whose) in ["at home", "away"].into_iter().enumerate() {
        let (n, least, most) =
            (rested.hunger[i], range(&|f| f.fed[i].0).0, range(&|f| f.fed[i].1).1);
        worst.see(beyond(n, (least, most), HUNGER, 0.0), || {
            format!(
                "after {day} days {n:.1} hunger {whose}, played in full {least:.1} to {most:.1}"
            )
        });
    }
    if !in_full.iter().any(|play| play[day].born == rested.born) {
        worst.see(f64::INFINITY, || {
            let full = &in_full[0][day].born;
            format!("after {day} days residents born {:?}, played in full {full:?}", rested.born)
        });
    }
    worst
}

/// One city of many, played rested and in full from the same world.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub city: String,
    pub kind: String,
    /// The tick of the world both were played from, and the days they were played for.
    pub from: u64,
    pub days: usize,
    /// How many of them it rested.
    pub rested: f64,
    pub worst: Worst,
}

impl Display for Sample {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let Sample { city, kind, from, days, rested, worst } = self;
        write!(f, "{kind} {city} from tick {from}: rested {rested:.1} of {days} days, ")?;
        match worst.of {
            0.0 => write!(f, "as in full"),
            of => write!(f, "{of:.2} of the tolerance ({})", worst.what),
        }
    }
}

/// The cities at rest, by kind, one of each kind picked by `pick`: every kind is looked at, not
/// only the one there is most of.
// all: the cities at rest, once a comparison.
pub fn picks(world: &WorldState, pick: u64) -> Vec<String> {
    let mut kinds: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let rests = |id: &String| matches!(world.city_rests.get(id), Some(CityRest::Resting(_)));
    for c in world.cities.iter().filter(|c| rests(&c.id)) {
        kinds.entry(kind_of(world, c)).or_default().push(&c.id);
    }
    kinds.values().map(|of| of[(pick % of.len() as u64) as usize].to_string()).collect()
}

/// `city`, at rest, played on from `world` rested whenever it can be, and in full, and compared after
/// each of `at` days: with a [`FEW`] full plays, and if those do not reach as far as the rested one
/// with all of [`FOOD`], which the tolerance is set by.
pub fn sample(world: &WorldState, terrain: &TerrainMap, city: &str, at: &[usize]) -> Sample {
    let quick = sample_with(world, terrain, city, at, FEW);
    if quick.worst.of <= 1.0 {
        return quick;
    }
    sample_with(world, terrain, city, at, &FOOD)
}

/// The same with the full plays of `food`, all side by side.
fn sample_with(
    world: &WorldState,
    terrain: &TerrainMap,
    city: &str,
    at: &[usize],
    food: &[f64],
) -> Sample {
    let days = *at.last().expect("a day to compare");
    let away: BTreeSet<String> = match world.city_rests.get(city) {
        Some(CityRest::Resting(rest)) => {
            let of = world.residents.iter().filter(|r| r.city_id.as_deref() == Some(city));
            of.map(|r| r.id.clone()).filter(|id| !rest.day.stood.contains_key(id)).collect()
        }
        _ => BTreeSet::new(),
    };
    let home = at_home(world, Some(city));
    let in_full = |more: f64| {
        let mut world = world.clone();
        let mut scratch = Scratch::default();
        let resting: Vec<String> = world.city_rests.keys().cloned().collect();
        for id in resting {
            wake(&mut world, &mut scratch, &id, Why::Changed);
        }
        more_food(&mut world, Some(city), more);
        other_meals(&mut world, &home, more);
        let mut play = Play::new(world, terrain, Some(city), true).with_away(&away);
        while play.days.len() <= days + 2 {
            play.tick();
        }
        play.days
    };
    // Only the city looked at rests: the others are played in full here as in the full plays, so
    // what they do to it, a trader one of them sends to sell there above all, is the same in both
    // (#1900: a town that woke from its rest a day on sent a load of IronOre to the trading post
    // looked at that it never sent played in full; its own rest fared as in full).
    let rested = || {
        let mut world = world.clone();
        let mut scratch = Scratch::default();
        let others: Vec<String> =
            world.city_rests.keys().filter(|id| *id != city).cloned().collect();
        for id in others {
            wake(&mut world, &mut scratch, &id, Why::Changed);
        }
        let mut play = Play::new(world, terrain, Some(city), false).with_away(&away);
        play.game.scratch.rest.only = Some(city.to_string());
        let (mut ticks, mut resting) = (0, 0);
        while play.days.len() <= days {
            play.tick();
            ticks += 1;
            resting += u64::from(play.rests());
        }
        (play.days, resting as f64 / ticks as f64 * days as f64)
    };
    let ((rested, resting), full) = std::thread::scope(|s| {
        let full: Vec<_> = food.iter().map(|&more| s.spawn(move || in_full(more))).collect();
        let full: Vec<_> = full.into_iter().map(|t| t.join().expect("played in full")).collect();
        (rested(), full)
    });
    let of_city = world.cities.iter().find(|c| c.id == city).expect("a city");
    let worst = at.iter().map(|&day| apart(&rested[day], &full, day));
    Sample {
        city: city.to_string(),
        kind: kind_of(world, of_city).to_string(),
        from: world.tick,
        days,
        rested: resting,
        worst: worst.fold(Worst::default(), Worst::or),
    }
}
