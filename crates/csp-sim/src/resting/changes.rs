//! What changes a city, and so wakes it (`CONTEXT.md`: Waking): the orders, by kind
//! ([`changes_of`]), the edited scripts ([`script_edited`]), the admin's directives
//! ([`directive`]), creative actions ([`changed`]), the pay of mercenaries ([`weeks_paid`]) and a
//! child of a pair of which one is out in the land ([`child_on_the_way`]), a topic its realm comes to
//! know ([`topic_known`]). Whom a rule of the tick
//! sends away, whoever they are, `home::sent_away` finds.
//!
//! `invariants::rests_untouched` finds a change that is missing here: what of a resting city only
//! its days may change is compared across each tick the invariants are checked in.
//!
//! A city is woken **before** the change is made, so the change finds its goods as they are now
//! and the rest of the tick plays it: an order takes effect as soon as it does in a city awake. A
//! change counts for a day being measured too: that day is no longer like the next.
//!
//! Only what is changed there wakes a city. A trader sent to sell in it changes nothing in it
//! until they come, and their coming wakes it (`Why::Traveller`).

use std::collections::BTreeSet;

use csp_shared::world::{CityRest, OrderRequest, Resident, Task, Topic, WorldState};
use serde_json::Value;

use super::{wake, Why};
use crate::order_sender::{realm_of, OrderSender};
use crate::pairing::{can_start_carrying, BirthAction};
use crate::queries::contract::week_due;
use crate::queries::standing::TRADE_ORG;
use crate::queries::trade_org::trade_org_hq;
use crate::queries::vessels::{docked_at, vessel_by_id};
use crate::tick::Scratch;
use crate::world_index::{building_by_id, city_index, horse_by_id, resident_by_id};

/// What an order of a kind changes the moment it is applied.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Changes {
    /// What these fields name, by id or as a list of ids: the cities of it wake ([`cities_of`]).
    Named(&'static [&'static str]),
    /// Anything of the sender's realm: all its cities wake.
    Realm,
    /// No city's routine, and why.
    Nothing(&'static str),
}

use Changes::{Named, Nothing, Realm};

/// Whom an order is given to.
const ONE: Changes = Named(&["residentId"]);
const A_NAME: Changes = Nothing("a name");
const WHO_IS_FRIENDS: Changes = Nothing("who is whose friend; whoever comes by wakes the city");
const HELD_ONLY: Changes = Nothing("nobody sends it: a resident only holds it");

/// What an order of this kind changes; `None` for a kind that has not said (a test fails on it).
pub fn changes_of(kind: &str) -> Option<Changes> {
    Some(match kind {
        // To a resident, about themself: where they go, what they work, carry, wear or run.
        "walkTo" | "drive" | "mount" | "dismount" | "unhitch" | "hitch" | "board" | "getOff"
        | "row" | "sail" | "crew" | "push" | "ram" | "throw" | "haul" | "stop" | "pickUp"
        | "drop" | "store" | "fetch" | "build" | "tearDown" | "repair" | "workAt" | "gather"
        | "teach" | "train" | "breed" | "attack" | "feed" | "equip" | "takeOff" | "climb"
        | "roadLine" | "wallLine" | "rally" | "research" => ONE,
        "pay" | "buyCity" | "buy" | "sell" | "swap" | "buyHorse" | "sellHorse" | "handIn"
        | "acceptOffer" | "buyOff" | "payDebt" => ONE,
        "queue" | "editQueue" | "runScript" | "setDefenceScript" | "setAlarmScript" | "task"
        | "setScriptParam" => ONE,
        // At the haven the ship is docked at, which may lie beyond where they stand.
        "load" => Named(&["residentId", "vesselId"]),
        "pair" => Named(&["residentId", "partnerId"]),
        "relocate" => Named(&["residentId", "group"]),
        "handOver" => Named(&["residentId", "newLeaderId"]),
        // To several, or to an army.
        "formArmy" | "armyWalkTo" | "armyGuard" | "armyAttack" | "armyFollow" | "armyStop"
        | "disbandArmy" | "armyRunScript" => Named(&["armyId", "residentIds"]),
        "handOverToAlliance" | "recallFromAlliance" => Named(&["residentIds", "carriageIds"]),
        // Buildings and cities.
        "setWorkSettings" => Named(&["buildingId"]),
        "setGate" => Named(&["gateId"]),
        "acceptJoin" | "declineJoin" => Named(&["cityId"]),
        // The goods of a storage: set aside, sent or owed. An NPC city that is asked something
        // (`toId`, `realmId`) thinks about its answer.
        "postOffer" => Named(&["storageId"]),
        "sendDirectOffer" => Named(&["storageId", "toId"]),
        "sendCarriedOffer" => Named(&["fromCityId", "toCityId", "toId"]),
        "takeDownOffer" | "declineOffer" | "acceptCarriedOffer" => Named(&["offerId"]),
        "transfer" => Named(&["fromCityId", "toCityId"]),
        "sendDemand" => Named(&["realmId"]),
        "declineDemand" => Named(&["demandId"]),
        "offerContract" => Named(&["residentIds", "storageId", "realmId"]),
        "acceptContract" | "cancelContract" => Named(&["contractId"]),
        // The goods come from whichever of its storages have them, the horses go to its stable.
        "acceptDemand" | "claimHorses" => Realm,
        // Anyone's script, queue or route may go by the place that is gone.
        "removeWaypoint" => Realm,
        // Those handed over come back under their own realm's command.
        "leaveAlliance" => Realm,
        "addWaypoint" => Nothing("a place on the map nobody goes by yet"),
        "rename" | "renameCity" | "renameHorse" | "renameWaypoint" => A_NAME,
        "nameHeir" | "clearHeir" => Nothing("who leads once the Leader is dead"),
        "foundAlliance" | "inviteToAlliance" | "withdrawInvite" | "acceptInvite"
        | "declineInvite" | "removeFromAlliance" => WHO_IS_FRIENDS,
        "trade" | "haulByWater" | "waitUntil" => HELD_ONLY,
        _ => return None,
    })
}

/// Who asks for an order that is about to be applied.
#[derive(Debug, Clone, Copy)]
pub enum By<'a> {
    /// A Player, by hand: whatever it changes is a change.
    Player,
    /// The script or queue of this resident, or of this army: what they do themselves is part of
    /// their day, and so is what they change in their own city while it is awake.
    Own(&'a str),
}

/// Wakes the cities an order changes. Call it right before the order is applied.
pub fn order(
    world: &mut WorldState,
    scratch: &mut Scratch,
    sender: &OrderSender,
    order: &OrderRequest,
    by: By,
) {
    if world.city_rests.is_empty() {
        return;
    }
    let changes = changes_of(&order.kind).unwrap_or(Realm);
    let (who, home) = match by {
        By::Player => (None, None),
        By::Own(id) => (Some(id), resident_by_id(world, id).and_then(|r| r.city_id.clone())),
    };
    let mut cities = BTreeSet::new();
    match changes {
        Nothing(_) => return,
        Realm => {
            if let Some(realm) = realm_of(world, sender.user_id) {
                cities.extend(cities_of_realm(world, &realm.id));
            }
        }
        Named(fields) => {
            for value in fields.iter().filter_map(|f| order.fields.get(*f)) {
                each_text(value, &mut |id| {
                    if Some(id) != who {
                        cities_of(world, id, &mut cities);
                    }
                });
            }
        }
    }
    for id in cities {
        if home.as_ref() != Some(&id) || super::days::rest_of(world, &id).is_some() {
            wake(world, scratch, &id, Why::Changed);
        }
    }
}

/// Wakes the cities of what these ids name: something was or is about to be done to it.
pub fn changed(world: &mut WorldState, scratch: &mut Scratch, ids: &[&str]) {
    let mut cities = BTreeSet::new();
    for id in ids {
        cities_of(world, id, &mut cities);
    }
    for id in cities {
        wake(world, scratch, &id, Why::Changed);
    }
}

/// Wakes the cities somebody or something is about to be put down in or near, by an admin: no visitor
/// walking up tells of them.
pub fn put_at(world: &mut WorldState, scratch: &mut Scratch, size: i32, (x, y): (f64, f64)) {
    if world.city_rests.is_empty() {
        return;
    }
    let reaches = super::reaches::kept(world, size);
    for id in reaches.cities_near(x as i32, y as i32) {
        wake(world, scratch, id, Why::Changed);
    }
}

/// Wakes the cities of `knower`, a realm or an NPC city, that is about to know a level of `topic`
/// (`docs/context/research.md`: Knowing a topic, in each of its cities): a topic whose effect
/// changes a city's day (more Food, Wood, Stone or ore a worker, faster building, faster learning,
/// carriages that hold more) leaves no day measured without it, resting or being measured. One that
/// only unlocks something changes no day, and Fortification only a fight, which wakes a city anyway.
pub fn topic_known(world: &mut WorldState, scratch: &mut Scratch, knower: &str, topic: Topic) {
    use crate::research::effects::topic_gain;
    if world.city_rests.is_empty() || topic_gain(topic, 1) == 0.0 || topic == Topic::Fortification {
        return;
    }
    // all: the few cities of a realm, or the NPC city itself.
    let cities: Vec<String> = world
        .cities
        .iter()
        .filter(|c| c.realm_id.as_deref().unwrap_or(&c.id) == knower)
        .map(|c| c.id.clone())
        .collect();
    for id in cities {
        wake(world, scratch, &id, Why::Changed);
    }
}

/// Wakes the cities whose storages a week of a mercenary contract is paid from or into in this
/// tick: an NPC city and the Trade Organization pay straight from theirs, with nobody on the way.
pub fn weeks_paid(world: &mut WorldState, scratch: &mut Scratch) {
    if world.city_rests.is_empty() {
        return;
    }
    let tick = world.tick as f64;
    let mut cities = BTreeSet::new();
    for c in world.contracts.iter().filter(|c| week_due(c, tick)) {
        if c.hirer_id == TRADE_ORG {
            cities.extend(trade_org_hq(world).map(|hq| hq.id.clone()));
        } else if world.realms.iter().any(|r| r.id == c.hirer_id) {
            continue; // A Player's resident pays it by an order, at the storage.
        }
        for id in [&c.hirer_id, &c.storage_id] {
            cities_of(world, id, &mut cities);
        }
    }
    for id in cities {
        wake(world, scratch, &id, Why::Changed);
    }
}

/// Wakes the cities of the pairs of which one starts carrying in this tick: while one of them is out
/// in the land, the other may be at rest.
pub fn child_on_the_way(world: &mut WorldState, scratch: &mut Scratch, births: &[BirthAction]) {
    if world.city_rests.is_empty() {
        return;
    }
    let mut cities = BTreeSet::new();
    for birth in births {
        let BirthAction::Carry { parent_ids } = birth else { continue };
        let of = parent_ids.iter().filter_map(|id| resident_by_id(world, id)?.city_id.as_ref());
        let rests = of.filter(|c| matches!(world.city_rests.get(*c), Some(CityRest::Resting(_))));
        let rests: Vec<String> = rests.cloned().collect();
        if !rests.is_empty() && can_start_carrying(world, parent_ids).is_some() {
            cities.extend(rests);
        }
    }
    for id in cities {
        wake(world, scratch, &id, Why::Changed);
    }
}

/// A script that has another version now, or is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edited {
    pub script_id: u64,
    /// The Player whose default for a task it is, and the task.
    pub default_of: Option<(u64, Task)>,
}

impl Edited {
    /// Whether the resident's queue comes to it by itself: a step runs it, or gives the task it is
    /// the default for.
    fn queued(&self, world: &WorldState, r: &Resident) -> bool {
        let Some(queue) = &r.queue else { return false };
        let task = self.default_of.and_then(|(user, task)| {
            let realm = realm_of(world, user).filter(|realm| realm.id == queue.realm_id);
            realm.and_then(|_| serde_json::to_value(task).ok())
        });
        queue.steps().into_iter().any(|s| match s.order.kind.as_str() {
            "runScript" => {
                s.order.fields.get("scriptId").and_then(Value::as_u64) == Some(self.script_id)
            }
            "task" => task.is_some() && s.order.fields.get("task") == task.as_ref(),
            _ => false,
        })
    }
}

/// Wakes the cities where someone runs the edited script, comes to it in their queue or
/// works by it: it has another version now, or is gone (`CONTEXT.md`: Running a script). The defence
/// and Alarm scripts they picked are read as a blow or an alarm starts them, which wakes the city.
pub fn script_edited(world: &mut WorldState, scratch: &mut Scratch, edited: Edited) {
    let script_id = edited.script_id;
    let mut cities = BTreeSet::new();
    // all: those at rest are the ones asked for.
    for r in &world.residents {
        let waits = r.interrupted.as_ref().and_then(|i| i.script.as_ref());
        let runs = r.script.iter().chain(waits).any(|s| s.script_id == script_id);
        if runs || edited.queued(world, r) {
            cities.extend(r.city_id.clone());
        }
    }
    for army in
        world.armies.iter().filter(|a| a.script.as_ref().is_some_and(|s| s.script_id == script_id))
    {
        cities_of(world, &army.id, &mut cities);
    }
    for settings in world.workplace_settings.values() {
        for (building, _) in settings.iter().filter(|(_, s)| s.script_id == Some(script_id)) {
            cities_of(world, building, &mut cities);
        }
    }
    for id in cities {
        wake(world, scratch, &id, Why::Changed);
    }
}

/// Wakes the cities an admin directive names (`CONTEXT.md`: Admin directive): the target's and
/// those of its goals. Call it once it is given, and before it is changed or lifted.
pub fn directive(world: &mut WorldState, scratch: &mut Scratch, directive_id: &str) {
    let Some(d) = world.directives.iter().find(|d| d.id == directive_id) else { return };
    let mut cities = BTreeSet::new();
    for org in crate::directive::directive_targets(world, &d.target, d.with_alliance) {
        cities_of(world, &org, &mut cities);
        cities.extend(cities_of_realm(world, &org));
    }
    for goal in &d.goals {
        if let csp_shared::world::DirectiveGoal::City { city_id, .. } = goal {
            cities.insert(city_id.clone());
        }
    }
    for id in cities {
        wake(world, scratch, &id, Why::Changed);
    }
}

fn cities_of_realm(world: &WorldState, realm_id: &str) -> Vec<String> {
    // all: the few cities of a realm, as an order changes it.
    let its = world.cities.iter().filter(|c| c.realm_id.as_deref() == Some(realm_id));
    its.map(|c| c.id.clone()).collect()
}

/// The cities of what an id names: a city, whose a resident, building, horse or carriage is, the
/// one a vessel is docked at, those of an army's members, or the ones an offer, demand or contract
/// is about. A realm names none.
fn cities_of(world: &WorldState, id: &str, out: &mut BTreeSet<String>) {
    if city_index(world, id).is_some() {
        out.insert(id.to_string());
    } else if let Some(r) = resident_by_id(world, id) {
        out.extend(r.city_id.clone());
    } else if let Some(b) = building_by_id(world, id) {
        out.extend(b.city_id.clone());
    } else if let Some(h) = horse_by_id(world, id) {
        out.extend(h.city_id.clone());
    } else if let Some(k) = world.carriages.iter().find(|k| k.id == id) {
        out.extend(k.city_id.clone());
    } else if let Some(v) = vessel_by_id(world, id) {
        out.extend(docked_at(world, v).and_then(|haven| haven.city_id.clone()));
    } else if let Some(a) = world.armies.iter().find(|a| a.id == id) {
        let homes = a.member_ids.iter().filter_map(|m| resident_by_id(world, m));
        out.extend(homes.filter_map(|r| r.city_id.clone()));
    } else if let Some(o) = world.offers.iter().find(|o| o.id == id) {
        cities_of(world, &o.storage_id, out);
        if let Some(c) = o.direct.as_ref().and_then(|d| d.carried.as_ref()) {
            out.extend([c.from_city_id.clone(), c.to_city_id.clone()]);
        }
    } else if let Some(d) = world.demands.iter().find(|d| d.id == id) {
        for side in [&d.from_id, &d.to_id] {
            if city_index(world, side).is_some() {
                out.insert(side.clone());
            }
        }
    } else if let Some(c) = world.contracts.iter().find(|c| c.id == id) {
        for id in c.resident_ids.iter().chain([&c.storage_id]) {
            cities_of(world, id, out);
        }
    }
}

/// Every text in a value, lists and objects gone through.
fn each_text(value: &Value, each: &mut impl FnMut(&str)) {
    match value {
        Value::String(s) => each(s),
        Value::Array(all) => all.iter().for_each(|v| each_text(v, each)),
        Value::Object(all) => all.values().for_each(|v| each_text(v, each)),
        Value::Null | Value::Bool(_) | Value::Number(_) => (),
    }
}

/// Every city of the world at rest, as it stands, for ten days: for the tests of what wakes one,
/// whatever its people are doing.
#[cfg(test)]
pub fn rest_all(world: &mut WorldState, size: i32) {
    use csp_shared::world::{CityCount, CityRest, MeasuredDay, Resting};
    // all: a test puts every city to rest.
    let all: BTreeSet<String> = world.cities.iter().map(|c| c.id.clone()).collect();
    let reaches = crate::queries::reach::Reaches::of(world, size);
    for (id, parts) in super::measure::parts_of(world, &reaches, &all) {
        let day = MeasuredDay {
            from: 0,
            to: super::DAY,
            adds: CityCount::default(),
            least: Default::default(),
            food_peak: 0.0,
            loads: Vec::new(),
            standing: parts.standing,
            sites: parts.sites,
            stood: parts.stood,
            jobs: Default::default(),
            until: 0,
        };
        let rest = Resting {
            since: world.tick,
            days: 0,
            until: world.tick + 10 * super::DAY,
            day,
            buildings: parts.buildings,
            piles: parts.piles,
            horses: parts.horses,
            carriages: parts.carriages,
        };
        world.city_rests.insert(id, CityRest::Resting(rest));
    }
    world.rest_changes += 1;
}

#[cfg(test)]
mod tests;
