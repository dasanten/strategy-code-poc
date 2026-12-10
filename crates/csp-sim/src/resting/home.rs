//! Who is at home and who travels (`CONTEXT.md`: Home routine, Traveller), and with it which cities
//! are left alone and which something came up in.

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap, HashSet};

use csp_shared::world::{
    ArmyOrder, City, CityJobKind, CityPlan, CityRest, CityTrader, GoodsPlace, Resident,
    ResidentOrder, Task, WorldState,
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
use crate::survival::DOWN_TICKS;
use crate::world_index::{building_index, resident_by_id};

/// The city whose reach a resident is in; on the land between their own city and its workplaces,
/// their own (`CONTEXT.md`: Reach).
pub fn where_is<'a>(reaches: &'a Reaches, r: &Resident) -> Option<&'a str> {
    reaches.city_of(r.city_id.as_deref(), r.x, r.y)
}

/// Who is at home (`CONTEXT.md`: Home routine): in the reach of their own city, or crossing the
/// land between it and its workplaces. Whoever was sent out is a traveller on that land already.
pub struct AtHome<'w> {
    world: &'w WorldState,
    reaches: &'w Reaches,
    /// Worked out once somebody on that land asks for it.
    under_way: OnceCell<HashSet<String>>,
}

impl<'w> AtHome<'w> {
    pub fn new(world: &'w WorldState, reaches: &'w Reaches) -> Self {
        AtHome { world, reaches, under_way: OnceCell::new() }
    }

    fn under_way(&self) -> &HashSet<String> {
        self.under_way.get_or_init(|| under_way(self.world, self.reaches))
    }

    /// The city a resident is at home in. None for a traveller.
    pub fn city(&self, r: &Resident) -> Option<&'w str> {
        let city = where_is(self.reaches, r).filter(|c| Some(*c) == r.city_id.as_deref())?;
        (!self.crosses_away(r)).then_some(city)
    }

    /// Whether the resident is out on nobody's reach and not on their way between their city and a
    /// workplace: sent out, coming home to a city that rests without them, or Down there.
    fn crosses_away(&self, r: &Resident) -> bool {
        if self.reaches.city_at(r.x as i32, r.y as i32).is_some() {
            return false;
        }
        let rests = || {
            let rest = r.city_id.as_ref().and_then(|c| self.world.city_rests.get(c));
            matches!(rest, Some(CityRest::Resting(rest)) if !rest.day.stood.contains_key(&r.id))
        };
        is_down(r.down_until)
            || rests()
            || set_to_leave(self.world, self.reaches, r)
            || self.under_way().contains(&r.id)
    }

    /// The horses and carriages that travel over that land with whoever was sent out.
    pub fn taken_along(&self) -> HashSet<&'w str> {
        let mut out = HashSet::new();
        for r in awake::residents(self.world) {
            if (r.riding.is_none() && r.aboard.is_none()) || self.city(r).is_some() {
                continue;
            }
            out.extend(r.riding.as_deref());
            let k = self.world.carriages.iter().find(|k| Some(&k.id) == r.aboard.as_ref());
            out.extend(
                k.into_iter()
                    .flat_map(|k| k.horse_id.as_deref().into_iter().chain([k.id.as_str()])),
            );
        }
        out
    }
}

/// The Down somebody is on the way to: an NPC city's revivers, and whoever is told to Feed one.
fn gone_for(world: &WorldState) -> HashSet<&str> {
    let revives = |j: &'_ &csp_shared::world::CityJob| j.kind == CityJobKind::Revive;
    let jobs = world.city_plans.values().flat_map(|p| p.jobs.values()).filter(revives);
    let mut out: HashSet<&str> = jobs.filter_map(|j| j.target_id.as_deref()).collect();
    out.extend(awake::residents(world).filter_map(|r| match &r.order {
        Some(ResidentOrder::Feed(o)) => Some(o.target_id.as_str()),
        _ => None,
    }));
    out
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

/// What somebody under way and still at home is about to go for, for a run that reports it.
fn errand_of(world: &WorldState, r: &Resident) -> &'static str {
    let plan = r.city_id.as_ref().and_then(|c| world.city_plans.get(c));
    let Some(plan) = plan else { return "one of its own away on business" };
    let job = plan.jobs.get(&r.id).map(|j| j.kind);
    let trades = |t: &CityTrader| t.resident_id == r.id || t.escort_ids.contains(&r.id);
    match job {
        Some(CityJobKind::Found) => "founders about to go",
        Some(CityJobKind::Scout) => "a scout at home",
        Some(CityJobKind::Trade) => "a trader at home",
        _ if plan.traders.iter().flatten().any(trades) => "a trader or their escort at home",
        _ if plan.scouts.iter().any(|s| s.contains_key(&r.id)) => "a scout at home",
        _ if sent_out(plan).contains(&r.id) => "soldiers about to go",
        _ => "one of its own away on business",
    }
}

/// What somebody set to leave is about to go for, for a run that reports it.
fn away_to(r: &Resident) -> &'static str {
    match &r.order {
        Some(ResidentOrder::Gather(_) | ResidentOrder::WorkAt(_)) => "work out of reach",
        Some(ResidentOrder::Haul(_)) => "a haul out of reach",
        Some(ResidentOrder::Build(_) | ResidentOrder::Repair(_)) => "building out of reach",
        Some(ResidentOrder::RoadLine(_)) => "a road out of reach",
        Some(ResidentOrder::WalkTo(_)) => "a walk out of reach",
        _ => "one of its own about to leave",
    }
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

/// The cities awake, each with what keeps it from being left alone, or nothing (`CONTEXT.md`:
/// Awake): left alone, nobody watches or attacks it, no alarm runs, nobody in its reach is Down, nor
/// anybody on the way to one of its people Down elsewhere, and no traveller is in its reach, nor
/// anyone set to leave it. Whoever was sent out and has left the reach keeps nothing awake.
pub fn kept_up(
    world: &WorldState,
    reaches: &Reaches,
    watched: &BTreeSet<String>,
) -> HashMap<String, Option<&'static str>> {
    let by = |c: &City| match c {
        _ if watched.contains(&c.id) => Some("watched"),
        _ if under_attack(world, c) => Some("under attack"),
        _ if at_war(world, c) => Some("its soldiers are out to fight"),
        _ => None,
    };
    let mut kept: HashMap<String, Option<&'static str>> =
        awake::cities(world).map(|c| (c.id.clone(), by(c))).collect();
    let home = AtHome::new(world, reaches);
    let gone_for = OnceCell::new();
    for r in awake::residents(world) {
        if is_down(r.down_until) && !in_own_reach(reaches, r, (r.x, r.y)) {
            let own = r.city_id.as_ref().and_then(|c| kept.get_mut(c));
            if let Some(kept @ None) = own {
                let gone_for = gone_for.get_or_init(|| self::gone_for(world));
                *kept =
                    gone_for.contains(r.id.as_str()).then_some("somebody on the way to one Down");
            }
            continue;
        }
        let Some(city) = where_is(reaches, r) else { continue };
        let Some(kept @ None) = kept.get_mut(city) else { continue };
        if home.crosses_away(r) {
            continue;
        }
        *kept = match r {
            _ if r.city_id.as_deref() != Some(city) => Some("a visitor"),
            _ if vessel_aboard(world, r).is_some() => Some("somebody aboard"),
            _ if home.under_way().contains(&r.id) => Some(errand_of(world, r)),
            _ if is_down(r.down_until) => Some("somebody Down"),
            _ if in_arms(r) => Some("somebody in arms"),
            _ if set_to_leave(world, reaches, r) => Some(away_to(r)),
            _ => None,
        };
    }
    kept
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

/// The turn up to which a city was played in full, as its measured day has it: when the day being
/// measured began, or the kept one ended.
fn measured_till(rest: &CityRest) -> u64 {
    match rest {
        CityRest::Measuring(m) => m.since,
        CityRest::Measured(day) => day.to,
        CityRest::Resting(rest) => rest.day.to,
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
/// land), one of the routine gone, dead or sent out, one of its people gone Down elsewhere since,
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
    let comes = super::visits::Comes::new(world, reaches);
    for r in awake::residents(world) {
        // One of its people gone Down out there: the city, played in full for a day, may send
        // somebody.
        if let Some(until) = r.down_until {
            let home = r.city_id.as_ref().and_then(|c| world.city_rests.get_key_value(c));
            if let Some((id, rest)) = home {
                if until - DOWN_TICKS > measured_till(rest) as f64 {
                    changed.insert(id);
                }
            }
        }
        let in_reach = reaches.city_at(r.x as i32, r.y as i32).is_some();
        let city = where_is(reaches, r);
        let rest = city.and_then(|c| world.city_rests.get(c));
        let of_routine = rest.is_some_and(|rest| of_routine(rest, &r.id));
        if !in_reach && !of_routine {
            visited.extend(comes.to(r));
            continue;
        }
        let (Some(city), Some(rest)) = (city, rest) else { continue };
        let own = r.city_id.as_deref() == Some(city);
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
            || world.cities.iter().find(|c| c.id == id).is_none_or(|c| under_attack(world, c));
        others.then_some(Why::Changed)
    };
    let rests = world.city_rests.iter();
    rests.filter_map(|(id, rest)| Some((id.clone(), why(id, rest)?))).collect()
}
