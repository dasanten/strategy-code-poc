//! The random-order run's entries for the realm and its people, demands, waypoints, alliances,
//! contracts, armies and NPC cities asking to join (see [`super::GENERATORS`]).

use csp_shared::world::{ContractSide, Resident};
use serde_json::{json, Map, Value};

use super::{obj, r_tile, Gen, Make};

/// The entries of the kinds a realm gives as a whole: its people, demands, waypoints,
/// alliances, contracts, armies and joins.
pub(super) const REALM: &[(&str, Make)] = &[
    // The realm and its people.
    ("handOver", |g| {
        let leader = g.leader();
        // Someone grown standing in the city area of the Leader's city.
        let city = leader.and_then(|l| l.city_id.clone());
        let in_area = |g: &Gen, r: &Resident| {
            let (x, y) = r_tile(r);
            city.as_deref()
                .is_some_and(|c| crate::queries::city::in_city_area(g.world, c, x, y, g.size()))
        };
        let to = g.mine_where(|g, r| {
            g.grown(r)
                && Some(r.id.as_str()) != leader.map(|l| l.id.as_str())
                && r.city_id.is_some()
                && in_area(g, r)
        });
        g.for_r(leader, json!({ "newLeaderId": to.map(|r| r.id.as_str()) }))
    }),
    ("nameHeir", |g| {
        let leader = g.leader().map(|l| l.id.clone());
        let heir = g
            .mine_where(|g, r| g.grown(r) && Some(&r.id) != leader.as_ref() && r.city_id.is_some());
        g.for_r(None, json!({ "heirId": heir.map(|r| r.id.as_str()) }))
    }),
    ("clearHeir", |g| g.for_r(None, json!({}))),
    ("rename", |g| {
        let target = g.mine_where(|_, _| true);
        let mut fields = json!({ "targetId": target.map(|r| r.id.as_str()), "name": g.name() });
        let unnamed = g.world.realms.iter().any(|r| r.id == g.realm && r.name.is_none());
        if unnamed && target.is_some_and(|t| g.leader().is_some_and(|l| l.id == t.id)) {
            fields["realmName"] = g.name();
        }
        g.for_r(None, fields)
    }),
    ("renameCity", |g| g.for_r(None, json!({ "cityId": g.my_city(), "name": g.name() }))),
    ("renameHorse", |g| {
        let realm = g.realm;
        let horses: Vec<&str> = g
            .world
            .horses
            .iter()
            .filter(|h| h.realm_id.as_deref() == Some(realm))
            .map(|h| h.id.as_str())
            .collect();
        g.for_r(None, json!({ "horseId": g.pick(&horses), "name": g.name() }))
    }),
    ("relocate", |g| {
        let city = g.my_city();
        let r = g.mine_where(|_, r| r.city_id.as_deref() != city.as_str() && r.carrying.is_none());
        g.for_r(r, json!({ "cityId": city }))
    }),
    ("claimHorses", |_| Map::new()),
    ("rally", |g| {
        let leader = g.leader();
        g.for_r(leader, json!({}))
    }),
    ("pay", |g| {
        let w = g.world;
        let realm = g.realm;
        let in_force: Vec<&csp_shared::world::MercenaryContract> =
            w.contracts.iter().filter(|c| c.hirer_id == realm && c.started_at.is_some()).collect();
        let at = |g: &Gen, r: &Resident| {
            in_force.iter().copied().find(|c| {
                w.buildings.iter().any(|b| b.id == c.storage_id && g.covers(b, r_tile(r)))
            })
        };
        let r = g.mine_where(|g, r| at(g, r).is_some());
        let c = r.and_then(|r| at(g, r)).or_else(|| in_force.first().copied());
        g.for_r(r, json!({ "contractId": c.map(|c| c.id.as_str()), "weeks": 1 }))
    }),
    // Demands.
    ("sendDemand", |g| {
        let to = g.other_realm();
        let goods = json!({ "coins": g.between(1, 5) });
        obj(
            json!({ "realmId": to, "terms": { "kind": "goods", "goods": goods }, "note": "pay up", "days": g.between(1, 10) }),
        )
    }),
    ("acceptDemand", |g| {
        let realm = g.realm;
        let d = g.world.demands.iter().find(|d| d.to_id == realm).map(|d| d.id.clone());
        let storage = g.my_storage();
        obj(json!({ "demandId": d, "handOver": { "way": "setAside", "storageId": storage } }))
    }),
    ("declineDemand", |g| {
        let realm = g.realm;
        let d = g.world.demands.iter().find(|d| d.to_id == realm).map(|d| d.id.clone());
        obj(json!({ "demandId": d }))
    }),
    // Waypoints.
    ("addWaypoint", |g| {
        let at = g.somewhere();
        obj(json!({ "x": at.0, "y": at.1, "name": g.name() }))
    }),
    ("renameWaypoint", |g| obj(json!({ "waypointId": waypoint(g), "name": g.name() }))),
    ("removeWaypoint", |g| obj(json!({ "waypointId": waypoint(g) }))),
    // Alliances.
    ("foundAlliance", |g| obj(json!({ "name": g.name() }))),
    ("inviteToAlliance", |g| {
        let mut to: Vec<&str> = g.npc_cities();
        to.extend(g.other_realm());
        obj(json!({ "realmId": g.pick(&to) }))
    }),
    ("withdrawInvite", |g| {
        let invited = g.alliance_of(g.realm).map(|a| a.invites.clone()).unwrap_or_default();
        obj(json!({ "realmId": g.pick(&invited) }))
    }),
    ("acceptInvite", |g| invite(g)),
    ("declineInvite", |g| invite(g)),
    ("leaveAlliance", |_| Map::new()),
    ("removeFromAlliance", |g| {
        let realm = g.realm;
        let members: Vec<String> = g
            .alliance_of(realm)
            .map(|a| a.members.iter().map(|m| m.realm_id.clone()).filter(|m| m != realm).collect())
            .unwrap_or_default();
        obj(json!({ "realmId": g.pick(&members) }))
    }),
    ("handOverToAlliance", |g| {
        let soldiers = g.some_soldiers();
        let realm = g.realm;
        let carts: Vec<&str> = g
            .world
            .carriages
            .iter()
            .filter(|c| c.realm_id.as_deref() == Some(realm))
            .map(|c| c.id.as_str())
            .collect();
        let carts: Vec<&str> =
            if g.chance(0.3) { g.pick(&carts).into_iter().collect() } else { Vec::new() };
        obj(json!({ "residentIds": soldiers, "carriageIds": carts }))
    }),
    ("recallFromAlliance", |g| {
        let w = g.world;
        let realm = g.realm;
        let parts: Vec<String> = g
            .alliance_of(realm)
            .map(|a| {
                a.army
                    .iter()
                    .filter(|p| p.recall_at.is_none())
                    .filter(|p| {
                        w.residents
                            .iter()
                            .any(|r| r.id == p.id && r.owner.as_deref() == Some(realm))
                            || w.carriages
                                .iter()
                                .any(|c| c.id == p.id && c.realm_id.as_deref() == Some(realm))
                    })
                    .map(|p| p.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        obj(json!({ "ids": parts.iter().take(2).collect::<Vec<_>>() }))
    }),
    // Contracts.
    ("offerContract", |g| {
        let soldiers = g.some_soldiers();
        let storage = g.my_storage();
        obj(json!({
            "residentIds": soldiers, "realmId": g.other_realm(), "days": g.between(7, 30),
            "pricePerWeek": g.between(1, 5), "storageId": storage,
        }))
    }),
    ("acceptContract", |g| contract(g, true)),
    ("cancelContract", |g| contract(g, false)),
    // Armies.
    ("formArmy", |g| {
        let soldiers = g.some_soldiers();
        obj(json!({ "name": g.name(), "residentIds": soldiers }))
    }),
    ("disbandArmy", |g| obj(json!({ "armyId": g.army() }))),
    ("armyStop", |g| obj(json!({ "armyId": g.army() }))),
    ("armyWalkTo", |g| {
        let at = g.somewhere();
        obj(json!({ "armyId": g.army(), "x": at.0, "y": at.1 }))
    }),
    ("armyGuard", |g| {
        let at = g.near(g.me_tile(), 5);
        obj(json!({ "armyId": g.army(), "x": at.0, "y": at.1 }))
    }),
    ("armyAttack", |g| {
        let target = g.foreign_resident().map(|r| r.id.clone());
        obj(json!({ "armyId": g.army(), "targetId": target }))
    }),
    ("armyFollow", |g| {
        let target = if g.chance(0.5) {
            g.foreign_resident().map(|r| r.id.clone())
        } else {
            Some(g.me.id.clone())
        };
        obj(json!({ "armyId": g.army(), "targetId": target }))
    }),
    // NPC cities asking to join.
    ("acceptJoin", |g| join(g, true)),
    ("declineJoin", |g| join(g, false)),
];

fn waypoint(g: &mut Gen) -> Value {
    let ids: Vec<String> = g
        .world
        .waypoints
        .get(&g.user)
        .map(|w| w.iter().map(|w| w.id.clone()).collect())
        .unwrap_or_default();
    json!(g.pick(&ids))
}

fn invite(g: &mut Gen) -> Map<String, Value> {
    let realm = g.realm;
    let a: Vec<&str> = g
        .world
        .alliances
        .iter()
        .filter(|a| a.invites.iter().any(|i| i == realm))
        .map(|a| a.id.as_str())
        .collect();
    obj(json!({ "allianceId": g.pick(&a) }))
}

/// Accept contract and Cancel contract: an offered contract the realm is a side of; one it can
/// accept for Accept.
fn contract(g: &mut Gen, accept: bool) -> Map<String, Value> {
    let realm = g.realm;
    let open: Vec<&str> = g
        .world
        .contracts
        .iter()
        .filter(|c| c.started_at.is_none())
        .filter(|c| {
            let (offerer, other) = match c.offered_by {
                ContractSide::Lender => (&c.lender_id, &c.hirer_id),
                ContractSide::Hirer => (&c.hirer_id, &c.lender_id),
            };
            if accept {
                other == realm
            } else {
                offerer == realm || other == realm
            }
        })
        .map(|c| c.id.as_str())
        .collect();
    obj(json!({ "contractId": g.pick(&open) }))
}

/// Accept join request and Decline join request: a city asking the realm; for Accept one it declined
/// before, as accepting ends the asking for good.
fn join(g: &mut Gen, accept: bool) -> Map<String, Value> {
    let realm = g.realm;
    let cities: Vec<&str> = g
        .world
        .join_requests
        .iter()
        .filter(|j| j.realm_id == realm && (!accept || j.at > 0.0))
        .map(|j| j.city_id.as_str())
        .collect();
    obj(json!({ "cityId": g.pick(&cities) }))
}
