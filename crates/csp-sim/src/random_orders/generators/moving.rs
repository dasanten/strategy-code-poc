//! The random-order run's entries for moving: walking, riding, driving, vessels and siege
//! machines (see [`super::GENERATORS`]).

use csp_shared::world::{Building, BuildingKind, Good, Resident, SiegeMachineKind, VesselKind};
use serde_json::{json, Map, Value};

use super::super::world::PLACED;
use super::{b_tile, name_of, near8, r_tile, tile, Gen, Make};

/// The entries of the kinds that move residents, horses, carriages, vessels and machines.
pub(super) const MOVING: &[(&str, Make)] = &[
    // Moving.
    ("walkTo", |g| {
        let at = if g.chance(0.7) { g.somewhere() } else { g.near(g.me_tile(), 6) };
        g.for_r(None, json!({ "x": at.0, "y": at.1 }))
    }),
    ("drive", |g| {
        let carts = &g.world.carriages;
        let realm = g.realm;
        let r = g.mine_where(|g, r| {
            g.grown(r)
                && carts
                    .iter()
                    .any(|c| c.realm_id.as_deref() == Some(realm) && tile(c.x, c.y) == r_tile(r))
        });
        let cart = r.and_then(|r| carts.iter().find(|c| tile(c.x, c.y) == r_tile(r)));
        let to = g.near(r.map_or(g.me_tile(), r_tile), 5);
        g.for_r(r, json!({ "carriageId": cart.map(|c| c.id.as_str()), "x": to.0, "y": to.1 }))
    }),
    ("mount", |g| {
        let horses = &g.world.horses;
        let realm = g.realm;
        let free = |h: &&csp_shared::world::Horse| {
            h.realm_id.as_deref() == Some(realm)
                && !g.world.carriages.iter().any(|c| c.horse_id.as_deref() == Some(h.id.as_str()))
        };
        let pairs: Vec<(&Resident, &str)> = g
            .mine()
            .into_iter()
            .filter(|r| r.riding.is_none())
            .filter_map(|r| {
                horses
                    .iter()
                    .filter(free)
                    .find(|h| tile(h.x, h.y) == r_tile(r))
                    .map(|h| (r, h.id.as_str()))
            })
            .collect();
        let pair = g.pick(&pairs);
        g.for_r(pair.map(|p| p.0), json!({ "horseId": pair.map(|p| p.1) }))
    }),
    ("dismount", |g| {
        let r = g.mine_where(|_, r| r.riding.is_some());
        g.for_r(r, json!({}))
    }),
    ("unhitch", |g| {
        let carts = &g.world.carriages;
        let realm = g.realm;
        let on = |r: &Resident| {
            carts.iter().find(|c| {
                c.realm_id.as_deref() == Some(realm)
                    && c.horse_id.is_some()
                    && tile(c.x, c.y) == r_tile(r)
            })
        };
        let r = g.mine_where(|g, r| g.grown(r) && on(r).is_some());
        g.for_r(r, json!({ "carriageId": r.and_then(on).map(|c| c.id.as_str()) }))
    }),
    ("hitch", |g| {
        let w = g.world;
        let realm = g.realm;
        let pair = |r: &Resident| {
            let c = w.carriages.iter().find(|c| {
                c.realm_id.as_deref() == Some(realm)
                    && c.horse_id.is_none()
                    && tile(c.x, c.y) == r_tile(r)
            })?;
            let h = w.horses.iter().find(|h| {
                h.realm_id == c.realm_id
                    && h.city_id == c.city_id
                    && tile(h.x, h.y) == tile(c.x, c.y)
                    && !w.residents.iter().any(|r| r.riding.as_deref() == Some(h.id.as_str()))
            })?;
            Some((c.id.as_str(), h.id.as_str()))
        };
        let r = g.mine_where(|g, r| g.grown(r) && pair(r).is_some());
        let p = r.and_then(pair);
        g.for_r(r, json!({ "carriageId": p.map(|p| p.0), "horseId": p.map(|p| p.1) }))
    }),
    ("board", |g| {
        let w = g.world;
        let realm = g.realm;
        let what = |g: &Gen, r: &Resident| -> Option<Value> {
            if r.aboard.is_some() || r.riding.is_some() {
                return None;
            }
            if let Some(c) = w
                .carriages
                .iter()
                .find(|c| c.realm_id.as_deref() == Some(realm) && tile(c.x, c.y) == r_tile(r))
            {
                return Some(json!({ "carriageId": c.id }));
            }
            w.vessels.iter().filter(|v| v.realm_id.as_deref() == Some(realm)).find_map(|v| {
                let at = tile(v.x, v.y);
                match v.kind {
                    VesselKind::Boat if near8(at, r_tile(r)) => Some(json!({ "vesselId": v.id })),
                    VesselKind::Ship
                        if w.buildings
                            .iter()
                            .any(|b| b.kind == BuildingKind::Haven && g.covers(b, r_tile(r))) =>
                    {
                        Some(json!({ "vesselId": v.id, "asCrew": true }))
                    }
                    VesselKind::Boat | VesselKind::Ship => None,
                }
            })
        };
        let r = g.mine_where(|g, r| what(g, r).is_some());
        let fields = r.and_then(|r| what(g, r)).unwrap_or(json!({ "vesselId": "none" }));
        g.for_r(r, fields)
    }),
    ("getOff", |g| {
        let r = g.mine_where(|_, r| r.aboard.is_some());
        g.for_r(r, json!({}))
    }),
    ("load", |g| {
        let havens: Vec<&Building> =
            g.world.buildings.iter().filter(|b| b.kind == BuildingKind::Haven).collect();
        let (r, haven) = g.on_one_of(&havens);
        let ship = g
            .world
            .vessels
            .iter()
            .find(|v| v.kind == VesselKind::Ship && v.realm_id.as_deref() == Some(g.realm));
        let unload = ship.is_some_and(|s| !s.load.is_empty()) && g.chance(0.4);
        let good = if unload {
            ship.and_then(|s| s.load.keys().next().copied()).unwrap_or(Good::Wood)
        } else {
            haven
                .and_then(|h| h.stock.as_ref())
                .and_then(|s| s.keys().next().copied())
                .unwrap_or(Good::Wood)
        };
        let goods = json!({ name_of(good).as_str().unwrap_or("wood"): g.between(1, 4) });
        g.for_r(
            r,
            json!({ "vesselId": ship.map(|s| s.id.as_str()), "goods": goods, "unload": unload }),
        )
    }),
    ("row", |g| {
        let w = g.world;
        let realm = g.realm;
        let boat = |r: &Resident| {
            w.vessels.iter().find(|v| {
                v.kind == VesselKind::Boat
                    && v.realm_id.as_deref() == Some(realm)
                    && (r.aboard.as_deref() == Some(v.id.as_str())
                        || (r.aboard.is_none() && near8(tile(v.x, v.y), r_tile(r))))
            })
        };
        let r = g.mine_where(|g, r| g.grown(r) && boat(r).is_some());
        let b = r.and_then(boat);
        let to = g.sea_near(b.map_or(g.me_tile(), |b| tile(b.x, b.y)));
        g.for_r(r, json!({ "vesselId": b.map(|b| b.id.as_str()), "x": to.0, "y": to.1 }))
    }),
    ("sail", |g| {
        let w = g.world;
        let ship = |r: &Resident| {
            w.vessels.iter().find(|v| {
                v.kind == VesselKind::Ship
                    && r.aboard.as_deref() == Some(v.id.as_str())
                    && v.crew_ids.contains(&r.id)
            })
        };
        let r = g.mine_where(|_, r| ship(r).is_some());
        let s = r.and_then(ship);
        let to = g.sea_near(s.map_or(g.me_tile(), |s| tile(s.x, s.y)));
        g.for_r(r, json!({ "vesselId": s.map(|s| s.id.as_str()), "x": to.0, "y": to.1 }))
    }),
    // Siege machines.
    ("crew", |g| {
        let realm = g.realm;
        let machines: Vec<&str> = g
            .world
            .siege_machines
            .iter()
            .filter(|m| m.realm_id.as_deref() == Some(realm))
            .map(|m| m.id.as_str())
            .collect();
        let r = g.mine_where(|g, r| g.grown(r) && !r.id.starts_with(PLACED));
        let m = g.pick(&machines);
        g.for_r(r, json!({ "machineId": m }))
    }),
    ("push", |g| siege(g, None)),
    ("ram", |g| siege(g, Some(SiegeMachineKind::Ram))),
    ("throw", |g| siege(g, Some(SiegeMachineKind::Catapult))),
];

/// Push, Ram and Throw: by one of the crew on the machine's tile, at a foreign wall in reach.
fn siege(g: &mut Gen, kind: Option<SiegeMachineKind>) -> Map<String, Value> {
    let w = g.world;
    let realm = g.realm;
    let machine = |r: &Resident| {
        w.siege_machines.iter().find(|m| {
            m.realm_id.as_deref() == Some(realm)
                && kind.is_none_or(|k| m.kind == k)
                && m.crew_ids.contains(&r.id)
                && tile(m.x, m.y) == r_tile(r)
        })
    };
    let r = g.mine_where(|_, r| machine(r).is_some());
    let m = r.and_then(machine);
    let at = m.map_or(g.me_tile(), |m| tile(m.x, m.y));
    let mut fields = json!({ "machineId": m.map(|m| m.id.as_str()) });
    if kind.is_none() {
        let to = g.near(at, 2);
        fields["x"] = json!(to.0);
        fields["y"] = json!(to.1);
    } else {
        let reach = if kind == Some(SiegeMachineKind::Ram) { 1 } else { 20 };
        let walls: Vec<&Building> = g
            .foreign_walls()
            .into_iter()
            .filter(|b| {
                let t = b_tile(b);
                (t.0 - at.0).abs().max((t.1 - at.1).abs()) <= reach
            })
            .collect();
        fields["targetId"] = json!(g.pick(&walls).map(|b| b.id.as_str()));
    }
    g.for_r(r, fields)
}
