//! Who is at home and who travels (`CONTEXT.md`: Home routine, Traveller), and with it which cities
//! are left alone and which something came up in.

use std::collections::{BTreeSet, HashMap, HashSet};

use csp_shared::world::{
    ArmyOrder, City, CityJobKind, CityPlan, CityRest, GoodsPlace, Resident, ResidentOrder, Task,
    WorldState,
};

use super::Why;
use crate::alarms::under_attack;
use crate::awake;
use crate::caravans::caravan_crew;
use crate::queries::reach::Reaches;
use crate::queries::residents::is_down;
use crate::queries::trade_org::punishers;
use crate::queries::vessels::vessel_aboard;
use crate::running::{By, RunningOrder, To};
use crate::world_index::{building_index, resident_by_id};

/// The city whose reach a resident is in; on the land between their own city and its workplaces,
/// their own (`CONTEXT.md`: Reach).
pub fn where_is<'a>(reaches: &'a Reaches, r: &Resident) -> Option<&'a str> {
    reaches.city_of(r.city_id.as_deref(), r.x, r.y)
}

/// The city of a resident who is at home: in the reach of their own city (`CONTEXT.md`: Home
/// routine). None for a traveller, wherever they are.
pub fn at_home<'a>(reaches: &'a Reaches, r: &Resident) -> Option<&'a str> {
    where_is(reaches, r).filter(|c| Some(*c) == r.city_id.as_deref())
}

/// Whether a tile is in the reach of the resident's own city. The land between the city and its
/// workplaces is not: whoever crosses it is at home, but not who has something to do on it.
fn in_own_reach(reaches: &Reaches, r: &Resident, at: (f64, f64)) -> bool {
    let home = r.city_id.as_deref();
    home.is_some() && reaches.city_at(at.0 as i32, at.1 as i32) == home
}

/// Those who travel by what they belong to, wherever they stand: those on somebody's business
/// (`on_business`) and whom an NPC city sent out.
pub fn under_way(world: &WorldState, reaches: &Reaches) -> HashSet<String> {
    let mut out = on_business(world, reaches);
    for plan in world.city_plans.values() {
        out.extend(sent_out(plan));
    }
    out
}

/// The crews of caravans and wandering traders, whoever the Trade Organization sent out, drifters,
/// the hired out, the crews of vessels and armies under way.
pub fn on_business(world: &WorldState, reaches: &Reaches) -> HashSet<String> {
    let mut out = caravan_crew(world);
    out.extend(punishers(world));
    out.extend(world.drifters.iter().map(|d| d.resident_id.clone()));
    let hired = world.contracts.iter().filter(|c| c.started_at.is_some());
    out.extend(hired.flat_map(|c| c.resident_ids.iter().cloned()));
    for v in &world.vessels {
        out.extend(v.rower_id.iter().chain(&v.crew_ids).cloned());
    }
    for a in &world.armies {
        for id in &a.member_ids {
            let stays = match &a.order {
                None => true,
                Some(ArmyOrder::Guard { at, .. } | ArmyOrder::WalkTo { target: at, .. }) => {
                    resident_by_id(world, id)
                        .is_some_and(|r| in_own_reach(reaches, r, (at.x, at.y)))
                }
                Some(ArmyOrder::Attack { .. } | ArmyOrder::Follow { .. }) => false,
            };
            if !stays {
                out.insert(id.clone());
            }
        }
    }
    out
}

/// The resting cities one of whose people at rest was picked to go away: by the Trade Organization
/// for a caravan or its army, by a hirer, with their army.
pub fn sent_away(world: &WorldState, reaches: &Reaches) -> BTreeSet<String> {
    if world.city_rests.is_empty() {
        return BTreeSet::new();
    }
    let away = on_business(world, reaches);
    let picked = away.iter().filter_map(|id| resident_by_id(world, id)).filter_map(|r| {
        let city = r.city_id.as_ref()?;
        match world.city_rests.get(city)? {
            CityRest::Resting(rest) => rest.day.stood.contains_key(&r.id).then(|| city.clone()),
            CityRest::Measuring(_) | CityRest::Measured(_) => None,
        }
    });
    picked.collect()
}

/// Whom an NPC city's plan has out or about to set out: scouts, traders and their escorts, a
/// founding party, soldiers after a thief, out to take a node or on a march.
fn sent_out(plan: &CityPlan) -> Vec<String> {
    let leaves = |kind: CityJobKind| match kind {
        CityJobKind::Trade | CityJobKind::Found | CityJobKind::Scout => true,
        CityJobKind::Soldier
        | CityJobKind::Teach
        | CityJobKind::Train
        | CityJobKind::Farm
        | CityJobKind::Work
        | CityJobKind::Build
        | CityJobKind::Road
        | CityJobKind::Revive
        | CityJobKind::Feed
        | CityJobKind::Idle => false,
    };
    let jobs = plan.jobs.iter().filter(|(_, j)| leaves(j.kind));
    let mut out: Vec<String> = jobs.map(|(id, _)| id.clone()).collect();
    out.extend(plan.scouts.iter().flat_map(|s| s.keys().cloned()));
    for t in plan.traders.iter().flatten() {
        out.push(t.resident_id.clone());
        out.extend(t.escort_ids.iter().cloned());
    }
    out.extend(plan.hunts.iter().flatten().map(|h| h.resident_id.clone()));
    out.extend(plan.taking.iter().flat_map(|t| t.soldier_ids.iter().cloned()));
    out.extend(plan.march.iter().flat_map(|m| m.resident_ids.iter().cloned()));
    out
}

/// Whether the resident's order takes them out of their own city's reach, or onto the water.
pub fn set_to_leave(world: &WorldState, reaches: &Reaches, r: &Resident) -> bool {
    let Some(order) = &r.order else { return false };
    let home = |at: (f64, f64)| in_own_reach(reaches, r, at);
    // A route's other end and a line's last tile, which the way it goes now does not show.
    if let ResidentOrder::Haul(o) = order {
        if o.to_army.is_some() || !home((o.from.x, o.from.y)) || !home((o.to.x, o.to.y)) {
            return true;
        }
    }
    if let ResidentOrder::RoadLine(line) | ResidentOrder::WallLine(line) = order {
        if line.tiles.iter().any(|&t| !home(t)) {
            return true;
        }
    }
    if matches!(order, ResidentOrder::Build(o) if !home((o.at.x, o.at.y))) {
        return true;
    }
    let Some(going) = order.going() else { return false };
    if matches!(going.by, By::Oars(_) | By::Sails(_)) || going.after.is_some() {
        return true;
    }
    match going.to {
        To::At(at) => !home(at),
        To::Place(GoodsPlace::Storage { storage_id }) => building_index(world, storage_id)
            .is_some_and(|i| reaches.city_of_building(world, i) != r.city_id.as_deref()),
        To::Place(GoodsPlace::Carriage { carriage_id }) => {
            let k = world.carriages.iter().find(|k| k.id == *carriage_id);
            k.is_some_and(|k| !home((k.x, k.y)))
        }
        To::Place(GoodsPlace::Vessel { vessel_id }) => {
            let v = world.vessels.iter().find(|v| v.id == *vessel_id);
            v.is_some_and(|v| !home((v.x, v.y)))
        }
        // A foe is a fight (`in_arms`), and a line's walk to its next tile is asked above.
        To::Foe(_) | To::Nowhere => false,
        // A siege machine is pushed to a war.
        To::Machine(_) => true,
    }
}

/// Whether a resident fights or answers an alarm: they strike of their own accord or back, or run
/// their Alarm script.
fn in_arms(r: &Resident) -> bool {
    let strikes =
        |o: &ResidentOrder| matches!(o, ResidentOrder::Attack(_)) || o.ties().strikes.is_some();
    r.order.as_ref().is_some_and(strikes)
        || r.script.as_ref().is_some_and(|s| s.task == Some(Task::Alarm))
}

/// Whether an NPC city has soldiers out to fight: after a thief, to take a node or marching on a
/// city. It leads them tick by tick.
fn at_war(world: &WorldState, c: &City) -> bool {
    let fights = |p: &CityPlan| {
        p.hunts.as_ref().is_some_and(|h| !h.is_empty()) || p.taking.is_some() || p.march.is_some()
    };
    world.city_plans.get(&c.id).is_some_and(fights)
}

/// The cities left alone now (`CONTEXT.md`: Awake): nobody watches or attacks them, no alarm runs,
/// nobody at home is Down, and no traveller is in their reach, nor anyone set to leave it.
pub fn left_alone(
    world: &WorldState,
    reaches: &Reaches,
    watched: &BTreeSet<String>,
) -> HashSet<String> {
    let quiet = |c: &City| !watched.contains(&c.id) && !under_attack(world, c) && !at_war(world, c);
    let mut calm: HashSet<String> =
        awake::cities(world).filter(|c| quiet(c)).map(|c| c.id.clone()).collect();
    let under_way = under_way(world, reaches);
    for r in awake::residents(world) {
        let Some(city) = where_is(reaches, r) else { continue };
        if !calm.contains(city) {
            continue;
        }
        let stays = r.city_id.as_deref() == Some(city)
            && !under_way.contains(&r.id)
            && vessel_aboard(world, r).is_none()
            && !is_down(r.down_until)
            && !in_arms(r)
            && !set_to_leave(world, reaches, r);
        if !stays {
            calm.remove(city);
        }
    }
    calm
}

/// Whether the resident, awake, is of the home routine the city is measured by. In a resting city
/// nobody of it is awake.
fn of_routine(rest: &CityRest, id: &str) -> bool {
    match rest {
        CityRest::Measuring(m) => m.start.residents.contains_key(id),
        CityRest::Measured(day) => day.stood.contains_key(id),
        CityRest::Resting(_) => false,
    }
}

/// How many of the home routine the city is measured by are awake.
fn routine_len(rest: &CityRest) -> usize {
    match rest {
        CityRest::Measuring(m) => m.start.residents.len(),
        CityRest::Measured(day) => day.stood.len(),
        CityRest::Resting(_) => 0,
    }
}

/// The cities resting, measuring or measured that something came up in (`CONTEXT.md`: Waking), and
/// why. A visitor leaves a measured day true. Someone come to live there (born, or home from the
/// land), one of the routine gone, dead or sent out, one of a resting city's people Down elsewhere,
/// and an attack do not; nor does anything of it a day being measured.
/// Goes through those awake; a resting city nobody is in or near is asked nothing.
pub fn stirred(world: &WorldState, reaches: &Reaches) -> Vec<(String, Why)> {
    if world.city_rests.is_empty() {
        return Vec::new();
    }
    let business = on_business(world, reaches);
    let mut at_home: HashMap<&str, usize> = HashMap::new();
    let mut changed: HashSet<&str> = HashSet::new();
    let mut visited: HashSet<&str> = HashSet::new();
    // Sent out while their city rested: from here on they are played.
    for r in business.iter().filter(|id| awake::rests(world, id)) {
        changed.extend(resident_by_id(world, r).and_then(|r| r.city_id.as_deref()));
    }
    for r in awake::residents(world) {
        // One of its people Down out there: somebody has to go for them.
        if is_down(r.down_until) {
            let home = r.city_id.as_ref().and_then(|c| world.city_rests.get_key_value(c));
            if let Some((id, CityRest::Resting(_))) = home {
                changed.insert(id);
            }
        }
        let Some(city) = where_is(reaches, r) else {
            visited.extend(super::visits::comes_to(reaches, r));
            continue;
        };
        let Some(rest) = world.city_rests.get(city) else { continue };
        let own = r.city_id.as_deref() == Some(city);
        let of_routine = of_routine(rest, &r.id);
        if of_routine {
            *at_home.entry(city).or_default() += 1;
        }
        match rest {
            CityRest::Resting(_) => _ = visited.insert(city),
            CityRest::Measuring(_) if !of_routine || in_arms(r) => _ = changed.insert(city),
            CityRest::Measured(_) if own && !of_routine && !business.contains(&r.id) => {
                changed.insert(city);
            }
            CityRest::Measuring(_) | CityRest::Measured(_) => (),
        }
    }
    let besieged = super::visits::besieged(world);
    let why = |id: &str, rest: &CityRest| {
        if changed.contains(id) || besieged.contains(id) {
            return Some(Why::Changed);
        }
        if matches!(rest, CityRest::Resting(_)) {
            // Nobody can have done anything to it without being near it.
            return visited.contains(id).then_some(Why::Traveller);
        }
        let others = at_home.get(id).copied().unwrap_or(0) != routine_len(rest)
            || crate::world_index::city_index(world, id)
                .is_none_or(|i| under_attack(world, &world.cities[i]));
        others.then_some(Why::Changed)
    };
    let rests = world.city_rests.iter();
    rests.filter_map(|(id, rest)| Some((id.clone(), why(id, rest)?))).collect()
}
