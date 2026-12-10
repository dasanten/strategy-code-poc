//! Which tiles, buildings and people are in the reach of a city (`CONTEXT.md`: Reach), and which
//! city a Player may watch (Watching).
//!
//! A city's reach is its City area and the **grounds** of its workplaces a short walk beyond it
//! (`CITY_REACH_WALK`): each one's footprint and `CITY_AREA_MARGIN` tiles around it. The land
//! between the two is nobody's reach: a stranger on it meets nobody. The city's own residents,
//! horses and carriages are in its reach on it too, as that is their walk to work.
//!
//! No tile and no workplace is in two reaches. Where two could have it, a City area goes before a
//! workplace's grounds, then the nearer building's city, then the older city (`CONTEXT.md`: City
//! building breaks its ties the same way). A workplace on a city's books (a farm laid out for it,
//! an NPC city's `workplaceIds`) gives grounds to that city only.

use std::collections::HashMap;

use csp_shared::balance::{CITY_AREA_MARGIN, CITY_REACH_WALK, REST_WAKE_MARGIN};
use csp_shared::footprint::{footprint_tiles, LARGEST_SIDE};
use csp_shared::terrain::{wrap, wrap_delta};
use csp_shared::world::{Building, BuildingKind, WorldState};
use rustc_hash::FxHashMap;

use super::alliance::allied;
use super::city_area::{id_number, is_city_building, side};
use super::names::placed;
use super::territory::city_organization;
use crate::ruins::standing;

/// How far around a building its city's area or grounds reach.
const MARGIN: i32 = CITY_AREA_MARGIN as i32;
/// How far from a city building a workplace of its city's reach lies at most.
const WALK: i32 = (CITY_AREA_MARGIN + CITY_REACH_WALK) as i32;
/// How far from a place of a city's reach a traveller wakes it (`CONTEXT.md`: Waking).
const NEAR: i32 = (CITY_AREA_MARGIN + REST_WAKE_MARGIN) as i32;
/// The side of a square of the fine grid, which answers for one tile.
const FINE: i32 = 16;

/// Whether the home routine of a city (`CONTEXT.md`: Home routine) goes out to work at `b`: a
/// finished workplace, stable or training ground, no ruin. A haven isn't one: whoever leaves
/// from it travels.
fn is_place_of_work(b: &Building) -> bool {
    let work = matches!(b.kind, BuildingKind::Stable | BuildingKind::TrainingGround)
        || b.kind.spec().workplace.is_some();
    work && standing(b)
}

/// Whether a building has surroundings in a city's reach at all, its own city's or the nearest's.
pub(crate) fn has_surroundings(b: &Building) -> bool {
    is_city_building(b) || is_place_of_work(b)
}

/// A building whose surroundings are in a city's reach.
#[derive(Debug, Clone, Copy)]
struct Place {
    /// Its city's place in [`Reaches::cities`].
    city: u32,
    x: i32,
    y: i32,
    side: i32,
    /// A city building, so its surroundings are City area.
    area: bool,
}

impl Place {
    /// The steps to a tile, the longer of both directions: 0 on it.
    fn gap(&self, x: i32, y: i32, size: i32) -> i32 {
        along(self.x, self.side, x, 1, size).max(along(self.y, self.side, y, 1, size))
    }
}

/// The steps between a stretch of `sa` tiles from `a` and one of `sb` tiles from `b`, along one
/// direction, the short way round.
fn along(a: i32, sa: i32, b: i32, sb: i32, size: i32) -> i32 {
    let d = wrap_delta(a, b, size);
    if d < 0 {
        (-d - (sb - 1)).max(0)
    } else {
        (d - (sa - 1)).max(0)
    }
}

/// No city, in `Reaches::of_building`.
const NOBODY: u32 = u32::MAX;

/// Places by square of the map.
#[derive(Debug, Default)]
struct Grid {
    size: i32,
    cell: i32,
    across: i32,
    /// Where each square's places begin in `places`, one more than there are squares.
    starts: Vec<u32>,
    places: Vec<u32>,
}

impl Grid {
    /// The `places`, each in every square its footprint grown by `margin` touches.
    fn of(size: i32, cell: i32, places: &[Place], margin: i32) -> Self {
        let across = 1.max(size / cell);
        let mut out = Grid { size, cell, across, ..Grid::default() };
        let mut starts = vec![0u32; (across * across + 1) as usize];
        for p in places {
            out.touched(p, margin, |k| starts[k + 1] += 1);
        }
        for k in 1..starts.len() {
            starts[k] += starts[k - 1];
        }
        let mut next = starts.clone();
        let mut sorted = vec![0u32; starts.last().map_or(0, |n| *n as usize)];
        for (at, p) in places.iter().enumerate() {
            out.touched(p, margin, |k| {
                sorted[next[k] as usize] = at as u32;
                next[k] += 1;
            });
        }
        out.starts = starts;
        out.places = sorted;
        out
    }

    fn square(&self, v: i32) -> i32 {
        (self.across - 1).min(wrap(v, self.size) / self.cell)
    }

    /// Goes through the squares a place's footprint grown by `margin` touches, each once.
    fn touched(&self, p: &Place, margin: i32, mut each: impl FnMut(usize)) {
        let spread = |from: i32| {
            let mut out = [0; 8];
            let mut n = 0;
            let last = from + p.side + margin - 1;
            for v in (from - margin..last).step_by(self.cell as usize).chain([last]) {
                let s = self.square(v);
                if !out[..n].contains(&s) {
                    out[n] = s;
                    n += 1;
                }
            }
            (out, n)
        };
        let ((rows, r), (columns, c)) = (spread(p.y), spread(p.x));
        for row in &rows[..r] {
            for column in &columns[..c] {
                each((row * self.across + column) as usize);
            }
        }
    }

    /// The places whose surroundings may hold the tile.
    fn at(&self, x: i32, y: i32) -> &[u32] {
        let k = (self.square(y) * self.across + self.square(x)) as usize;
        match (self.starts.get(k), self.starts.get(k + 1)) {
            (Some(&from), Some(&to)) => &self.places[from as usize..to as usize],
            (_, _) => &[],
        }
    }
}

/// The reaches of all cities, worked out from where the buildings stand (`CONTEXT.md`: Reach).
/// Good until a building is finished, torn down, ruined or changes city.
#[derive(Debug, Default)]
pub struct Reaches {
    size: i32,
    /// The ids of the cities with a finished city building, in the order of their first.
    cities: Vec<String>,
    /// How old each city is (`id_number`): the lower the older.
    ages: Vec<f64>,
    /// The city buildings, then the workplaces beyond their area.
    places: Vec<Place>,
    /// The places by the squares their surroundings touch, for one tile's reach.
    around: Grid,
    /// The city buildings by the squares within a walk of them.
    walk: Grid,
    /// The city of each building, by its place in `world.buildings`; `NOBODY` for one that is no place.
    of_building: Vec<u32>,
    /// Where the buildings with surroundings stand in `world.buildings`, in its order.
    with_surroundings: Vec<u32>,
    /// The places by the squares from which somebody wakes their city.
    near: Grid,
}

impl Reaches {
    /// The reaches on a map `size` tiles across.
    pub fn of(world: &WorldState, size: i32) -> Self {
        let mut out = Reaches {
            size,
            of_building: vec![NOBODY; world.buildings.len()],
            ..Reaches::default()
        };
        let mut number: FxHashMap<&str, u32> = FxHashMap::default();
        for (i, b) in world.buildings.iter().enumerate() {
            let Some(city) = b.city_id.as_deref().filter(|_| is_city_building(b)) else { continue };
            let city = *number.entry(city).or_insert_with(|| {
                out.cities.push(city.to_string());
                out.ages.push(id_number(city));
                out.cities.len() as u32 - 1
            });
            out.put(i, b, city, true);
        }
        out.with_surroundings = (0..world.buildings.len() as u32)
            .filter(|&i| has_surroundings(&world.buildings[i as usize]))
            .collect();
        // So far there are only the city buildings.
        out.walk = Grid::of(size, WALK + LARGEST_SIDE, &out.places, WALK);
        // An NPC city's workplaces on its books.
        let mut books: HashMap<&str, &str> = HashMap::new();
        for c in &world.cities {
            for id in c.workplace_ids.iter().flatten() {
                books.entry(id.as_str()).or_insert(c.id.as_str());
            }
        }
        for (i, b) in world.buildings.iter().enumerate() {
            if !is_place_of_work(b) {
                continue;
            }
            let books = b.city_id.as_deref().or_else(|| books.get(b.id.as_str()).copied());
            // On the books of a city without a city building: in nobody's reach.
            let only = books.map(|c| number.get(c).copied());
            if only == Some(None) {
                continue;
            }
            if let Some(city) = out.nearest(b, only.flatten()) {
                out.put(i, b, city, false);
            }
        }
        out.around = Grid::of(size, FINE, &out.places, MARGIN);
        out.near = Grid::of(size, NEAR + LARGEST_SIDE, &out.places, NEAR);
        out
    }

    /// Follows `world.buildings` to where its buildings stand now, when only others came and went
    /// than those with surroundings in a reach: no reach changed, only the places in the list.
    pub(crate) fn renumber(&mut self, world: &WorldState) {
        let had = std::mem::take(&mut self.with_surroundings);
        let mut of_building = vec![NOBODY; world.buildings.len()];
        // all: where each building is in the list.
        let now = world.buildings.iter().enumerate().filter(|(_, b)| has_surroundings(b));
        for ((i, _), was) in now.zip(had) {
            of_building[i] = self.of_building[was as usize];
            self.with_surroundings.push(i as u32);
        }
        self.of_building = of_building;
    }

    fn put(&mut self, building: usize, b: &Building, city: u32, area: bool) {
        let place = Place { city, x: b.x as i32, y: b.y as i32, side: side(b.kind), area };
        self.of_building[building] = city;
        self.places.push(place);
    }

    /// The city a workplace is a short walk from at most, the nearest, then the oldest; only
    /// `only`, if one is named.
    fn nearest(&self, b: &Building, only: Option<u32>) -> Option<u32> {
        let (x, y, s) = (b.x as i32, b.y as i32, side(b.kind));
        // A footprint is far smaller than a square, but may lie over the edge of one.
        let end = |v: i32| if self.walk.square(v + s - 1) == self.walk.square(v) { 1 } else { 2 };
        let corners = [(x, y), (x + s - 1, y), (x, y + s - 1), (x + s - 1, y + s - 1)];
        let (across, down) = (end(x), end(y));
        let squares = corners.iter().enumerate().filter(|(n, _)| n % 2 < across && n / 2 < down);
        let near = squares.flat_map(|(_, &(cx, cy))| self.walk.at(cx, cy)).filter_map(|&at| {
            let p = &self.places[at as usize];
            let gap = along(p.x, p.side, x, s, self.size).max(along(p.y, p.side, y, s, self.size));
            (gap <= WALK && only.is_none_or(|c| c == p.city)).then_some((gap, p.city))
        });
        self.first(near)
    }

    /// The city that comes first by distance, then age, then the order of their buildings.
    fn first(&self, near: impl Iterator<Item = (i32, u32)>) -> Option<u32> {
        near.min_by(|a, b| {
            let age = |c: u32| self.ages[c as usize];
            a.0.cmp(&b.0).then(age(a.1).total_cmp(&age(b.1))).then(a.1.cmp(&b.1))
        })
        .map(|(_, city)| city)
    }

    fn id(&self, city: u32) -> &str {
        &self.cities[city as usize]
    }

    /// The city whose reach tile (x, y) lies in, if any.
    pub fn city_at(&self, x: i32, y: i32) -> Option<&str> {
        let near = |area: bool| {
            self.around.at(x, y).iter().filter_map(move |&at| {
                let p = &self.places[at as usize];
                let gap = p.gap(x, y, self.size);
                (p.area == area && gap <= MARGIN).then_some((gap, p.city))
            })
        };
        self.first(near(true)).or_else(|| self.first(near(false))).map(|c| self.id(c))
    }

    /// The cities in whose reach tile (x, y) lies or that are at most `REST_WAKE_MARGIN` tiles
    /// from it, each once.
    pub fn cities_near(&self, x: i32, y: i32) -> Vec<&str> {
        let mut out: Vec<u32> = Vec::new();
        for &at in self.near.at(x, y) {
            let p = &self.places[at as usize];
            if !out.contains(&p.city) && p.gap(x, y, self.size) <= NEAR {
                out.push(p.city);
            }
        }
        out.into_iter().map(|c| self.id(c)).collect()
    }

    /// The city whose reach the building at `index` of `world.buildings` is in: its own for a city
    /// building or a workplace in reach, and for anything else the one its first tile in a reach
    /// lies in, so a road, a site or another realm's building beside the houses is too.
    pub fn city_of_building(&self, world: &WorldState, index: usize) -> Option<&str> {
        let city = self.of_building.get(index).copied().filter(|&c| c != NOBODY);
        if let Some(city) = city {
            return Some(self.id(city));
        }
        let b = world.buildings.get(index)?;
        footprint_tiles(placed(b), self.size).into_iter().find_map(|(x, y)| self.city_at(x, y))
    }

    /// The city whose reach someone or something of city `home` is in on tile (x, y): a resident,
    /// horse or carriage. Where the tile is in no reach, their own city's, if its area is a short
    /// walk off at most: they are on their way between it and a workplace.
    pub fn city_of(&self, home: Option<&str>, x: f64, y: f64) -> Option<&str> {
        let (x, y) = (x as i32, y as i32);
        if let Some(city) = self.city_at(x, y) {
            return Some(city);
        }
        let home = home?;
        self.walk.at(x, y).iter().find_map(|&at| {
            let p = &self.places[at as usize];
            (self.id(p.city) == home && p.gap(x, y, self.size) <= WALK).then(|| self.id(p.city))
        })
    }
}

/// Why a realm's Player can't watch a city (`CONTEXT.md`: Watching, City view), or none: their own
/// cities and their allies' always, another only while it is `in_sight` (asked only then). A city they never heard
/// of gets the same answer as one out of sight.
pub fn watch_problem(
    world: &WorldState,
    realm_id: &str,
    city_id: &str,
    in_sight: impl FnOnce() -> bool,
) -> Option<&'static str> {
    let theirs = || {
        let city = crate::world_index::city_index(world, &city_id[..]).map(|i| &world.cities[i]);
        city.is_some_and(|c| allied(world, realm_id, city_organization(c)))
    };
    if theirs() || in_sight() {
        None
    } else {
        Some(NOT_IN_SIGHT)
    }
}

/// What a Player is told of a city they can't watch.
pub const NOT_IN_SIGHT: &str = "nobody of yours sees this city now";

#[cfg(test)]
mod tests;
