//! What the goods rules (T86.5) call in modules other rule tickets port, in one place. Where that
//! ticket has landed this is its function (or a thin wrapper over it in the goods rules' own
//! terms: indices into the world's lists, owned strings); where it hasn't, a stand-in marked with
//! the ticket that owns it. When it lands its function replaces the stand-in here, nothing else.

use crate::world_index::resident_by_id;
use std::collections::HashSet;

use csp_shared::terrain::TerrainMap;
use csp_shared::world::{
    Building, Carriage, City, CrimeKind, Realm, Resident, StandingMove, Stock, WorldState,
};

use crate::crimes::CrimeAgainst;

pub use crate::events::record_event;
pub use crate::order_sender::OrderSender;
pub use crate::standing::{change_standing, raise_standing_both_ways};
pub use crate::survival::drop_goods;

/// The Player's realm (`realmOf`, in `starting_city.rs`).
pub fn realm_of(world: &WorldState, user_id: u64) -> Option<&Realm> {
    crate::starting_city::realm_of(world, user_id).map(|i| &world.realms[i])
}

/// A new id from the world's counter (`newId`), by `random::new_id`.
pub fn new_id(world: &mut WorldState, prefix: &str) -> String {
    crate::random::new_id(prefix, &mut world.next_id)
}

/// Where in `world.residents` the resident an order names is, if its sender may order them
/// (`orderedResident`, in `order_sender.rs`), from the order's plain `residentId`.
pub fn ordered_resident(
    world: &WorldState,
    sender: &OrderSender,
    resident_id: Option<&serde_json::Value>,
) -> Option<usize> {
    crate::order_sender::ordered_resident(world, sender, resident_id.and_then(|v| v.as_str()))
}

/// The Organization a resident belongs to (`organizationOf`, in `crimes.rs`).
pub fn organization_of(r: &Resident) -> Option<String> {
    crate::crimes::organization_of(r).map(str::to_string)
}

/// The Organization a city belongs to (`cityOrganization` of `crimes.ts`, in `crimes.rs`).
pub fn city_organization(c: &City) -> String {
    crate::crimes::city_organization(c).to_string()
}

/// The Organization a building belongs to (`buildingOrganization`, in `crimes.rs`).
pub fn building_organization(world: &WorldState, b: &Building) -> Option<String> {
    crate::crimes::building_organization(world, b)
}

/// The Organization a carriage belongs to (`carriageOrganization`, in `crimes.rs`).
pub fn carriage_organization(k: &Carriage) -> Option<String> {
    crate::crimes::carriage_organization(k).map(str::to_string)
}

/// A theft of `goods` by resident `thief` from `victim_org`, from the Down resident `victim` if
/// it was one (`commitCrime(world, size, 'theft', …)`, in `crimes.rs`).
pub fn commit_theft(
    world: &mut WorldState,
    size: i32,
    thief: usize,
    victim_org: &str,
    goods: &Stock,
    victim: Option<usize>,
) {
    let thief_id = world.residents[thief].id.clone();
    let against = CrimeAgainst {
        victim_org: Some(victim_org.to_string()),
        victim: victim.map(|i| world.residents[i].id.clone()),
        goods: Some(goods.clone()),
        ..CrimeAgainst::default()
    };
    crate::crimes::commit_crime(world, size, CrimeKind::Theft, &thief_id, against);
}

/// Raises the alarm of a theft by resident `thief` (`raiseTheft`, in `alarms.rs`).
pub fn raise_theft(world: &mut WorldState, thief: usize, victim_org: &str, size: i32) {
    let thief_id = world.residents[thief].id.clone();
    crate::alarms::raise_theft(world, &thief_id, victim_org, size);
}

/// Finishes a site with all its materials and work (`finishSite`, in `building.rs`), returning
/// whether it did.
pub fn finish_site(
    world: &mut WorldState,
    site: usize,
    by: usize,
    terrain: Option<&TerrainMap>,
) -> bool {
    let r = world.residents[by].clone();
    crate::building::finish_site(world, site, &r, terrain)
}

/// Updates who lives in which city (`updateCityMembership`, in `cities.rs`).
pub fn update_city_membership(world: &mut WorldState, size: i32) {
    crate::cities::update_city_membership(world, size);
}

/// Robs a caravan (`robCaravan`, in `caravans.rs`).
pub fn rob_caravan(
    world: &mut WorldState,
    thief: usize,
    carriage_id: &str,
    robbed: &mut HashSet<String>,
) {
    crate::caravans::rob_caravan(world, thief, carriage_id, robbed, false);
}

/// Robs a wandering trader (`robTrader`, in `traders.rs`).
pub fn rob_trader(
    world: &mut WorldState,
    thief: usize,
    carriage_id: &str,
    robbed: &mut HashSet<String>,
) {
    crate::traders::rob_trader(world, thief, carriage_id, robbed, false);
}

pub use crate::deliveries::collects_from;

pub use crate::transfers::collects_transfer_from;

/// A trade of `coins` raises standing both ways (`raiseStandingByTrade`, in `standing.rs`).
pub fn raise_standing_by_trade(
    world: &mut WorldState,
    realm: &str,
    org: &str,
    coins: f64,
) -> Option<StandingMove> {
    crate::standing::raise_standing_by_trade(world, realm, org, coins)
}

/// A city joins a realm with everything in it (`joinRealm`, in `capture.rs`); how many residents
/// came.
pub fn join_realm(world: &mut WorldState, city: usize, realm: &str, size: i32) -> f64 {
    let id = world.cities[city].id.clone();
    crate::capture::join_realm(world, &id, realm, size) as f64
}

/// Ends any breeding a horse is part of (`endBreedingOf`).
pub use crate::breeding::end_breeding_of;

pub use crate::transfers::hand_in;

/// Takes an offer used up out of the world, with its lines in the realm logs (`endOffer`).
pub fn end_offer(world: &mut WorldState, offer_id: &str) {
    crate::offers::end_offer(world, offer_id, csp_shared::world::OfferEnd::UsedUp);
}

/// A realm's name for the log (`realmName` of `alliance.ts`).
pub fn realm_name(world: &WorldState, realm_id: &str) -> String {
    if realm_id == crate::queries::standing::TRADE_ORG {
        return "the Trade Organization".into();
    }
    let realm = world.realms.iter().find(|r| r.id == realm_id);
    if let Some(name) = realm.and_then(|r| r.name.clone()).filter(|n| !n.is_empty()) {
        return name;
    }
    realm
        .and_then(|r| resident_by_id(world, &r.leader_id))
        .map_or_else(|| "a fallen realm".into(), |l| l.name.clone())
}
