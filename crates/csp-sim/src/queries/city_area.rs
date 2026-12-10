//! The city-shape queries (`CONTEXT.md`: City building, City area, Occupying a town hall, House):
//! which city a building belongs to, where a city's area is, its housing, and who occupies its town
//! hall.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::hash::{Hash, Hasher};

use csp_shared::balance::{
    CITY_AREA_MARGIN, CITY_BUILDING_REACH, FOOD_SURPLUS_DAYS, HOUSING_ROOM, OCCUPATION_GAME_DAYS,
};
use csp_shared::footprint::{is_at, near_footprint, squares_near, FOOTPRINT};
use csp_shared::terrain::{wrap, wrap_delta, wrap_distance};
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{
    Building, BuildingKind, City, Good, PunishmentHeading, Resident, TradeOrgCity, WorldState,
};

use super::alliance::allied;
use super::city::{city_food_use, city_residents, town_hall_of};
use super::goods::free_stock;
use super::names::{held, kind_name, placed};
use super::residents::is_armed;
use super::standing::TRADE_ORG;
use crate::world_index::{
    building_index, building_indices_near, buildings_of_city, city_buildings,
};

/// Kinds of city building (`CITY_BUILDINGS`, `CONTEXT.md`: City building): what a city is made
/// of. Farms, workplaces and stables are not.
pub const CITY_BUILDINGS: [BuildingKind; 7] = [
    BuildingKind::TownHall,
    BuildingKind::House,
    BuildingKind::Storage,
    BuildingKind::Warehouse,
    BuildingKind::Wall,
    BuildingKind::Gate,
    BuildingKind::Tower,
];

/// Ticks a city's town hall has to be occupied before it is captured (`OCCUPATION_TICKS`).
pub const OCCUPATION_TICKS: f64 = OCCUPATION_GAME_DAYS * TICKS_PER_GAME_DAY;

/// Whether a building counts toward a city's shape: a finished city building (`isCityBuilding`).
pub fn is_city_building(b: &Building) -> bool {
    CITY_BUILDINGS.contains(&b.kind) && b.site.is_none()
}

/// The number in an entity's id (`idNumber`): `Number` of what follows its leading non-digits,
/// 0 for nothing, NaN when that is no number.
pub fn id_number(id: &str) -> f64 {
    let rest = id.trim_start_matches(|c: char| !c.is_ascii_digit());
    if rest.is_empty() {
        return 0.0;
    }
    rest.parse::<f64>().unwrap_or(f64::NAN)
}

/// A building's north-west tile.
pub fn tile_of(b: &Building) -> (i32, i32) {
    (b.x as i32, b.y as i32)
}

/// The side of a kind's footprint (`FOOTPRINT[kind]`).
pub fn side(kind: BuildingKind) -> i32 {
    static SIDES: std::sync::OnceLock<Vec<i32>> = std::sync::OnceLock::new();
    let of = |k: &BuildingKind| FOOTPRINT.get(kind_name(*k)).expect("every kind has a footprint");
    SIDES.get_or_init(|| BuildingKind::ALL.iter().map(of).collect())[kind as usize]
}

/// Which city each finished city building belongs to (`cityMembership`), building id to city id;
/// a building missing from it belongs to none. A town hall belongs to its own city. Cities grow
/// outward in a chain from their town halls: a building whose footprint comes within
/// `CITY_BUILDING_REACH` of a building already part of a city can join it. Claims are settled
/// nearest town hall first, then the older city, then the claim made first. `size` is the map's.
pub fn city_membership(world: &WorldState, size: i32) -> HashMap<String, String> {
    let ground = Standing::of(world, size, |_| true);
    let all: Vec<u32> = (0..ground.at.len() as u32).collect();
    let id = |i: u32| world.buildings[i as usize].id.clone();
    ground
        .settle(&ground.chained(all))
        .into_iter()
        .filter_map(|(i, c)| Some((id(i), world.cities[c?].id.clone())))
        .collect()
}

/// The city of each city building `which` picks and of everything chained to one, worked out anew:
/// the building's place in `world.buildings` with the city's in `world.cities`.
pub fn membership_around(
    world: &WorldState,
    size: i32,
    which: impl Fn(&Building) -> bool,
) -> Vec<(u32, Option<usize>)> {
    let ground = Standing::of(world, size, |_| true);
    let from = (0..ground.at.len() as u32)
        .filter(|&n| which(&world.buildings[ground.at[n as usize] as usize]))
        .collect();
    ground.settle(&ground.chained(from))
}

/// Whether any of the city's buildings would leave it without the buildings `gone`. Only the land
/// built up around the city is gone through.
pub fn cuts_city(world: &WorldState, city_id: &str, gone: &HashSet<&String>, size: i32) -> bool {
    let ground = Standing::of(world, size, |b| !gone.contains(&b.id));
    let mine: Vec<u32> = (0..ground.at.len() as u32)
        .filter(|&n| {
            world.buildings[ground.at[n as usize] as usize].city_id.as_deref() == Some(city_id)
        })
        .collect();
    let mine_at: HashSet<u32> = mine.iter().map(|&n| ground.at[n as usize]).collect();
    ground
        .settle(&ground.chained(mine))
        .into_iter()
        .any(|(i, c)| mine_at.contains(&i) && c.is_none_or(|c| world.cities[c].id != city_id))
}

/// What a city building is to the cities' shapes, to tell one that changed.
fn shape_key(b: &Building) -> u64 {
    let mut h = rustc_hash::FxHasher::default();
    (&b.id, b.x.to_bits(), b.y.to_bits(), kind_name(b.kind), &b.city_id, &b.realm_id).hash(&mut h);
    h.finish()
}

/// The city buildings and cities as they were when every building's city was last right.
#[derive(Default)]
pub struct Settled {
    size: i32,
    /// Each city building by its key: its corner and its side.
    buildings: rustc_hash::FxHashMap<u64, (i32, i32, i32)>,
    /// Each city's id and its town hall's.
    cities: Vec<(String, String)>,
}

impl Settled {
    /// What is settled now: the caller has put every building in its city.
    pub fn of(world: &WorldState, size: i32) -> Self {
        let city = world.buildings.iter().filter(|b| is_city_building(b));
        Settled {
            size,
            buildings: city
                .map(|b| (shape_key(b), (b.x as i32, b.y as i32, side(b.kind))))
                .collect(),
            cities: world.cities.iter().map(|c| (c.id.clone(), c.town_hall_id.clone())).collect(),
        }
    }

    /// The city of each city building that may have another since, by its place in
    /// `world.buildings` and the city's in `world.cities`: those chained to one that came, went or
    /// changed. Every other is in the city it was in.
    pub fn changes(&self, world: &WorldState, size: i32) -> Vec<(u32, Option<usize>)> {
        let ground = Standing::of(world, size, |_| true);
        let same_cities = self.cities.len() == world.cities.len()
            && self
                .cities
                .iter()
                .zip(&world.cities)
                .all(|(s, c)| s.0 == c.id && s.1 == c.town_hall_id);
        // The halls of cities that are not as they were.
        let mut halls: HashSet<&str> = HashSet::new();
        if !same_cities {
            let had: HashSet<(&str, &str)> =
                self.cities.iter().map(|(c, h)| (c.as_str(), h.as_str())).collect();
            let has: HashSet<(&str, &str)> =
                world.cities.iter().map(|c| (c.id.as_str(), c.town_hall_id.as_str())).collect();
            halls.extend(had.symmetric_difference(&has).map(|(_, hall)| *hall));
        }
        let mut from: Vec<u32> = Vec::new();
        let mut stay: rustc_hash::FxHashSet<u64> = rustc_hash::FxHashSet::default();
        for (n, &i) in ground.at.iter().enumerate() {
            let b = &world.buildings[i as usize];
            let key = shape_key(b);
            let was = size == self.size && self.buildings.contains_key(&key);
            if was {
                stay.insert(key);
            }
            if !was || (b.kind == BuildingKind::TownHall && halls.contains(b.id.as_str())) {
                from.push(n as u32);
            }
        }
        if stay.len() < self.buildings.len() {
            for (_, &(x, y, side)) in self.buildings.iter().filter(|(k, _)| !stay.contains(k)) {
                ground.near(x, y, side, |n| from.push(n));
            }
        }
        ground.settle(&ground.chained(from))
    }
}

/// The finished city buildings by where they stand.
struct Standing<'w> {
    world: &'w WorldState,
    size: i32,
    /// Where each is in `world.buildings`, in its order.
    at: Vec<u32>,
    /// Each one's corner and side.
    spots: Vec<(i32, i32, i32)>,
    cell: i32,
    cells: i32,
    /// Where each square's buildings begin in `sorted`, one more than there are squares.
    starts: Vec<u32>,
    sorted: Vec<u32>,
}

impl<'w> Standing<'w> {
    fn of(world: &'w WorldState, size: i32, counts: impl Fn(&Building) -> bool) -> Self {
        let mut at: Vec<u32> = crate::world_index::buildings_of_kinds(world, &CITY_BUILDINGS)
            .filter(|(_, b)| is_city_building(b) && counts(b))
            .map(|(i, _)| i as u32)
            .collect();
        at.sort_unstable();
        let spots: Vec<(i32, i32, i32)> = at
            .iter()
            .map(|&i| &world.buildings[i as usize])
            .map(|b| (b.x as i32, b.y as i32, side(b.kind)))
            .collect();
        let widest = csp_shared::footprint::LARGEST_SIDE;
        let cell = CITY_BUILDING_REACH as i32 + widest;
        let cells = 1.max(size / cell);
        let mut out = Standing {
            world,
            size,
            at,
            spots,
            cell,
            cells,
            starts: vec![0; (cells * cells + 1) as usize],
            sorted: Vec::new(),
        };
        let keys: Vec<usize> = out
            .spots
            .iter()
            .map(|&(x, y, _)| (out.square(y) * cells + out.square(x)) as usize)
            .collect();
        for &k in &keys {
            out.starts[k + 1] += 1;
        }
        for k in 1..out.starts.len() {
            out.starts[k] += out.starts[k - 1];
        }
        let mut next = out.starts.clone();
        out.sorted = vec![0; keys.len()];
        for (n, &k) in keys.iter().enumerate() {
            out.sorted[next[k] as usize] = n as u32;
            next[k] += 1;
        }
        out
    }

    fn square(&self, v: i32) -> i32 {
        (self.cells - 1).min(wrap(v, self.size) / self.cell)
    }

    /// Goes through the city buildings within reach of a footprint, itself among them.
    fn near(&self, x: i32, y: i32, side: i32, mut each: impl FnMut(u32)) {
        let around = |v: i32| {
            let s = self.square(v);
            let mut out = [s; 3];
            let mut n = 0;
            for d in [-1, 0, 1] {
                let v = (s + d).rem_euclid(self.cells);
                if !out[..n].contains(&v) {
                    out[n] = v;
                    n += 1;
                }
            }
            (out, n)
        };
        let ((rows, r), (columns, c)) = (around(y), around(x));
        let reach = CITY_BUILDING_REACH as i32;
        for row in &rows[..r] {
            for column in &columns[..c] {
                let k = (row * self.cells + column) as usize;
                for &n in &self.sorted[self.starts[k] as usize..self.starts[k + 1] as usize] {
                    if squares_near((x, y, side), self.spots[n as usize], reach, self.size) {
                        each(n);
                    }
                }
            }
        }
    }

    /// `from` and every building chained to one of them, whichever city's: what stands elsewhere
    /// has no say in their city, nor they in its.
    fn chained(&self, from: Vec<u32>) -> Vec<u32> {
        let mut seen = vec![false; self.at.len()];
        let mut out: Vec<u32> = Vec::new();
        for n in from {
            if !std::mem::replace(&mut seen[n as usize], true) {
                out.push(n);
            }
        }
        let mut next = 0;
        while next < out.len() {
            let (x, y, side) = self.spots[out[next] as usize];
            next += 1;
            self.near(x, y, side, |n| {
                if !std::mem::replace(&mut seen[n as usize], true) {
                    out.push(n);
                }
            });
        }
        out
    }

    /// The city of each of `among`, all the buildings of whole chains ([`Self::chained`]), by its
    /// place in `world.buildings` and the city's in `world.cities`.
    fn settle(&self, among: &[u32]) -> Vec<(u32, Option<usize>)> {
        let world = self.world;
        const NOT_HERE: u32 = u32::MAX;
        const NOBODY: u32 = u32::MAX - 1;
        let mut of: Vec<u32> = vec![NOT_HERE; self.at.len()];
        for &n in among {
            of[n as usize] = NOBODY;
        }
        // A `Map` keyed by city id: the first city keeps its place, a later one of the same id its
        // hall.
        let mut halls: Vec<(usize, u32)> = Vec::new();
        let mut place: HashMap<&str, usize> = HashMap::new();
        for (c, city) in world.cities.iter().enumerate() {
            let hall = building_index(world, &city.town_hall_id);
            let Some(n) = hall.and_then(|i| self.at.binary_search(&(i as u32)).ok()) else {
                continue;
            };
            match place.get(city.id.as_str()) {
                Some(&h) => halls[h].1 = n as u32,
                None => {
                    place.insert(&city.id, halls.len());
                    halls.push((c, n as u32));
                }
            }
        }
        halls.retain(|(_, n)| of[*n as usize] != NOT_HERE);
        let ages: Vec<f64> = halls.iter().map(|(c, _)| id_number(&world.cities[*c].id)).collect();
        let mut claims: BinaryHeap<Claim> = BinaryHeap::new();
        let mut made = 0u64;
        // The buildings each city has claimed: a claim made again would never settle first.
        let mut claimed: rustc_hash::FxHashSet<(u32, u32)> = rustc_hash::FxHashSet::default();
        let mut near: Vec<(i32, i32, u32)> = Vec::new();
        let mut claim = |from: u32, h: u32, of: &[u32], claims: &mut BinaryHeap<Claim>| {
            let (x, y, side) = self.spots[from as usize];
            near.clear();
            self.near(x, y, side, |n| {
                let hall =
                    world.buildings[self.at[n as usize] as usize].kind == BuildingKind::TownHall;
                if n != from && !hall {
                    let (nx, ny, _) = self.spots[n as usize];
                    near.push((wrap_delta(y, ny, self.size), wrap_delta(x, nx, self.size), n));
                }
            });
            // In the order of their tiles from it.
            near.sort_unstable();
            let (hx, hy, _) = self.spots[halls[h as usize].1 as usize];
            for &(_, _, b) in &near {
                if of[b as usize] != NOBODY || !claimed.insert((h, b)) {
                    continue;
                }
                let (bx, by, _) = self.spots[b as usize];
                let d = wrap_distance(self.size, (hx, hy), (bx, by));
                claims.push(Claim { b, city: h, d, age: ages[h as usize], seq: made });
                made += 1;
            }
        };
        for (h, (_, hall)) in halls.iter().enumerate() {
            of[*hall as usize] = h as u32;
        }
        for (h, (_, hall)) in halls.iter().enumerate() {
            claim(*hall, h as u32, &of, &mut claims);
        }
        while let Some(next) = claims.pop() {
            if of[next.b as usize] != NOBODY {
                continue;
            }
            of[next.b as usize] = next.city;
            claim(next.b, next.city, &of, &mut claims);
        }
        among
            .iter()
            .map(|&n| {
                let h = of[n as usize];
                (self.at[n as usize], (h != NOBODY).then(|| halls[h as usize].0))
            })
            .collect()
    }
}

/// A claim of a city on a building, yet to be settled: both by their place in the lists of
/// `Standing::settle`.
struct Claim {
    b: u32,
    city: u32,
    d: f64,
    age: f64,
    seq: u64,
}

impl Claim {
    /// `before(p, q)` of the TypeScript heap: nearer hall, then older city, then made first.
    fn before(&self, q: &Claim) -> bool {
        self.d < q.d
            || (self.d == q.d && (self.age < q.age || (self.age == q.age && self.seq < q.seq)))
    }
}

impl PartialEq for Claim {
    fn eq(&self, other: &Self) -> bool {
        self.seq == other.seq
    }
}

impl Eq for Claim {}

impl PartialOrd for Claim {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Claim {
    /// The heap pops its greatest, so the claim to settle first is the greatest.
    fn cmp(&self, other: &Self) -> Ordering {
        if self.before(other) {
            Ordering::Greater
        } else if other.before(self) {
            Ordering::Less
        } else {
            other.seq.cmp(&self.seq)
        }
    }
}

/// Whether a tile lies in a city's area (`inCityArea`): within `CITY_AREA_MARGIN` of the
/// footprint of one of its finished city buildings, the footprints included.
pub fn in_city_area(world: &WorldState, city_id: &str, x: f64, y: f64, size: i32) -> bool {
    near_city_area(world, city_id, x, y, 0.0, size)
}

/// Whether a tile lies in a city's area or within `tiles` of it (`nearCityArea`).
pub fn near_city_area(
    world: &WorldState,
    city_id: &str,
    x: f64,
    y: f64,
    tiles: f64,
    size: i32,
) -> bool {
    let reach = (CITY_AREA_MARGIN + tiles) as i32;
    buildings_of_city(world, city_id).any(|(_, b)| {
        is_city_building(b) && near_footprint(placed(b), (x as i32, y as i32), reach, size)
    })
}

/// The ids of the cities whose area the tile lies in (`cityIdsAt`), in the order of their first
/// building.
pub fn city_ids_at(world: &WorldState, x: f64, y: f64, size: i32) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    let near = |b: &Building| {
        is_city_building(b)
            && near_footprint(placed(b), (x as i32, y as i32), CITY_AREA_MARGIN as i32, size)
    };
    for i in building_indices_near(world, (x as i32, y as i32), CITY_AREA_MARGIN as i32, size, near)
    {
        let Some(c) = &world.buildings[i].city_id else { continue };
        if !ids.contains(c) {
            ids.push(c.clone());
        }
    }
    ids
}

/// Every tile in a city's area (`cityAreaTiles`), each once, in the order the TypeScript set
/// holds them.
pub fn city_area_tiles(world: &WorldState, city_id: &str, size: i32) -> Vec<(i32, i32)> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let m = CITY_AREA_MARGIN as i32;
    for b in city_buildings(world, city_id).filter(|b| is_city_building(b)) {
        let s = side(b.kind);
        let (bx, by) = tile_of(b);
        for dy in -m..s + m {
            for dx in -m..s + m {
                let t = (wrap(bx + dx, size), wrap(by + dy, size));
                if seen.insert(t) {
                    out.push(t);
                }
            }
        }
    }
    out
}

/// How many residents a city's finished buildings house (`housingRoom`).
pub fn housing_room(world: &WorldState, city_id: &str) -> f64 {
    buildings_of_city(world, city_id)
        .filter(|(_, b)| crate::ruins::standing(b))
        .fold(0.0, |room, (_, b)| room + HOUSING_ROOM.get(kind_name(b.kind)).unwrap_or(0.0))
}

/// A city's free housing (`freeHousing`): its room minus its residents. Can be below 0.
pub fn free_housing(world: &WorldState, city_id: &str) -> f64 {
    housing_room(world, city_id) - city_residents(world, city_id).len() as f64
}

/// Whether a realm stands with a city in a fight over it (`onCitySide`): the city's own realm or
/// an ally. An NPC city has nobody on its side but its own residents.
fn on_city_side(world: &WorldState, city: &City, realm_id: &str) -> bool {
    city.realm_id.as_deref().is_some_and(|own| allied(world, own, realm_id))
}

/// Whether a resident is one of a city's defenders (`defendsCity`): armed, standing in its area,
/// and on its side: of its realm or an allied one, or for an NPC city one of its own residents.
pub fn defends_city(world: &WorldState, city: &City, r: &Resident, size: i32) -> bool {
    let side = match &r.owner {
        None => city.realm_id.is_none() && r.city_id.as_deref() == Some(city.id.as_str()),
        Some(owner) => on_city_side(world, city, owner),
    };
    side && is_armed(r) && in_city_area(world, &city.id, r.x, r.y, size)
}

/// Whether the resident is hired by the Trade Organization under a started contract.
fn hired_by_trade_org(world: &WorldState, id: &str) -> bool {
    world.contracts.iter().any(|c| {
        c.started_at.is_some() && c.hirer_id == TRADE_ORG && c.resident_ids.iter().any(|x| x == id)
    })
}

/// The soldiers of the Trade Organization's army come to take `city` (`cityTakers`): on their way
/// there or at it, for a debt the city's Organization still owes.
pub fn city_takers(world: &WorldState, city: &City) -> HashSet<String> {
    let org = city.realm_id.as_deref().unwrap_or(&city.id);
    let mut takers = HashSet::new();
    for p in &world.punishments {
        if p.takes != Some(true)
            || p.heading != PunishmentHeading::Out
            || p.city_id != city.id
            || p.culprit_org != org
        {
            continue;
        }
        if !world.debts.iter().any(|d| d.org == org) {
            continue;
        }
        takers.extend(p.members.iter().map(|m| m.resident_id.clone()));
    }
    takers
}

/// Who occupies a city's town hall right now (`occupationOf`): the realm, and the indices of the
/// residents occupying it.
fn occupation_of(world: &WorldState, city: &City, size: i32) -> Option<(String, Vec<usize>)> {
    let hall = town_hall_of(world, city)?;
    let takers = city_takers(world, city);
    let mut occupier: Option<String> = None;
    let mut residents = Vec::new();
    let hall_at = (hall.x as i32, hall.y as i32);
    let side = csp_shared::footprint::LARGEST_SIDE;
    let here = crate::crowd::held_near(world, hall_at, side, size).unwrap_or_else(|| {
        // Whoever stands at the hall of a city that is awake is awake with it.
        if crate::awake::rests(world, &city.id) {
            (0..world.residents.len()).collect()
        } else {
            crate::awake::resident_indices(world).collect()
        }
    });
    for i in here {
        let r = &world.residents[i];
        // Where they stand first: few are at the hall, and whether one is armed takes longer.
        if !is_at((r.x as i32, r.y as i32), placed(hall), size) || !is_armed(r) {
            continue;
        }
        if defends_city(world, city, r, size) {
            return None;
        }
        let for_trade_org = hired_by_trade_org(world, &r.id);
        if for_trade_org && city.trade_org == Some(TradeOrgCity::Hq) {
            return None;
        }
        // An NPC city's soldiers marching on it hold it for their city (`CONTEXT.md`: Retaliating).
        let realm = if takers.contains(&r.id) {
            Some(TRADE_ORG.to_string())
        } else {
            r.owner.clone().or_else(|| {
                crate::npc_retaliate::marching_for(world, &r.id, r.city_id.as_deref())
                    .filter(|c| *c != city.id)
            })
        };
        let Some(realm) = realm else { continue };
        if for_trade_org || (realm != TRADE_ORG && on_city_side(world, city, &realm)) {
            continue;
        }
        if occupier.as_ref().is_some_and(|o| *o != realm) {
            return None;
        }
        occupier = Some(realm);
        residents.push(i);
    }
    occupier.map(|o| (o, residents))
}

/// The realm occupying a city's town hall (`occupierOf`), if any: armed residents of exactly one
/// realm not on the city's side stand on the hall's footprint, and no defender does.
pub fn occupier_of(world: &WorldState, city: &City, size: i32) -> Option<String> {
    occupation_of(world, city, size).map(|o| o.0)
}

/// The indices of the armed residents occupying a city's town hall (`occupiersOf`).
pub fn occupiers_of(world: &WorldState, city: &City, size: i32) -> Vec<usize> {
    occupation_of(world, city, size).map_or_else(Vec::new, |o| o.1)
}

/// Whether `r` is someone occupying `city`'s town hall (`standsOccupying`): armed, on its
/// footprint, and one who could hold it.
pub fn stands_occupying(world: &WorldState, city: &City, r: &Resident, size: i32) -> bool {
    let Some(hall) = town_hall_of(world, city) else { return false };
    if !is_armed(r)
        || !is_at((r.x as i32, r.y as i32), placed(hall), size)
        || defends_city(world, city, r, size)
    {
        return false;
    }
    !hired_by_trade_org(world, &r.id)
        && (r.owner.is_some()
            || city_takers(world, city).contains(&r.id)
            || crate::npc_retaliate::marching_for(world, &r.id, r.city_id.as_deref()).is_some())
}

/// Food in a city's storages, but for what is set aside for offers (`storedFood`).
pub fn stored_food(world: &WorldState, city_id: &str) -> f64 {
    city_buildings(world, city_id)
        .filter(|b| b.kind == BuildingKind::Storage && b.site.is_none())
        .fold(0.0, |food, b| food + held(&free_stock(world, &b.id, b.stock.as_ref()), Good::Food))
}

/// Food all of a city's residents eat in `FOOD_SURPLUS_DAYS` game days (`surplusFoodLine`).
pub fn surplus_food_line(world: &WorldState, city: &City) -> f64 {
    city_food_use(world, city, FOOD_SURPLUS_DAYS)
}

/// Whether a city has a food surplus (`hasFoodSurplus`): its storages hold more Food than all its
/// residents eat in `FOOD_SURPLUS_DAYS` game days.
pub fn has_food_surplus(world: &WorldState, city: &City) -> bool {
    stored_food(world, &city.id) > surplus_food_line(world, city)
}

/// The cities whose area the tile lies in (`citiesAt`), by index.
pub fn cities_at(world: &WorldState, x: f64, y: f64, size: i32) -> Vec<usize> {
    (0..world.cities.len())
        .filter(|&i| in_city_area(world, &world.cities[i].id, x, y, size))
        .collect()
}

/// Ticks left before the occupation of a city's town hall captures it (`occupationTicksLeft`).
pub fn occupation_ticks_left(world: &WorldState, city: &City) -> Option<f64> {
    city.occupation.as_ref().map(|o| 0f64.max(o.since + OCCUPATION_TICKS - world.tick as f64))
}
