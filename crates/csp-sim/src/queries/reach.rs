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

use crate::world_index::city_by_id;
use std::cell::RefCell;
use std::hash::{Hash, Hasher};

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
        self.between(x, y, 1, size)
    }

    /// The steps to a footprint `s` tiles across.
    fn between(&self, x: i32, y: i32, s: i32, size: i32) -> i32 {
        along(self.x, self.side, x, s, size).max(along(self.y, self.side, y, s, size))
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

/// No city, in `Reaches::of_building`, and no place.
const NOBODY: u32 = u32::MAX;

/// The most places that come before the squares are filled anew: each is looked at wherever
/// somebody asks.
const MORE: usize = 48;

/// A building with surroundings as it was when the reaches were worked out.
#[derive(Debug, Clone, Copy)]
struct Known {
    /// Where it stands in `world.buildings`.
    index: u32,
    /// All that counts for a reach, as one number.
    print: u64,
    /// A city building.
    area: bool,
    /// Its place in `Reaches::places`, `NOBODY` if it is in no reach.
    place: u32,
}

/// The workplaces on an NPC city's books, with their city.
type Books<'w> = FxHashMap<&'w str, &'w str>;

// all: each city's books, resting or not.
fn books_of(world: &WorldState) -> Books<'_> {
    let mut books = Books::default();
    for c in &world.cities {
        for id in c.workplace_ids.iter().flatten() {
            books.entry(id.as_str()).or_insert(c.id.as_str());
        }
    }
    books
}

/// On whose books `b` is, if on any city's.
fn books_city<'w>(b: &'w Building, books: &Books<'w>) -> Option<&'w str> {
    b.city_id.as_deref().or_else(|| books.get(b.id.as_str()).copied())
}

/// Every building with surroundings as it stands now, in no place yet.
// all: what each city reaches, resting or not.
fn known(world: &WorldState, books: &Books) -> Vec<Known> {
    let all = world.buildings.iter().enumerate().filter(|(_, b)| has_surroundings(b));
    all.map(|(i, b)| {
        let area = is_city_building(b);
        let mut h = rustc_hash::FxHasher::default();
        let city = if area { b.city_id.as_deref() } else { books_city(b, books) };
        (&b.id, b.x as i32, b.y as i32, city, b.kind, area).hash(&mut h);
        Known { index: i as u32, print: h.finish(), area, place: NOBODY }
    })
    .collect()
}

/// What came and went between two lists of buildings: where in `now` the new ones are, and in
/// `had` those gone. The rest get their place from `had`. None if it is too much to follow.
fn compared(had: &[Known], now: &mut [Known]) -> Option<(Vec<usize>, Vec<usize>)> {
    const AHEAD: usize = 32;
    let (mut came, mut gone) = (Vec::new(), Vec::new());
    let (mut i, mut j) = (0, 0);
    while i < had.len() || j < now.len() {
        if let (Some(h), Some(n)) = (had.get(i), now.get_mut(j)) {
            if h.print == n.print {
                n.place = h.place;
                (i, j) = (i + 1, j + 1);
                continue;
            }
        }
        if came.len() + gone.len() > MORE {
            return None;
        }
        // How far on, with some gone and some new, the two go on alike.
        let alike = |g: usize, c: usize| match (had.get(i + g), now.get(j + c)) {
            (Some(h), Some(n)) => h.print == n.print,
            (None, None) => i + g == had.len() && j + c == now.len(),
            (_, _) => false,
        };
        let (g, c) =
            (1..=AHEAD).find_map(|d| (0..=d).map(|g| (g, d - g)).find(|&(g, c)| alike(g, c)))?;
        gone.extend(i..i + g);
        came.extend(j..j + c);
        (i, j) = (i + g, j + c);
    }
    Some((came, gone))
}

/// Places by square of the map.
#[derive(Debug, Default, Clone)]
struct Grid {
    size: i32,
    cell: i32,
    across: i32,
    /// Where each square's places begin in `places`, one more than there are squares.
    starts: Vec<u32>,
    places: Vec<u32>,
    /// Those that came since, whatever square they are in.
    more: Vec<u32>,
    /// The only city with places in each square; `NOBODY` with none or several. One of `more`
    /// counts too.
    sole: Vec<u32>,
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
        out.sole = starts
            .windows(2)
            .map(|w| {
                let mut here = sorted[w[0] as usize..w[1] as usize].iter();
                let city = |at: &u32| places[*at as usize].city;
                let first = here.next().map_or(NOBODY, city);
                if here.all(|at| city(at) == first) {
                    first
                } else {
                    NOBODY
                }
            })
            .collect();
        out.starts = starts;
        out.places = sorted;
        out
    }

    /// Takes in places that came since.
    fn add(&mut self, from: u32, places: &[Place], margin: i32) {
        let mut sole = std::mem::take(&mut self.sole);
        for (at, p) in (from..).zip(places) {
            self.more.push(at);
            self.touched(p, margin, |k| {
                if sole[k] != p.city {
                    sole[k] = NOBODY;
                }
            });
        }
        self.sole = sole;
    }

    /// The only city that may have the tile, if there is only one.
    fn sole(&self, x: i32, y: i32) -> Option<u32> {
        let k = (self.square(y) * self.across + self.square(x)) as usize;
        self.sole.get(k).copied().filter(|&c| c != NOBODY)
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
    fn at(&self, x: i32, y: i32) -> impl Iterator<Item = u32> + '_ {
        let k = (self.square(y) * self.across + self.square(x)) as usize;
        let here = match (self.starts.get(k), self.starts.get(k + 1)) {
            (Some(&from), Some(&to)) => &self.places[from as usize..to as usize],
            (_, _) => &[],
        };
        here.iter().chain(&self.more).copied()
    }
}

/// How many tiles' answers [`Reaches::city_at`] keeps before it starts over.
const ASKED_MOST: usize = 100_000;

/// The reaches of all cities, worked out from where the buildings stand (`CONTEXT.md`: Reach).
/// Good until a building is finished, torn down, ruined or changes city; [`Reaches::follow`] then
/// takes over what changed.
#[derive(Debug, Default, Clone)]
pub struct Reaches {
    size: i32,
    /// The ids of the cities with a finished city building, in the order of their first.
    cities: Vec<String>,
    /// Each city's place in `cities`, by its id.
    number: FxHashMap<String, u32>,
    /// How old each city is (`id_number`): the lower the older.
    ages: Vec<f64>,
    /// How many city buildings each has.
    standing: Vec<u32>,
    /// The city buildings and the workplaces near them; of city `NOBODY` one that is gone.
    places: Vec<Place>,
    /// The places by the squares their surroundings touch, for one tile's reach.
    around: Grid,
    /// The city buildings by the squares within a walk of them.
    walk: Grid,
    /// The city of each building, by its place in `world.buildings`; `NOBODY` for one that is no place.
    of_building: Vec<u32>,
    /// The buildings with surroundings, in the order of `world.buildings`.
    with_surroundings: Vec<Known>,
    /// The places by the squares from which somebody wakes their city.
    near: Grid,
    /// How many of the places `around` and `near` hold.
    around_next: usize,
    /// The answers of [`Reaches::city_at`] since the reaches last changed: everyone awake is asked
    /// about several times a tick, mostly where they stood before.
    asked: RefCell<FxHashMap<(i32, i32), u32>>,
}

impl Reaches {
    /// The reaches on a map `size` tiles across.
    pub fn of(world: &WorldState, size: i32) -> Self {
        let mut out = Reaches {
            size,
            of_building: vec![NOBODY; world.buildings.len()],
            ..Reaches::default()
        };
        let books = books_of(world);
        let mut known = known(world, &books);
        for k in known.iter_mut().filter(|k| k.area) {
            let b = &world.buildings[k.index as usize];
            let Some(id) = b.city_id.as_deref() else { continue };
            let city = out.number.get(id).copied().unwrap_or_else(|| {
                let city = out.cities.len() as u32;
                out.cities.push(id.to_string());
                out.ages.push(id_number(id));
                out.standing.push(0);
                out.number.insert(id.to_string(), city);
                city
            });
            k.place = out.put(b, city, true);
            out.standing[city as usize] += 1;
        }
        // So far there are only the city buildings.
        out.walk = Grid::of(size, WALK + LARGEST_SIDE, &out.places, WALK);
        for k in &mut known {
            let b = &world.buildings[k.index as usize];
            if let Some(city) = out.city_of_work(b, &books) {
                k.place = out.put(b, city, false);
            }
        }
        out.around = Grid::of(size, FINE, &out.places, MARGIN);
        out.near = Grid::of(size, NEAR + LARGEST_SIDE, &out.places, NEAR);
        out.around_next = out.places.len();
        out.keep(world, known);
        out
    }

    /// Keeps the buildings with surroundings, and whose each is.
    fn keep(&mut self, world: &WorldState, known: Vec<Known>) {
        self.asked.borrow_mut().clear();
        self.of_building.clear();
        self.of_building.resize(world.buildings.len(), NOBODY);
        for k in known.iter().filter(|k| k.place != NOBODY) {
            self.of_building[k.index as usize] = self.places[k.place as usize].city;
        }
        self.with_surroundings = known;
    }

    /// Takes over the buildings that came, went or changed since: their surroundings, and whose
    /// workplaces near a new or lost city building are. False, and nothing is done, when a city
    /// came or went or too much changed at once: then the reaches are worked out anew.
    pub(crate) fn follow(&mut self, world: &WorldState) -> bool {
        let books = books_of(world);
        let mut known = known(world, &books);
        let Some((came, gone)) = compared(&self.with_surroundings, &mut known) else {
            return false;
        };
        let building = |k: &Known| &world.buildings[k.index as usize];
        let number = |b: &Building| b.city_id.as_deref().map(|id| self.number.get(id).copied());
        let new_city =
            came.iter().map(|&n| &known[n]).any(|k| k.area && number(building(k)) == Some(None));
        if new_city || self.around.more.len() + came.len() > MORE {
            return false;
        }
        // Where a city building came or went.
        let mut areas: Vec<Place> = Vec::new();
        let mut standing = self.standing.clone();
        for &n in &gone {
            let k = self.with_surroundings[n];
            if k.area && k.place != NOBODY {
                let p = self.places[k.place as usize];
                standing[p.city as usize] -= 1;
                areas.push(p);
            }
        }
        for k in came.iter().map(|&n| &known[n]).filter(|k| k.area) {
            if let Some(city) = number(building(k)).flatten() {
                standing[city as usize] += 1;
            }
        }
        if standing.contains(&0) {
            return false;
        }
        for &n in &gone {
            let place = self.with_surroundings[n].place;
            if place != NOBODY {
                self.places[place as usize].city = NOBODY;
            }
        }
        self.standing = standing;
        for &n in &came {
            if !known[n].area {
                continue;
            }
            let b = &world.buildings[known[n].index as usize];
            let city = b.city_id.as_deref().and_then(|id| self.number.get(id).copied());
            let Some(city) = city else { continue };
            known[n].place = self.put(b, city, true);
            self.walk.add(known[n].place, &self.places[known[n].place as usize..], WALK);
            areas.push(self.places[known[n].place as usize]);
        }
        let mut came = came.into_iter().peekable();
        for (n, k) in known.iter_mut().enumerate() {
            let new = came.next_if_eq(&n).is_some();
            if k.area {
                continue;
            }
            let b = &world.buildings[k.index as usize];
            let (x, y, s) = (b.x as i32, b.y as i32, side(b.kind));
            if !new && !areas.iter().any(|p| p.between(x, y, s, self.size) <= WALK) {
                continue;
            }
            let city = self.city_of_work(b, &books);
            if k.place != NOBODY {
                if city == Some(self.places[k.place as usize].city) {
                    continue;
                }
                self.places[k.place as usize].city = NOBODY;
            }
            k.place = city.map_or(NOBODY, |city| self.put(b, city, false));
        }
        let (from, new) = (self.around_next as u32, &self.places[self.around_next..]);
        self.around.add(from, new, MARGIN);
        self.near.add(from, new, NEAR);
        self.around_next = self.places.len();
        self.keep(world, known);
        true
    }

    /// Puts down the surroundings of a building; returns its place in `places`.
    fn put(&mut self, b: &Building, city: u32, area: bool) -> u32 {
        self.places.push(Place { city, x: b.x as i32, y: b.y as i32, side: side(b.kind), area });
        self.places.len() as u32 - 1
    }

    /// Whose reach a place of work is in: none for anything else, or one on the books of a city
    /// without a city building.
    fn city_of_work(&self, b: &Building, books: &Books) -> Option<u32> {
        if !is_place_of_work(b) {
            return None;
        }
        match books_city(b, books) {
            Some(city) => self.nearest(b, Some(*self.number.get(city)?)),
            None => self.nearest(b, None),
        }
    }

    /// The places a square of `grid` holds that are still there.
    fn held<'a>(&'a self, grid: &'a Grid, x: i32, y: i32) -> impl Iterator<Item = &'a Place> {
        grid.at(x, y).map(|at| &self.places[at as usize]).filter(|p| p.city != NOBODY)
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
        let near =
            squares.flat_map(|(_, &(cx, cy))| self.held(&self.walk, cx, cy)).filter_map(|p| {
                let gap = p.between(x, y, s, self.size);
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
        let mut asked = self.asked.borrow_mut();
        if asked.len() >= ASKED_MOST {
            asked.clear();
        }
        let city =
            *asked.entry((x, y)).or_insert_with(|| self.city_number_at(x, y).unwrap_or(NOBODY));
        debug_assert_eq!(city, self.city_number_at(x, y).unwrap_or(NOBODY), "a kept answer is old");
        (city != NOBODY).then(|| self.id(city))
    }

    fn city_number_at(&self, x: i32, y: i32) -> Option<u32> {
        if let Some(city) = self.around.sole(x, y) {
            let mut here = self.held(&self.around, x, y).filter(|p| p.city == city);
            return here.any(|p| p.gap(x, y, self.size) <= MARGIN).then_some(city);
        }
        let near = |area: bool| {
            self.held(&self.around, x, y).filter_map(move |p| {
                let gap = p.gap(x, y, self.size);
                (p.area == area && gap <= MARGIN).then_some((gap, p.city))
            })
        };
        self.first(near(true)).or_else(|| self.first(near(false)))
    }

    /// Goes through the cities in whose area tile (x, y) lies and `which` asks about, by their place
    /// in the order of [`Reaches::cities`], each once.
    pub fn areas_at(&self, x: i32, y: i32, which: impl Fn(usize) -> bool) -> Vec<usize> {
        let mut out = Vec::new();
        for p in self.held(&self.around, x, y).filter(|p| p.area) {
            let city = p.city as usize;
            if which(city) && !out.contains(&city) && p.gap(x, y, self.size) <= MARGIN {
                out.push(city);
            }
        }
        out
    }

    /// The ids of the cities with a finished city building.
    pub fn cities(&self) -> &[String] {
        &self.cities
    }

    /// Whether the reaches are what they would be worked out anew.
    #[cfg(debug_assertions)]
    pub(crate) fn right(&self, world: &WorldState) -> bool {
        let fresh = Reaches::of(world, self.size);
        let city = |r: &Reaches, n: u32| (n != NOBODY).then(|| r.id(n).to_string());
        let both = self.of_building.iter().zip(&fresh.of_building);
        self.of_building.len() == fresh.of_building.len()
            && both.into_iter().all(|(&a, &b)| city(self, a) == city(&fresh, b))
    }

    /// Whether the buildings are still those the reaches were worked out from.
    #[cfg(debug_assertions)]
    pub(crate) fn is_current(&self, world: &WorldState) -> bool {
        let now = known(world, &books_of(world));
        let print = |k: &Known| (k.index, k.print);
        now.iter().map(print).eq(self.with_surroundings.iter().map(print))
    }

    /// The cities in whose reach tile (x, y) lies or that are at most `REST_WAKE_MARGIN` tiles
    /// from it, each once.
    pub fn cities_near(&self, x: i32, y: i32) -> Vec<&str> {
        if let Some(city) = self.near.sole(x, y) {
            let mut here = self.held(&self.near, x, y).filter(|p| p.city == city);
            let near = here.any(|p| p.gap(x, y, self.size) <= NEAR);
            return near.then(|| self.id(city)).into_iter().collect();
        }
        let mut out: Vec<u32> = Vec::new();
        for p in self.held(&self.near, x, y) {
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
        self.held(&self.walk, x, y).find_map(|p| {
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
        let city = city_by_id(world, city_id);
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
