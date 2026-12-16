//! The random-order run's entries for goods, building and work, fighting, queues and scripts
//! (see [`super::GENERATORS`]).

use csp_shared::terrain::Terrain;
use csp_shared::world::{Building, BuildingKind, Good, Resident};
use serde_json::{json, Map, Value};

use super::super::world::PLACED;
use super::{b_tile, name_of, near8, obj, queue_steps, r_tile, tile, Gen, Make, GEAR};
use crate::queries::residents::is_down;

/// The entries of the kinds that set residents to carry goods, build, work, fight, queue and
/// run scripts.
pub(super) const WORK: &[(&str, Make)] = &[
    // Goods.
    ("haul", |g| {
        let carts = &g.world.carriages;
        let realm = g.realm;
        let r = g.mine_where(|g, r| {
            g.grown(r)
                && r.carrying.is_none()
                && carts
                    .iter()
                    .any(|c| c.realm_id.as_deref() == Some(realm) && tile(c.x, c.y) == r_tile(r))
        });
        let cart = r.and_then(|r| carts.iter().find(|c| tile(c.x, c.y) == r_tile(r)));
        let to = g.near(r.map_or(g.me_tile(), r_tile), 6);
        let good = g.pick(&[Good::Wood, Good::Food, Good::Stone]).unwrap_or(Good::Wood);
        g.for_r(
            r,
            json!({
                "carriageId": cart.map(|c| c.id.as_str()), "x": to.0, "y": to.1,
                "goods": [name_of(good)], "keepFood": g.between(0, 2),
            }),
        )
    }),
    ("stop", |g| g.for_r(None, json!({}))),
    ("pickUp", |g| {
        let w = g.world;
        let keeps: Vec<&Building> = w
            .buildings
            .iter()
            .filter(|b| {
                csp_shared::building_spec::KEEPS_GOODS.contains(&b.kind)
                    && b.stock.as_ref().is_some_and(|s| !s.is_empty())
            })
            .collect();
        let on_pile = |r: &Resident| {
            w.piles.iter().find(|p| tile(p.x, p.y) == r_tile(r) && !p.goods.is_empty())
        };
        if g.chance(0.4) {
            if let Some(r) = g.mine_where(|_, r| on_pile(r).is_some()) {
                let good =
                    on_pile(r).and_then(|p| p.goods.keys().next().copied()).unwrap_or(Good::Wood);
                let goods = json!({ name_of(good).as_str().unwrap_or("wood"): 1 });
                return g.for_r(Some(r), json!({ "spot": { "kind": "ground" }, "goods": goods }));
            }
        }
        let (r, b) = g.on_one_of(&keeps);
        let good = b
            .and_then(|b| b.stock.as_ref())
            .and_then(|s| s.keys().next().copied())
            .unwrap_or(Good::Wood);
        let goods = json!({ name_of(good).as_str().unwrap_or("wood"): g.between(1, 3) });
        g.for_r(r, json!({ "spot": { "kind": "storage", "storageId": b.map(|b| b.id.as_str()) }, "goods": goods }))
    }),
    ("drop", |g| {
        let r = g.mine_where(|_, r| r.carried.values().any(|n| *n >= 1.0));
        let good = g.carried_good(r.unwrap_or(g.me), &[]);
        let goods = json!({ name_of(good).as_str().unwrap_or("wood"): 1 });
        g.for_r(r, json!({ "spot": { "kind": "ground" }, "goods": goods }))
    }),
    ("store", |g| {
        let r = g.mine_where(|_, r| r.carried.iter().any(|(k, n)| *k != Good::Food && *n >= 1.0));
        let good = g.carried_good(r.unwrap_or(g.me), &[Good::Food]);
        let mut fields = json!({ "goods": [name_of(good)] });
        if g.chance(0.4) {
            fields["to"] = g.my_storage();
        }
        g.for_r(r, fields)
    }),
    ("fetch", |g| {
        let good =
            g.pick(&[Good::Wood, Good::Food, Good::Stone, Good::Coins]).unwrap_or(Good::Wood);
        let r = g.mine_where(|g, r| g.grown(r) && r.carrying.is_none());
        let mut fields = json!({ "goods": [name_of(good)] });
        if g.chance(0.4) {
            fields["from"] = g.my_storage();
        }
        g.for_r(r, fields)
    }),
    ("equip", |g| {
        let r = g.mine_where(|_, r| {
            GEAR.iter().filter(|k| r.carried.get(*k).is_some_and(|n| *n >= 1.0)).count() >= 2
        });
        let carried: Vec<Good> =
            GEAR.iter().copied().filter(|k| r.unwrap_or(g.me).carried.contains_key(k)).collect();
        let good = g.pick(&carried).unwrap_or(Good::Spear);
        g.for_r(r, json!({ "good": name_of(good) }))
    }),
    ("takeOff", |g| {
        let slot = g.pick(&["weapon", "shield", "armour"]).unwrap_or("weapon");
        g.for_r(None, json!({ "slot": slot }))
    }),
    ("feed", |g| {
        let w = g.world;
        let hungry = |at: (i32, i32)| {
            w.horses
                .iter()
                .filter(|h| h.hunger < csp_shared::balance::MAX_HUNGER - 20.0)
                .map(|h| h.id.as_str())
                .chain(w.residents.iter().filter(|r| is_down(r.down_until)).map(|r| r.id.as_str()))
                .find(|id| {
                    let p = w
                        .horses
                        .iter()
                        .find(|h| h.id == *id)
                        .map(|h| tile(h.x, h.y))
                        .or_else(|| w.residents.iter().find(|r| r.id == *id).map(r_tile));
                    p.is_some_and(|p| p == at || near8(p, at))
                })
        };
        let r = g.mine_where(|g, r| {
            g.grown(r)
                && r.carried.get(&Good::Food).is_some_and(|n| *n >= 1.0)
                && hungry(r_tile(r)).is_some()
        });
        let target = r.and_then(|r| hungry(r_tile(r)));
        g.for_r(r, json!({ "targetId": target, "units": g.between(1, 2) }))
    }),
    // Building and work.
    ("build", |g| {
        let kind = g.pick(&["road", "road", "wall", "storage", "house"]).unwrap_or("road");
        let r = g.mine_where(|g, r| {
            g.grown(r)
                && r.carrying.is_none()
                && !g.world.buildings.iter().any(|b| g.covers(b, r_tile(r)))
        });
        let mut fields = json!({ "building": kind });
        if kind == "wall" {
            fields["material"] = json!(g.pick(&["wood", "stone"]));
        }
        g.for_r(r, fields)
    }),
    ("tearDown", |g| {
        let w = g.world;
        let on = |g: &Gen, r: &Resident| {
            w.buildings.iter().find(|b| {
                g.covers(b, r_tile(r))
                    && !matches!(b.kind, BuildingKind::TownHall | BuildingKind::Warehouse)
            })
        };
        let r = g.mine_where(|g, r| g.grown(r) && r.carrying.is_none() && on(g, r).is_some());
        let b = r.and_then(|r| on(g, r));
        g.for_r(r, json!({ "buildingId": b.map(|b| b.id.as_str()) }))
    }),
    ("repair", |g| {
        let w = g.world;
        let worn = |g: &Gen, r: &Resident| {
            w.buildings
                .iter()
                .find(|b| b.decay.is_some_and(|d| d >= 0.25) && g.covers(b, r_tile(r)))
        };
        let r = g.mine_where(|g, r| g.grown(r) && worn(g, r).is_some());
        let b = r.and_then(|r| worn(g, r));
        g.for_r(r, json!({ "buildingId": b.map(|b| b.id.as_str()) }))
    }),
    ("workAt", |g| {
        let w = g.world;
        let at = |g: &Gen, r: &Resident| {
            w.buildings.iter().find(|b| {
                b.site.is_none()
                    && crate::queries::building::max_workers(b.kind).is_some()
                    && g.covers(b, r_tile(r))
            })
        };
        let r = g.mine_where(|g, r| g.grown(r) && r.carrying.is_none() && at(g, r).is_some());
        let b = r.and_then(|r| at(g, r));
        let mut fields = json!({});
        if b.is_some_and(|b| b.kind != BuildingKind::Farm) || g.chance(0.1) {
            fields["makes"] = name_of(g.priced_good());
        }
        g.for_r(r, fields)
    }),
    ("gather", |g| {
        let on = |g: &Gen, r: &Resident| {
            let t = g.terrain_at(r_tile(r));
            (t == Some(Terrain::Forest as u8) || t == Some(Terrain::Hills as u8))
                && !g.world.buildings.iter().any(|b| g.covers(b, r_tile(r)))
        };
        let r = g.mine_where(|g, r| g.grown(r) && r.carrying.is_none() && on(g, r));
        let hills = r.is_some_and(|r| g.terrain_at(r_tile(r)) == Some(Terrain::Hills as u8));
        let good = if hills { "stone" } else { g.pick(&["wood", "food"]).unwrap_or("wood") };
        g.for_r(r, json!({ "good": good }))
    }),
    ("teach", |g| training(g, true)),
    ("train", |g| training(g, false)),
    ("research", |g| {
        // By someone standing on an Academy, now and then naming a topic.
        let academies: Vec<&Building> = g
            .world
            .buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::Academy && b.site.is_none())
            .collect();
        let (r, _) = g.on_one_of(&academies);
        let mut fields = json!({});
        if g.chance(0.5) {
            fields["topic"] = json!(g.pick(&["mining"]));
        }
        g.for_r(r, fields)
    }),
    ("breed", |g| {
        let w = g.world;
        let realm = g.realm;
        let stables: Vec<&Building> = w
            .buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::Stable && b.site.is_none())
            .collect();
        let (r, stable) = g.on_one_of(&stables);
        let horses: Vec<&str> = w
            .horses
            .iter()
            .filter(|h| {
                h.realm_id.as_deref() == Some(realm)
                    && stable.is_some_and(|s| g.covers(s, tile(h.x, h.y)))
            })
            .map(|h| h.id.as_str())
            .collect();
        g.for_r(r, json!({ "stableId": stable.map(|s| s.id.as_str()), "horseIds": horses.iter().take(2).collect::<Vec<_>>() }))
    }),
    ("pair", |g| {
        let mine = g.mine();
        let fit: Vec<&Resident> = mine
            .into_iter()
            .filter(|r| g.grown(r) && r.city_id.is_some() && r.carrying.is_none())
            .collect();
        let a = g.pick(&fit);
        let partners: Vec<&Resident> = fit
            .iter()
            .copied()
            .filter(|p| a.is_some_and(|a| a.id != p.id && a.city_id == p.city_id))
            .collect();
        let b = g.pick(&partners);
        g.for_r(a, json!({ "partnerId": b.map(|b| b.id.as_str()) }))
    }),
    ("roadLine", |g| line(g, "road")),
    ("wallLine", |g| line(g, "wall")),
    ("setGate", |g| {
        let gates = g.my_buildings(BuildingKind::Gate);
        let gate = g.pick(&gates);
        obj(json!({ "gateId": gate.map(|b| b.id.as_str()), "open": g.chance(0.5) }))
    }),
    // Fighting.
    ("attack", |g| {
        let target = if g.chance(0.7) {
            g.foreign_resident().map(|r| r.id.clone())
        } else {
            let walls = g.foreign_walls();
            g.pick(&walls).map(|b| b.id.clone())
        };
        g.for_r(None, json!({ "targetId": target }))
    }),
    ("climb", |g| {
        let walls = g.foreign_walls();
        let by = |r: &Resident| {
            let at = r_tile(r);
            walls.iter().find(|b| {
                b.kind != BuildingKind::Tower && {
                    let t = b_tile(b);
                    (t.0 - at.0).abs() + (t.1 - at.1).abs() == 1
                }
            })
        };
        let r = g.mine_where(|_, r| by(r).is_some());
        let wall = r.and_then(by);
        g.for_r(r, json!({ "wallId": wall.map(|b| b.id.as_str()) }))
    }),
    // Queues.
    ("queue", |g| {
        let r = g.mine_where(|g, r| g.grown(r) && !r.id.starts_with(PLACED));
        let steps = queue_steps(g);
        g.for_r(r, json!({ "steps": steps, "loop": g.chance(0.5) }))
    }),
    ("editQueue", |g| {
        let r = g.mine_where(|_, r| r.queue.is_some());
        let steps = queue_steps(g);
        g.for_r(r, json!({ "steps": steps }))
    }),
    // Scripts, as the game's default scripts (`random_orders` runs them with `DefaultScripts`).
    ("runScript", |g| {
        let task = g
            .pick(&[csp_shared::world::Task::Explore, csp_shared::world::Task::Defend])
            .expect("a task");
        let id = crate::script_runner::default_host::default_script_id(g.user, task);
        let r = g.mine_where(|g, r| g.grown(r) && !r.id.starts_with(PLACED));
        g.for_r(r, json!({ "scriptId": id }))
    }),
    ("setDefenceScript", |g| {
        let id = crate::script_runner::default_host::default_script_id(
            g.user,
            csp_shared::world::Task::Defend,
        );
        let script = if g.chance(0.2) { Value::Null } else { json!(id) };
        g.for_r(None, json!({ "scriptId": script }))
    }),
    ("setAlarmScript", |g| {
        let id = crate::script_runner::default_host::default_script_id(
            g.user,
            csp_shared::world::Task::Alarm,
        );
        let script = if g.chance(0.2) { json!("none") } else { json!(id) };
        g.for_r(None, json!({ "scriptId": script }))
    }),
    ("task", |g| {
        let w = g.world;
        let farm = |g: &Gen, r: &Resident| {
            w.buildings.iter().find(|b| {
                b.kind == BuildingKind::Farm && b.site.is_none() && g.covers(b, r_tile(r))
            })
        };
        if g.chance(0.6) {
            let r = g.mine_where(|g, r| g.grown(r) && r.carrying.is_none() && farm(g, r).is_some());
            let b = r.and_then(|r| farm(g, r));
            return g.for_r(r, json!({ "task": "work", "workplaceId": b.map(|b| b.id.as_str()) }));
        }
        let task = g.pick(&["explore", "defend"]).unwrap_or("explore");
        let r = g.mine_where(|g, r| g.grown(r) && !r.id.starts_with(PLACED));
        g.for_r(r, json!({ "task": task }))
    }),
];

/// Teach and Train: by someone standing on a training ground, naming it.
fn training(g: &mut Gen, teach: bool) -> Map<String, Value> {
    let grounds: Vec<&Building> = g
        .world
        .buildings
        .iter()
        .filter(|b| b.kind == BuildingKind::TrainingGround && b.site.is_none())
        .collect();
    let (r, ground) = g.on_one_of(&grounds);
    let mut fields = json!({ "buildingId": ground.map(|b| b.id.as_str()) });
    if teach {
        fields["subject"] = json!(g.pick(super::super::SUBJECTS));
    }
    g.for_r(r, fields)
}

/// Road line and Wall line: a few tiles from where the resident stands.
fn line(g: &mut Gen, kind: &str) -> Map<String, Value> {
    let r = g.mine_where(|g, r| g.grown(r) && r.carrying.is_none());
    let from = r.map_or(g.me_tile(), r_tile);
    let to = if g.chance(0.5) {
        (from.0 + g.between(-5, 5) as i32, from.1)
    } else {
        (from.0, from.1 + g.between(-5, 5) as i32)
    };
    let mut fields = json!({ "from": g.xy(from), "to": g.xy(to) });
    if kind == "wall" {
        fields["material"] = json!(g.pick(&["wood", "stone"]));
    }
    g.for_r(r, fields)
}
