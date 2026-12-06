//! How the random-order run makes a request of each order kind (T125.2): one entry per kind in
//! [`GENERATORS`], which says who the request is for and what its fields name, drawn from the
//! world as it stands. A kind of the run's registry without an entry fails
//! `every_order_kind_has_a_generator_entry`; one whose requests are never accepted over the fixed
//! seeds fails `every_order_kind_is_accepted`.
//!
//! An entry aims at a request that can be accepted (a resident standing where the kind needs,
//! ids of the right things); the run then spoils some of them ([`super::spoil`]) so the refusals
//! are tried too.

use csp_shared::footprint::covers;
use csp_shared::terrain::{Terrain, TerrainMap};
use csp_shared::world::{Building, BuildingKind, Good, Resident, WorldState};
use serde_json::{json, Map, Value};

use super::Draws;
use crate::queries::names::placed as footprint;
use crate::queries::residents::{can_work, is_down};

mod moving;
mod realm;
mod trade;
mod work;

/// What an entry draws from: the run's draws, the world, and the resident drawn for the request,
/// of the realm whose Player sends it.
pub struct Gen<'a> {
    pub draws: std::cell::RefCell<&'a mut Draws>,
    pub world: &'a WorldState,
    pub terrain: &'a TerrainMap,
    pub me: &'a Resident,
    pub realm: &'a str,
    pub user: u64,
}

/// A request's fields but its kind; `residentId` is the drawn resident unless the entry says.
pub type Make = fn(&mut Gen) -> Map<String, Value>;

fn tile(x: f64, y: f64) -> (i32, i32) {
    (x.floor() as i32, y.floor() as i32)
}

fn r_tile(r: &Resident) -> (i32, i32) {
    tile(r.x, r.y)
}

fn b_tile(b: &Building) -> (i32, i32) {
    tile(b.x, b.y)
}

fn near8(a: (i32, i32), b: (i32, i32)) -> bool {
    a != b && (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1
}

fn obj(v: Value) -> Map<String, Value> {
    if let Value::Object(m) = v {
        m
    } else {
        Map::new()
    }
}

fn name_of(g: Good) -> Value {
    serde_json::to_value(g).expect("a good")
}

/// A slot's goods, for equipping.
const GEAR: &[Good] = &[
    Good::Spear,
    Good::Sword,
    Good::SteelSword,
    Good::Bow,
    Good::Crossbow,
    Good::Shield,
    Good::SteelShield,
    Good::Armour,
    Good::SteelArmour,
];

const NAMES: &[&str] = &["Ash", "Brook", "Cole", "Dale", "Elm"];

impl<'a> Gen<'a> {
    fn chance(&self, p: f64) -> bool {
        self.draws.borrow_mut().chance(p)
    }

    fn between(&self, lo: i64, hi: i64) -> i64 {
        self.draws.borrow_mut().between(lo, hi)
    }

    fn pick<T: Clone>(&self, items: &[T]) -> Option<T> {
        self.draws.borrow_mut().pick(items).cloned()
    }

    fn name(&self) -> Value {
        json!(self.pick(NAMES).unwrap_or("Ash"))
    }

    fn size(&self) -> i32 {
        self.terrain.size
    }

    fn terrain_at(&self, (x, y): (i32, i32)) -> Option<u8> {
        let s = self.size();
        (0..s).contains(&x).then_some(())?;
        (0..s).contains(&y).then_some(())?;
        self.terrain.tiles.get((y * s + x) as usize).copied()
    }

    fn covers(&self, b: &Building, (x, y): (i32, i32)) -> bool {
        covers(footprint(b), x, y, self.size())
    }

    /// The realm's living residents that can act, the drawn one first.
    fn mine(&self) -> Vec<&'a Resident> {
        let mut v: Vec<&'a Resident> = self
            .world
            .residents
            .iter()
            .filter(|r| r.owner.as_deref() == Some(self.realm) && !is_down(r.down_until))
            .collect();
        v.sort_by_key(|r| r.id != self.me.id);
        v
    }

    fn grown(&self, r: &Resident) -> bool {
        can_work(r.born_at, self.world.tick as f64)
    }

    /// One of the realm's residents for which `fits` holds, the drawn one when it does.
    fn mine_where(&self, fits: impl Fn(&Gen, &Resident) -> bool) -> Option<&'a Resident> {
        let all = self.mine();
        let fitting: Vec<&'a Resident> = all.into_iter().filter(|r| fits(self, r)).collect();
        if fitting.first().is_some_and(|r| r.id == self.me.id) && self.chance(0.5) {
            return fitting.first().copied();
        }
        self.pick(&fitting)
    }

    /// The fields with `residentId` set to `r`'s (the drawn resident's when none fits).
    fn for_r(&self, r: Option<&Resident>, rest: Value) -> Map<String, Value> {
        let mut m = obj(rest);
        m.insert("residentId".into(), json!(r.map_or(&self.me.id, |r| &r.id)));
        m
    }

    fn me_tile(&self) -> (i32, i32) {
        r_tile(self.me)
    }

    /// A tile near `at`, by up to `reach` each way, on the map.
    fn near(&self, at: (i32, i32), reach: i64) -> (i32, i32) {
        let s = i64::from(self.size());
        let x = (i64::from(at.0) + self.between(-reach, reach)).clamp(0, s - 1);
        let y = (i64::from(at.1) + self.between(-reach, reach)).clamp(0, s - 1);
        (x as i32, y as i32)
    }

    /// Where something of the world is, near which a walk ends: anything with a place.
    fn somewhere(&self) -> (i32, i32) {
        let w = self.world;
        let lists: [Vec<(i32, i32)>; 6] = [
            w.buildings.iter().filter(|b| b.kind != BuildingKind::Wall).map(b_tile).collect(),
            w.residents.iter().map(r_tile).collect(),
            w.horses.iter().map(|h| tile(h.x, h.y)).collect(),
            w.carriages.iter().map(|c| tile(c.x, c.y)).collect(),
            w.siege_machines.iter().map(|m| tile(m.x, m.y)).collect(),
            w.vessels.iter().map(|v| tile(v.x, v.y)).collect(),
        ];
        let list = self.draws.borrow_mut().below(lists.len());
        let at = self.pick(&lists[list]).unwrap_or_else(|| self.me_tile());
        self.near(at, 2)
    }

    fn xy(&self, at: (i32, i32)) -> Value {
        json!({ "x": at.0, "y": at.1 })
    }

    fn realm_cities(&self, realm: &str) -> Vec<&'a str> {
        self.world
            .cities
            .iter()
            .filter(|c| c.realm_id.as_deref() == Some(realm))
            .map(|c| c.id.as_str())
            .collect()
    }

    fn my_city(&self) -> Value {
        let cities = self.realm_cities(self.realm);
        json!(self.pick(&cities).unwrap_or("nowhere"))
    }

    /// Another Player's realm.
    fn other_realm(&self) -> Option<&'a str> {
        let others: Vec<&'a str> =
            self.world.realms.iter().map(|r| r.id.as_str()).filter(|r| *r != self.realm).collect();
        self.pick(&others)
    }

    fn other_city(&self) -> Value {
        let other = self.other_realm().unwrap_or("nobody");
        let cities = self.realm_cities(other);
        json!(self.pick(&cities).unwrap_or("nowhere"))
    }

    /// The NPC cities (no realm, not the Trade Org's).
    fn npc_cities(&self) -> Vec<&'a str> {
        self.world
            .cities
            .iter()
            .filter(|c| c.realm_id.is_none() && c.trade_org.is_none())
            .map(|c| c.id.as_str())
            .collect()
    }

    /// Buildings of `kind` of the cities `cities`.
    fn buildings_of(&self, kind: BuildingKind, cities: &[&str]) -> Vec<&'a Building> {
        self.world
            .buildings
            .iter()
            .filter(|b| b.kind == kind && b.site.is_none())
            .filter(|b| b.city_id.as_deref().is_some_and(|c| cities.contains(&c)))
            .collect()
    }

    fn my_buildings(&self, kind: BuildingKind) -> Vec<&'a Building> {
        let cities = self.realm_cities(self.realm);
        self.buildings_of(kind, &cities)
    }

    fn my_storage(&self) -> Value {
        let s = self.my_buildings(BuildingKind::Storage);
        json!(self.pick(&s).map_or("nowhere", |b| b.id.as_str()))
    }

    /// A resident of the realm standing on one of `places`, and that place.
    fn on_one_of(&self, places: &[&'a Building]) -> (Option<&'a Resident>, Option<&'a Building>) {
        let places: Vec<&'a Building> = places.to_vec();
        let r = self.mine_where(|g, r| places.iter().any(|b| g.covers(b, r_tile(r))));
        let place = r.and_then(|r| places.iter().copied().find(|b| self.covers(b, r_tile(r))));
        (r, place.or_else(|| self.draws.borrow_mut().pick(&places).copied()))
    }

    /// The finished warehouses the Trade Org trades at.
    fn warehouses(&self) -> Vec<&'a Building> {
        self.world
            .buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::Warehouse && b.site.is_none())
            .filter(|b| {
                crate::queries::warehouse_trade::trading_warehouse_at(self.world, b.x, b.y)
                    .is_some()
            })
            .collect()
    }

    /// A good `r` carries, but food when other goods are there.
    fn carried_good(&self, r: &Resident, but: &[Good]) -> Good {
        let goods: Vec<Good> = r
            .carried
            .iter()
            .filter(|(g, n)| **n >= 1.0 && !but.contains(g))
            .map(|(g, _)| *g)
            .collect();
        self.pick(&goods).unwrap_or(Good::Wood)
    }

    fn priced_good(&self) -> Good {
        self.pick(&csp_shared::goods::PRICED_GOODS).unwrap_or(Good::Wood)
    }

    fn other_good(&self, than: Good) -> Good {
        let goods: Vec<Good> = [Good::Coins, Good::Wood, Good::Food, Good::Stone, Good::Iron]
            .into_iter()
            .filter(|g| *g != than)
            .collect();
        self.pick(&goods).unwrap_or(Good::Coins)
    }

    /// A resident of another organisation in reach of the realm's.
    fn foreign_resident(&self) -> Option<&'a Resident> {
        let mine: Vec<(i32, i32)> = self.mine().iter().map(|r| r_tile(r)).collect();
        let realm = self.realm;
        let others: Vec<&'a Resident> = self
            .world
            .residents
            .iter()
            .filter(|r| r.owner.as_deref() != Some(realm))
            .filter(|r| {
                let at = r_tile(r);
                mine.iter().any(|m| (m.0 - at.0).abs().max((m.1 - at.1).abs()) <= 40)
            })
            .collect();
        self.pick(&others)
    }

    /// The walls, gates and towers of other cities than the realm's.
    fn foreign_walls(&self) -> Vec<&'a Building> {
        let mine = self.realm_cities(self.realm);
        self.world
            .buildings
            .iter()
            .filter(|b| {
                matches!(b.kind, BuildingKind::Wall | BuildingKind::Gate | BuildingKind::Tower)
                    && b.site.is_none()
                    && !b.city_id.as_deref().is_some_and(|c| mine.contains(&c))
            })
            .collect()
    }

    fn army(&self) -> Value {
        let realm = self.realm;
        let armies: Vec<&str> = self
            .world
            .armies
            .iter()
            .filter(|a| a.realm_id == realm)
            .map(|a| a.id.as_str())
            .collect();
        json!(self.pick(&armies).unwrap_or("no-army"))
    }

    fn alliance_of(&self, realm: &str) -> Option<&'a csp_shared::world::Alliance> {
        self.world.alliances.iter().find(|a| a.members.iter().any(|m| m.realm_id == realm))
    }

    /// Some of the realm's grown residents but its Leader, one to three, all of them armed.
    fn some_soldiers(&self) -> Vec<String> {
        let leader = self.leader().map(|r| r.id.clone());
        let fit: Vec<String> = self
            .mine()
            .into_iter()
            .filter(|r| self.grown(r) && Some(&r.id) != leader.as_ref())
            .map(|r| r.id.clone())
            .collect();
        let n = self.between(1, 3) as usize;
        let mut chosen = Vec::new();
        for _ in 0..n {
            if let Some(id) = self.pick(&fit) {
                if !chosen.contains(&id) {
                    chosen.push(id);
                }
            }
        }
        chosen
    }

    fn leader(&self) -> Option<&'a Resident> {
        let realm = self.world.realms.iter().find(|r| r.id == self.realm)?;
        self.world.residents.iter().find(|r| r.id == realm.leader_id)
    }

    /// Goods terms of an offer the realm can make from `storage`: what it holds, for coins or
    /// wood, which the residents placed at the other's storage carry.
    fn offer_terms(&self, storage: Option<&Building>) -> Map<String, Value> {
        let held: Vec<Good> = storage
            .and_then(|b| b.stock.as_ref())
            .map(|s| s.iter().filter(|(_, n)| **n >= 3.0).map(|(g, _)| *g).collect())
            .unwrap_or_default();
        let gives = self.pick(&held).unwrap_or(Good::Food);
        let wants = if gives == Good::Coins { Good::Wood } else { Good::Coins };
        obj(json!({
            "gives": name_of(gives), "givesUnits": self.between(1, 3),
            "wants": name_of(wants), "wantsUnits": self.between(1, 3), "times": self.between(1, 2),
        }))
    }

    /// The tile of a vessel or machine.
    fn sea_near(&self, at: (i32, i32)) -> (i32, i32) {
        for _ in 0..12 {
            let t = self.near(at, 4);
            if self.terrain_at(t) == Some(Terrain::Sea as u8) {
                return t;
            }
        }
        at
    }
}

/// A random step of a queue: an entry of a kind a queue may hold, without its resident, with a
/// duration so that no step waits for ever.
fn queue_steps(g: &mut Gen) -> Value {
    let kinds: Vec<&str> = crate::order_meta::ORDER_METAS
        .iter()
        .filter(|m| m.queue_step)
        .map(|m| m.kind)
        .filter(|k| GENERATORS.iter().any(|(n, _)| n == k) && !matches!(*k, "queue" | "editQueue"))
        .collect();
    let n = g.between(1, 3);
    let steps: Vec<Value> = (0..n)
        .map(|_| {
            let kind = g.pick(&kinds).unwrap_or("walkTo");
            let mut order = make(g, kind);
            order.remove("residentId");
            order.insert("kind".into(), json!(kind));
            let mut step = json!({ "order": order });
            if g.chance(0.8) {
                step["minutes"] = json!(g.between(1, 5));
            }
            step
        })
        .collect();
    json!(steps)
}

/// The fields of a request of `kind` (with `kind` left out), by its entry.
pub fn make(g: &mut Gen, kind: &str) -> Map<String, Value> {
    let make = GENERATORS.iter().find(|(k, _)| *k == kind).map(|(_, m)| *m);
    make.map_or_else(Map::new, |m| m(g))
}

/// Every kind the run gives, and how it makes a request of it. A new order kind needs an entry
/// here: who its request is for (a resident standing where the kind needs) and what its fields
/// name in the world (see the entries of kinds like it). If the world lacks what it needs, add it
/// to `random_orders/world.rs`.
///
/// The entries live in the modules by subject and are joined here in a fixed order: the run draws
/// a kind by its place in this list, so the order is part of what a seed plays.
pub static GENERATORS: &[(&str, Make)] = &joined();

/// The modules' entries, in the order [`GENERATORS`] holds them.
const PARTS: [&[(&str, Make)]; 4] = [moving::MOVING, work::WORK, trade::TRADE, realm::REALM];

const COUNT: usize = {
    let mut n = 0;
    let mut p = 0;
    while p < PARTS.len() {
        n += PARTS[p].len();
        p += 1;
    }
    n
};

/// [`PARTS`] one after the other.
const fn joined() -> [(&'static str, Make); COUNT] {
    let mut all = [PARTS[0][0]; COUNT];
    let mut at = 0;
    let mut p = 0;
    while p < PARTS.len() {
        let mut i = 0;
        while i < PARTS[p].len() {
            all[at] = PARTS[p][i];
            at += 1;
            i += 1;
        }
        p += 1;
    }
    all
}
