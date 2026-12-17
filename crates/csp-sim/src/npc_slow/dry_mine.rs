//! Moving on from a dry node (`CONTEXT.md`: Running dry, NPC city; T102.4), its slow run: the
//! staged big city of Epic 80 with its iron ore vein nearly empty and a second iron ore node
//! further off works the second once it has moved on, idle no more than before over a season.
//! Its builders tear the dead mine down. `--nocapture` shows when the vein ran dry, the new mine
//! and the idle shares.

use csp_shared::balance::{WORKPLACE_MAX_WORKERS, WORK_OUTPUT_PER_DAY};
use csp_shared::time::{GAME_DAYS_PER_YEAR, TICKS_PER_GAME_DAY};
use csp_shared::world::{BuildingKind, CityJobKind, Good, ResourceKind, VeinStock};

use super::big_city_fixture::{big_city, BigCity};
use super::{add_node, room_for_daughters_at, unhurried_walking};
use crate::invariants::check_all;
use crate::npc_chain::own_workplaces;
use crate::npc_test_world::Runner;
use crate::queries::building::workplace_node;
use crate::queries::city::city_residents;
use crate::queries::names::held;
use crate::queries::npc_trade::npc_reserve;
use crate::queries::residents::{can_work, is_down};
use crate::tick::Scratch;

/// A game season: a quarter of a game year.
const SEASON_DAYS: usize = (GAME_DAYS_PER_YEAR / 4.0) as usize;

/// Game days a full crew takes to empty the vein the staged city starts on. Short enough that it
/// runs dry mid-season while the city researches: its scholars and its topic's reserve leave its
/// mine about a third of its crew until then (15 days ran dry on day 96, too late to see it move on).
const VEIN_DAYS_LEFT: f64 = 7.0;

/// The first game day the city counts as settled from its staging, everyone free at home.
const SETTLED_FROM_DAY: f64 = 5.0;

/// Game days after the vein ran dry that the city has to move on before it is held to its idle
/// share again.
const MOVING_ON_DAYS: f64 = 15.0;

/// How far its mean idle share after moving on may lie above the one before, as a share of its
/// adults: about one adult of its hundred.
const IDLE_SLACK: f64 = 0.01;

/// The share of its plans after moving on that put someone to work at the new mine, at least (81%
/// when measured, 75% since #1379: a full city's farmers win the Food its founding waits on too).
const MOST_WORKED: f64 = 0.7;

/// The share of its adults the city's plan leaves idle, of those who could work: one carrying a
/// child gets no work (`CONTEXT.md`: Standing idle). Since its spare hands work past their caps
/// (T97.9) it founds a second daughter within the season, and the few it keeps who carry a child
/// would count for more of those left than its idle hands do.
fn idle_share(s: &BigCity) -> Option<f64> {
    let world = &s.world;
    let plan = world.city_plans.get(&s.city)?;
    let tick = world.tick as f64;
    let adults: Vec<_> = city_residents(world, &s.city)
        .into_iter()
        .filter(|r| !is_down(r.down_until) && can_work(r.born_at, tick) && r.carrying.is_none())
        .collect();
    let idle = adults
        .iter()
        .filter(|r| plan.jobs.get(&r.id).is_some_and(|j| j.kind == CityJobKind::Idle))
        .count();
    Some(idle as f64 / adults.len() as f64)
}

#[test]
#[ignore = "341.4 s alone; see #1132"]
fn a_big_city_whose_vein_runs_dry_ends_a_season_working_the_next_node_no_idler_than_before() {
    let mut staged = big_city(None, 1300);
    // Its mine's vein nearly empty, the spare iron ore node beside it gone, another further off.
    let mine = own_workplaces(&staged.world, staged.city())
        .into_iter()
        .find(|b| b.kind == BuildingKind::Mine)
        .expect("its mine")
        .clone();
    let ore = workplace_node(&staged.world, &mine).expect("its node").id.clone();
    let crew_day = WORK_OUTPUT_PER_DAY.get("ironOre").expect("iron ore")
        * WORKPLACE_MAX_WORKERS.get("mine").expect("a mine");
    let left = (crew_day * VEIN_DAYS_LEFT).round();
    let node = staged.world.nodes.iter_mut().find(|n| n.id == ore).expect("its node");
    node.stock = Some(VeinStock { first: left * 10.0, left, made: left * 9.0 });
    staged.world.nodes.retain(|n| {
        n.kind != ResourceKind::IronOre || n.id == ore || n.x != mine.x + 10.0 || n.y != mine.y
    });
    let far = (mine.x + 70.0, mine.y + 60.0);
    let ore2 =
        add_node(&mut staged.world, &mut staged.terrain, ResourceKind::IronOre, far.0, far.1);
    staged.world.nodes.last_mut().expect("the node").fill_stock();
    let home = (staged.home_mut().x as i32, staged.home_mut().y as i32);
    // Room for the few daughters a full city needs to spread out, but not for one after the other:
    // five, as the map had at 480 tiles between cities.
    let spots = [(650, 0), (0, 650), (650, 650), (325, 325), (975, 975)];
    room_for_daughters_at(&mut staged.world, staged.terrain.size, home, &spots);

    let mut dry_day: Option<f64> = None;
    let mut planned_at = None;
    let (mut before, mut after) = (Vec::new(), Vec::new());
    // For each plan after it moved on: whether anyone works a mine on the second node, and the
    // most who worked it at once.
    let mut worked: Vec<bool> = Vec::new();
    let mut crew = 0;
    let mut runner = Runner::with(unhurried_walking(&staged.terrain), Scratch::default());
    for _ in 0..SEASON_DAYS {
        // Whatever Iron ore and Iron it has goes out, so it keeps wanting more: its mine is worked.
        // Its archers' Arrows are topped up to its reserve: forged from Iron that never stays, they
        // would be short all season and pull its hands from the mine onto other work.
        let arrows = held(&npc_reserve(&staged.world, staged.city()), Good::Arrows);
        // Its Wood and Stone are topped up to a mine's above what it keeps for its founding party:
        // saving for one, its building waits for them (#1379), and this run is about moving on.
        let kept = crate::npc_founding::kept_from_walls(&staged.world, staged.city());
        let mine_needs = crate::queries::building::build_materials(BuildingKind::Mine);
        let stock = staged.home_mut().stock.get_or_insert_with(Default::default);
        stock.insert(Good::IronOre, 0.0);
        stock.insert(Good::Iron, 0.0);
        if held(stock, Good::Arrows) < arrows {
            stock.insert(Good::Arrows, arrows);
        }
        for good in crate::npc_founding::PARTY_BUILD_GOODS {
            let want = held(&kept, good) + held(&mine_needs, good);
            if held(stock, good) < want {
                stock.insert(good, want);
            }
        }
        for _ in 0..TICKS_PER_GAME_DAY as usize {
            runner.step(&mut staged.world, &staged.terrain);
            let s = &staged;
            let day = s.world.tick as f64 / TICKS_PER_GAME_DAY;
            if dry_day.is_none() && s.world.dry_nodes.iter().any(|d| d.id == ore) {
                dry_day = Some(day);
            }
            let Some(plan) = s.world.city_plans.get(&s.city) else { continue };
            if Some(plan.planned_at) == planned_at || day < SETTLED_FROM_DAY {
                continue;
            }
            planned_at = Some(plan.planned_at);
            let Some(share) = idle_share(s) else { continue };
            match dry_day {
                None => before.push(share),
                Some(d) if day >= d + MOVING_ON_DAYS => {
                    after.push(share);
                    let on_ore2 = |id: &String| {
                        s.world.buildings.iter().any(|b| {
                            &b.id == id
                                && b.kind == BuildingKind::Mine
                                && workplace_node(&s.world, b).is_some_and(|n| n.id == ore2)
                        })
                    };
                    let at = plan
                        .jobs
                        .values()
                        .filter(|j| j.building_id.as_ref().is_some_and(on_ore2))
                        .count();
                    crew = crew.max(at);
                    worked.push(at > 0);
                }
                Some(_) => {}
            }
        }
        assert_eq!(check_all(&staged.world, &staged.terrain), []);
    }

    let world = &staged.world;
    let new_mine = own_workplaces(world, staged.city())
        .into_iter()
        .find(|b| {
            b.kind == BuildingKind::Mine && workplace_node(world, b).is_some_and(|n| n.id == ore2)
        })
        .cloned();
    let dead_gone = !world.buildings.iter().any(|b| b.id == mine.id);
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    eprintln!(
        "vein ran dry on day {dry_day:?}; new mine {:?}, finished {}, crew {crew}, worked in {:.0}% of plans after; dead mine torn \
         down: {dead_gone}; idle before {:.1}% ({} plans), after {:.1}% ({} plans)",
        new_mine.as_ref().map(|m| (m.x, m.y)),
        new_mine.as_ref().is_some_and(|m| m.site.is_none()),
        worked.iter().filter(|w| **w).count() as f64 / worked.len().max(1) as f64 * 100.0,
        mean(&before) * 100.0,
        before.len(),
        mean(&after) * 100.0,
        after.len()
    );
    assert!(dry_day.is_some(), "the vein never ran dry");
    let new_mine = new_mine.expect("a mine on the second node");
    assert!(new_mine.site.is_none(), "the new mine is still a site");
    // It works the new mine through the season after moving on, not only on its last day: a birth
    // can make Wood short for a day and send the crew to the lumber camp, and a city that founds
    // daughters keeps them there for its parties' Wood (T100.8).
    let share = worked.iter().filter(|w| **w).count() as f64 / worked.len().max(1) as f64;
    assert!(share >= MOST_WORKED, "the new mine is worked in {:.0}% of plans", share * 100.0);
    assert!(dead_gone, "the dead mine still stands");
    assert!(!before.is_empty() && !after.is_empty());
    assert!(mean(&after) <= mean(&before) + IDLE_SLACK, "{before:?}\n{after:?}");
}
