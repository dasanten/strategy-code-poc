//! A mother at rest when her founding party becomes her daughter's (bug #1830).

use super::town::full_town_laid_out;
use super::*;
use crate::npc_defence::npc_soldiers_stand_down;
use crate::queries::residents::is_armed;
use crate::resting::changes::rest_all;
use crate::resting::days::rest_of;
use crate::sight::InvariantViolation;

/// How many of the town's people are armed.
fn soldiers(t: &Town) -> usize {
    let hers = |r: &&csp_shared::world::Resident| r.city_id.as_deref() == Some(&t.city);
    t.world.residents.iter().filter(hers).filter(|r| is_armed(r)).count()
}

/// What `npc-soldiers-stand-down` finds after a tick.
fn too_many(t: &Town, runner: &Runner) -> Vec<InvariantViolation> {
    npc_soldiers_stand_down(&t.world, Some(&runner.scratch.soldiers_kept))
}

/// The town of the bug's layout, four of her sixteen adults soldiers, at rest while a party of six
/// stands far out at the town hall it just finished.
fn resting_with_her_party_at_its_hall() -> (Town, String) {
    let mut t = full_town_laid_out(1300, 16.0);
    t.plan_city();
    let home = t.home();
    for (i, r) in t.world.residents.iter_mut().enumerate().take(16) {
        assert_eq!(r.city_id.as_deref(), Some(t.city.as_str()));
        (r.x, r.y, r.order, r.script) = (home.x + 3.0, home.y + 3.0, None, None);
        r.carried.insert(Good::Food, 8.0);
        if i < 4 {
            r.carried.insert(Good::Spear, 1.0);
        }
    }
    let site = t.site().expect("a site");
    let (_, daughter) = hall_and_city(&mut t.world, site.x, site.y);
    let party: Vec<String> = t.world.residents[10..16].iter().map(|r| r.id.clone()).collect();
    for r in &mut t.world.residents[10..16] {
        (r.x, r.y) = (site.x, site.y);
    }
    let now = t.world.tick as f64;
    let plan = t.plan_mut();
    plan.founding_site = Some(site);
    plan.full_since = Some(now);
    for id in party {
        plan.jobs.insert(id, found_job());
    }
    rest_all(&mut t.world, t.terrain.size);
    // Only the mother rests.
    t.world.city_rests.retain(|id, _| *id == t.city);
    t.world.rest_changes += 1;
    assert_eq!(soldiers(&t), 4);
    (t, daughter)
}

#[test]
fn wakes_and_stands_down_the_soldiers_the_town_she_is_now_does_not_keep() {
    let (mut t, daughter) = resting_with_her_party_at_its_hall();
    let mut runner = Runner::new(&t.terrain);
    let kept = npc_soldier_target(10.0);
    assert_eq!(kept, 3.0);
    for tick in 0..DAY as usize {
        runner.step(&mut t.world, &t.terrain);
        assert!(city_residents(&t.world, &daughter).len() >= 6, "not the daughter's");
        assert!(tick > 0 || rest_of(&t.world, &t.city).is_none(), "nothing woke her");
        assert_eq!(too_many(&t, &runner), [], "{tick} ticks on");
    }
    assert!(soldiers(&t) as f64 <= kept);
}

/// The same played out from a town full for the first time, whose party sets out while she rests.
#[test]
#[ignore = "20 s alone; see #1132"]
fn stands_her_extra_soldiers_down_once_her_party_is_gone() {
    let mut t = full_town_laid_out(1300, 11.0);
    let home = t.home();
    node(&mut t.world, &mut t.terrain, ResourceKind::Forest, home.x + 40.0, home.y);
    node(&mut t.world, &mut t.terrain, ResourceKind::Stone, home.x, home.y + 60.0);
    let mut runner = Runner::new(&t.terrain);
    let (mut rested, mut since) = (false, 0.0);
    while since < 2.0 * DAY {
        let resting = rest_of(&t.world, &t.city).is_some();
        let party = !t.world.city_plans.is_empty() && !t.party().is_empty();
        runner.step(&mut t.world, &t.terrain);
        assert!((t.world.tick as f64) < 40.0 * DAY, "no daughter");
        let founded = t.world.cities.len() > 1;
        rested |= resting && party;
        since += f64::from(u8::from(founded));
        assert_eq!(too_many(&t, &runner), [], "tick {}", t.world.tick);
        if t.world.tick.is_multiple_of(DAY as u64) {
            assert_eq!(runner.check(&t.world, &t.terrain), [], "tick {}", t.world.tick);
        }
    }
    assert!(rested, "she never rested with her party out");
}
