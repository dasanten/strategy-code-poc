//! A full town calls its scouts home for its founding party (`CONTEXT.md`: Founding, Scout;
//! Daniel, 2026-12-11, #1843).

use std::collections::HashSet;

use csp_shared::world::Task;

use super::town::full_town_laid_out;
use super::*;
use crate::npc_founding::{called_home, waits_for_hands};
use crate::npc_scouts::{npc_scouts_sound, sector_of, send_scout};

/// How far off the site lies: what the six at home can't carry the Food for, on top of a town
/// hall's materials (at `NPC_CITY_MIN_DISTANCE` they can).
const FAR_SITE: f64 = 640.0;

/// How far out the scouts are, as the town of the issue had them.
const OUT: f64 = 370.0;

/// How long the way home takes them, in game days, and a little more. Exploring on, none comes near
/// enough to home in that time to go with a party.
const HOME_DAYS: f64 = 1.3;

/// The town of the issue's layout, full and with its site picked: sixteen adults, of them four
/// soldiers, four farmers, six at home and two scouts far out.
fn with_its_scouts_out() -> (Town, Vec<usize>) {
    let mut t = full_town_laid_out(1300, 16.0);
    // Its Academy up, else its spare hands build it rather than scout (`docs/context/research.md`).
    crate::npc_research::give_academy(&mut t.world, &t.terrain, &t.city.clone());
    let people = hands(&t);
    for &i in &people[..npc_soldier_target(people.len() as f64) as usize] {
        t.world.residents[i].carried.insert(Good::Spear, 1.0);
    }
    t.plan_city();
    let scouts: Vec<usize> = (0..t.world.residents.len())
        .filter(|&i| {
            let job = t.plan().jobs.get(&t.world.residents[i].id);
            job.is_some_and(|j| j.kind == CityJobKind::Scout)
        })
        .collect();
    assert_eq!(scouts.len(), 2);
    let home = t.home();
    for (n, &i) in scouts.iter().enumerate() {
        let city = t.city.clone();
        send_scout(&mut t.world, &city, i);
        let r = &mut t.world.residents[i];
        (r.x, r.y) = if n == 0 { (home.x + OUT, home.y) } else { (home.x, home.y + OUT) };
        r.order = None;
        // Out already, with enough Food not to turn back for more.
        r.script.as_mut().expect("exploring").memory.insert("out".into(), json!(true));
        r.carried.insert(Good::Food, 20.0);
    }
    let now = t.world.tick as f64;
    let plan = t.plan_mut();
    plan.full_since = Some(now - NPC_FULL_DAYS * DAY);
    plan.founding_site = Some(Tile { x: home.x + FAR_SITE, y: home.y });
    (t, scouts)
}

/// How many the town's plan has at scouting.
fn scouting(w: &WorldState, city: &str) -> usize {
    w.city_plans[city].jobs.values().filter(|j| j.kind == CityJobKind::Scout).count()
}

fn party_out(w: &WorldState, city: &str) -> bool {
    !founding_party(w.city_plans.get(city)).is_empty()
}

#[test]
fn a_full_town_calls_its_scouts_home_and_its_party_sets_out() {
    let (mut t, scouts) = with_its_scouts_out();
    let (city, size) = (t.city.clone(), t.terrain.size);
    let saw = sector_of(size, t.world.residents[scouts[0]].x as i32, t.home().y as i32);
    // From its first pass on it sends none, until the party goes.
    let mut runner = Runner::new(&t.terrain);
    let (mut sent, mut passes) = (0, HashSet::new());
    for _ in 0..(HOME_DAYS * DAY) as usize {
        runner.step(&mut t.world, &t.terrain);
        if party_out(&t.world, &city) {
            break;
        }
        // The plan of the staging is not one of its passes.
        if t.plan().planned_at > 0.0 {
            passes.insert(t.plan().planned_at as u64);
            sent = sent.max(scouting(&t.world, &city));
        }
    }
    assert!(party_out(&t.world, &city), "no party after {HOME_DAYS} days");
    assert_eq!(sent, 0, "scouts sent while the party waited");
    assert!(passes.len() > 5, "it waited for them: {passes:?}");
    let party = t.party();
    assert!(scouts.iter().any(|&i| party.contains(&t.world.residents[i].id)), "no scout in it");
    // What they saw out there is the city's once they are back at the storage for their load.
    for _ in 0..(2.0 * DAY) as usize {
        if t.plan().scouts.is_none() {
            break;
        }
        runner.step(&mut t.world, &t.terrain);
    }
    assert_eq!(runner.check(&t.world, &t.terrain), []);
    let known = &t.city().scouted.as_ref().expect("what its scouts saw").sectors;
    assert!(known.contains(&saw), "{saw} not in {known:?}");
}

#[test]
fn it_scouts_again_once_its_party_has_gone() {
    let (mut t, _) = with_its_scouts_out();
    let size = t.terrain.size;
    t.plan_city();
    assert!(t.party().is_empty());
    assert_eq!(scouting(&t.world, &t.city), 0);
    // A hand free at home, and the party gone.
    let idle = hands(&t).into_iter().find(|&i| {
        t.plan().jobs.get(&t.world.residents[i].id).is_some_and(|j| j.kind == CityJobKind::Idle)
    });
    let id = t.world.residents[idle.expect("one idle")].id.clone();
    t.plan_mut().jobs.insert(id, found_job());
    assert!(!waits_for_hands(&t.world, t.city(), size));
    t.plan_city();
    assert!(scouting(&t.world, &t.city) > 0);
}

#[test]
fn it_goes_on_scouting_before_it_has_a_site_and_while_it_lacks_the_partys_materials() {
    let (mut t, _) = with_its_scouts_out();
    let size = t.terrain.size;
    let site = t.plan_mut().founding_site.take();
    assert!(!waits_for_hands(&t.world, t.city(), size), "no site to send a party to");
    t.plan_mut().founding_site = site;
    // Its reserve of Stone and no more: it gathers the party's again.
    let reserve = held(&npc_reserve(&t.world, t.city()), Good::Stone);
    t.home_stock().insert(Good::Stone, reserve);
    assert!(!waits_for_hands(&t.world, t.city(), size), "it lacks the party's Stone");
    t.plan_city();
    assert_eq!(scouting(&t.world, &t.city), 2);
}

#[test]
fn a_scout_not_back_yet_is_called_home_from_the_road_crew_but_one_at_home_is_not() {
    let (t, scouts) = with_its_scouts_out();
    let home = t.home();
    let at_home = *hands(&t).iter().find(|i| !scouts.contains(i)).expect("one at home");
    let who = [scouts[0], scouts[1], at_home];
    let id = |i: usize| t.world.residents[i].id.clone();
    let mut jobs = crate::npc_behaviour::Jobs::new();
    jobs.insert(id(scouts[0]), job_of(CityJobKind::Road, None));
    jobs.insert(id(scouts[1]), job_of(CityJobKind::Idle, None));
    jobs.insert(id(at_home), job_of(CityJobKind::Road, None));
    super::super::call_home(&t.world, t.city(), &who, &mut jobs, &home, t.terrain.size);
    assert!(called_home(&jobs[&id(scouts[0])]));
    assert!(called_home(&jobs[&id(scouts[1])]));
    assert_eq!(jobs[&id(at_home)], job_of(CityJobKind::Road, None));
}

#[test]
fn a_scout_called_home_may_name_its_citys_storage_but_nobody_works_there() {
    let (mut t, scouts) = with_its_scouts_out();
    let id = t.world.residents[scouts[0]].id.clone();
    let city = t.city.clone();
    let storage = t
        .world
        .buildings
        .iter()
        .find(|b| b.kind == BuildingKind::Storage && b.city_id.as_ref() == Some(&city))
        .expect("a storage")
        .id
        .clone();
    let hall = t.city().town_hall_id.clone();
    for home in [&storage, &hall] {
        t.plan_mut().jobs.insert(id.clone(), job_of(CityJobKind::Idle, Some(home)));
        assert_eq!(crate::npc_plan::city_plans_sound(&t.world), []);
    }
    t.plan_mut().jobs.insert(id.clone(), job_of(CityJobKind::Work, Some(&storage)));
    assert_eq!(crate::npc_plan::city_plans_sound(&t.world).len(), 1);
    // Nor is it home while it is a site.
    t.plan_mut().jobs.insert(id, job_of(CityJobKind::Idle, Some(&storage)));
    let b = t.world.buildings.iter_mut().find(|b| b.id == storage).expect("the storage");
    b.site = Some(csp_shared::world::ConstructionSite { delivered: Default::default(), work: 0.0 });
    assert_eq!(crate::npc_plan::city_plans_sound(&t.world).len(), 1);
}

#[test]
fn a_scout_sent_or_still_exploring_while_hands_are_called_home_breaks_the_invariants() {
    let (mut t, scouts) = with_its_scouts_out();
    let id = |t: &Town, n: usize| t.world.residents[scouts[n]].id.clone();
    let (called, other) = (id(&t, 0), id(&t, 1));
    let (home, tick) = (t.home().id, t.world.tick as f64);
    for &i in &scouts {
        t.world.residents[i].script = None;
    }
    let plan = t.plan_mut();
    plan.planned_at = tick;
    plan.jobs.insert(called, job_of(CityJobKind::Idle, Some(&home)));
    plan.jobs.insert(other.clone(), job_of(CityJobKind::Idle, Some(&home)));
    assert_eq!(npc_scouts_sound(&t.world, &t.terrain), []);
    assert_eq!(crate::npc_plan::npc_called_home_sound(&t.world), []);
    t.world.residents[scouts[0]].script =
        Some(crate::npc_behaviour::default_script(Task::Explore, json!({})));
    assert_eq!(crate::npc_plan::npc_called_home_sound(&t.world).len(), 1);
    t.plan_mut().jobs.insert(other, job_of(CityJobKind::Scout, None));
    assert_eq!(npc_scouts_sound(&t.world, &t.terrain).len(), 1);
}

#[test]
fn a_town_resting_as_its_scouts_come_home_wakes_and_sends_its_party() {
    let (mut t, scouts) = with_its_scouts_out();
    t.plan_city();
    assert!(t.party().is_empty());
    let home = t.home();
    // Nearly back, with no more on them than their own Food; the others at home, with nothing to do.
    for i in 0..t.world.residents.len() {
        let out = scouts.contains(&i);
        let r = &mut t.world.residents[i];
        (r.script, r.order) = (None, None);
        (r.x, r.y) = (home.x + if out { 60.0 } else { 1.0 }, home.y + 1.0);
        r.carried.insert(Good::Food, 2.0);
    }
    // Between two planning passes.
    t.world.tick = 4;
    let mut runner = Runner::new(&t.terrain);
    assert_eq!(
        crate::resting::rest_left_alone(&mut t.world, &t.terrain, &mut runner.scratch),
        1,
        "it rests"
    );
    for _ in 0..(0.5 * DAY) as usize {
        runner.step(&mut t.world, &t.terrain);
        if party_out(&t.world, &t.city) {
            break;
        }
    }
    assert!(
        party_out(&t.world, &t.city),
        "it rests on: {}",
        crate::awake::rests(&t.world, &t.city)
    );
}
