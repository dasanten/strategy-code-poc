//! T101.6: the staged city of Epic 80 (`big_city`) with a coal node in reach goes for Steel
//! (`CONTEXT.md`: NPC reserve) and ends a game season with steel-armed soldiers, with no more of
//! its adults idle than the same city without the coal node. `--nocapture` shows both runs.

use csp_shared::time::GAME_DAYS_PER_YEAR;
use csp_shared::world::{BuildingKind, City, Good, ResourceKind, WorldState};

use super::add_node;
use super::big_city_fixture::{
    big_city, big_city_hold_report, big_city_report, run_big_city, BigCity, BigCityHold,
    BigCityWatch,
};
use crate::invariants::check_all;
use crate::npc_chain::own_workplaces;
use crate::queries::city::city_residents;
use crate::queries::npc_trade::{npc_archer_target, npc_makes_steel, npc_soldier_target};
use crate::queries::residents::can_work;

/// A game season: a quarter of a game year.
const SEASON_DAYS: usize = (GAME_DAYS_PER_YEAR / 4.0) as usize;

/// The first game day its idle share is watched from, as in the big city's own runs.
const WATCHED_FROM_DAY: f64 = 30.0;

/// The day whose soldier target the season must have armed by its end: a soldier the city wanted
/// by then has had the last fortnight of the season for a steel sword to be made and fetched; one
/// it took on in those last days, as a city that grew late does, may still be waiting for theirs.
const ARMED_BY_DAY: usize = SEASON_DAYS - 15;

/// How much more of its adults the steel city may have idle, on the mean over its plans, than
/// the same city without the coal node: a run's noise, no more.
const IDLE_SLACK: f64 = 0.02;

/// What a season of the big city came to.
struct Season {
    hold: BigCityHold,
    steel_armed: usize,
    soldiers_wanted: f64,
    /// Its soldier target on day `ARMED_BY_DAY`.
    wanted_by_then: f64,
    smelters: usize,
    report: String,
}

/// Runs the big city, on a map with room, for a game season, with a coal node in its reach or
/// without.
fn season(coal: bool) -> Season {
    let mut staged: BigCity = big_city(None, 1300);
    if coal {
        let east = staged.world.nodes.iter().map(|n| n.x).fold(0.0, f64::max);
        add_node(&mut staged.world, &mut staged.terrain, ResourceKind::Coal, east, 100.0);
        assert!(npc_makes_steel(&staged.world, staged.city()));
    }
    let mut watch = BigCityWatch::new(WATCHED_FROM_DAY);
    let (mut day, mut wanted_by_then) = (0, 0.0);
    let run = run_big_city(
        &mut staged,
        SEASON_DAYS,
        15,
        &mut |s| {
            assert_eq!(check_all(&s.world, &s.terrain), []);
            day += 1;
            if day == ARMED_BY_DAY {
                wanted_by_then = soldiers_wanted(&s.world, s.city());
            }
        },
        &mut |s| watch.tick(s),
    );
    let world = &staged.world;
    let people = city_residents(world, &staged.city);
    let steel_armed = people
        .iter()
        .filter(|r| {
            r.health > 0.0 && r.carried.get(&Good::SteelSword).copied().unwrap_or(0.0) > 0.0
        })
        .count();
    let smelters = own_workplaces(world, staged.city())
        .iter()
        .filter(|b| b.kind == BuildingKind::Smelter && b.site.is_none())
        .count();
    Season {
        hold: watch.hold(),
        steel_armed,
        soldiers_wanted: soldiers_wanted(world, staged.city()),
        wanted_by_then,
        smelters,
        report: big_city_report(&run),
    }
}

/// How many soldiers with a sword `city` wants now: its soldier target less its archers, who
/// carry a Bow, not a sword (`CONTEXT.md`: Ranged combat): those it has, which may be one more
/// than its archer target for a while.
fn soldiers_wanted(world: &WorldState, city: &City) -> f64 {
    let tick = world.tick as f64;
    let people = city_residents(world, &city.id);
    let adults =
        people.iter().filter(|r| r.health > 0.0 && can_work(r.born_at, tick)).count() as f64;
    let bows = people
        .iter()
        .filter(|r| r.health > 0.0 && r.carried.get(&Good::Bow).copied().unwrap_or(0.0) > 0.0)
        .count() as f64;
    npc_soldier_target(adults) - npc_archer_target(world, city, adults).max(bows)
}

#[test]
#[ignore = "369.1 s alone: two game seasons of the big city, side by side"]
fn with_a_coal_node_in_reach_ends_a_season_steel_armed_and_no_more_idle() {
    let (iron, steel) = std::thread::scope(|s| {
        let iron = s.spawn(|| season(false));
        let steel = s.spawn(|| season(true));
        (iron.join().expect("the iron run"), steel.join().expect("the steel run"))
    });
    for (name, run) in [("without coal", &iron), ("with a coal node", &steel)] {
        eprintln!(
            "Big city {name}, {SEASON_DAYS} days: {} steel-armed of {} soldiers ({} on day \
             {ARMED_BY_DAY}), {} smelters\n{}\n{}",
            run.steel_armed,
            run.soldiers_wanted,
            run.wanted_by_then,
            run.smelters,
            run.report,
            big_city_hold_report(&run.hold)
        );
    }
    assert_eq!(iron.steel_armed, 0);
    assert!(steel.smelters >= 2, "an Iron and a Steel smelter");
    // Every soldier it wanted a fortnight before the end carries steel by then; soldiers it took
    // on later, growing, may still wait for their sword (coordinator, 2026-12-12: what the test
    // is about is a city with Coal in reach arming its soldiers with steel, not how fast it grew).
    // Shrunk since, it wants fewer: those it no longer wants need no sword.
    let due = steel.wanted_by_then.min(steel.soldiers_wanted);
    assert!(
        steel.steel_armed as f64 >= due,
        "{} steel-armed of {} wanted on day {ARMED_BY_DAY}, {} at the end",
        steel.steel_armed,
        steel.wanted_by_then,
        steel.soldiers_wanted
    );
    assert!(
        steel.hold.mean_idle_share <= iron.hold.mean_idle_share + IDLE_SLACK,
        "idle {:.3} with coal, {:.3} without",
        steel.hold.mean_idle_share,
        iron.hold.mean_idle_share
    );
}
