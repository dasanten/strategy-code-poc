//! Territory queries (`CONTEXT.md`: Territory): what projects control, how far, and who holds each
//! tile.

use crate::world_index::{building_indices_covering, city_buildings};
use csp_shared::balance::{
    TERRITORY_CITY_BASE, TERRITORY_MAX_REACH, TERRITORY_PER_ARMED, TERRITORY_PER_RESIDENT,
    TERRITORY_REACH_PER_ROOT, TERRITORY_WORKPLACE_BASE, WORKPLACE_MAX_WORKERS,
};
use csp_shared::footprint::{footprint_tiles, near_footprint};
use csp_shared::terrain::{wrap, wrap_delta};
use csp_shared::world::{City, Resident, WorldState};
use indexmap::IndexMap;
use rustc_hash::FxHashMap;
use std::collections::HashMap;

use super::names::{kind_name, placed};
use super::npc_trade::locale_compare;
use super::residents::is_armed;
use crate::queries::building::workers_of;
use crate::queries::city::city_residents;
use crate::queries::city_area::{in_city_area, is_city_building};

/// The Trade Organization's id as an Organization projecting control (`TRADE_ORGANIZATION`).
/// Not the same string as [`super::standing::TRADE_ORG`], as in the TypeScript.
pub const TRADE_ORGANIZATION: &str = "tradeOrg";

/// The Organization a city projects control for (`cityOrganization`): the Trade Organization
/// for its cities, else its realm, or itself when it has none.
pub fn city_organization(city: &City) -> &str {
    if city.trade_org.is_some() {
        TRADE_ORGANIZATION
    } else {
        city.realm_id.as_deref().unwrap_or(&city.id)
    }
}

/// Something that projects control (`ControlSource`): a city, or a guarded workplace for one of
/// its holders. Control reaches out from each of `tiles`.
#[derive(Debug, Clone, PartialEq)]
pub struct ControlSource {
    pub id: String,
    pub owner: String,
    pub strength: f64,
    pub reach: f64,
    pub tiles: Vec<(i32, i32)>,
}

/// The area Organizations control, as worked out at `tick` (`Territory`). Derived, never stored.
/// Each tile of the map (`y * size + x`) names the Organization holding it by its place among the
/// holders; a tile nobody holds, or where the strongest tie, names none.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Territory {
    pub tick: u64,
    pub size: i32,
    /// Everyone who holds or held a tile: a tile names them by their place here, from 1.
    holders: Vec<String>,
    slots: HashMap<String, u16>,
    tiles: Vec<u16>,
    /// Which tiles changed hands, and since which working-out; none when it was worked out whole.
    changed: Option<(u64, Vec<usize>)>,
}

impl Territory {
    fn empty(tick: u64, size: i32) -> Self {
        let tiles = vec![0; (size * size) as usize];
        Territory { tick, size, tiles, ..Territory::default() }
    }

    /// Territory of these tiles alone, for tests.
    #[cfg(test)]
    pub fn of(tick: u64, size: i32, owners: &[(usize, &str)]) -> Self {
        let mut t = Territory::empty(tick, size);
        for &(tile, owner) in owners {
            t.tiles[tile] = t.slot(owner);
        }
        t
    }

    /// The place among the holders an Organization's tiles name it by.
    fn slot(&mut self, owner: &str) -> u16 {
        if let Some(&slot) = self.slots.get(owner) {
            return slot;
        }
        self.holders.push(owner.to_string());
        let slot = u16::try_from(self.holders.len()).expect("fewer Organizations than that");
        self.slots.insert(owner.to_string(), slot);
        slot
    }

    /// Whether so many have held a tile since it was last worked out whole that it is time to
    /// number the holders anew.
    pub fn crowded(&self) -> bool {
        self.holders.len() > usize::from(u16::MAX / 2)
    }

    /// The Organization holding the tile with this index, if any.
    pub fn owner_at(&self, tile: usize) -> Option<&str> {
        let slot = usize::from(*self.tiles.get(tile)?);
        (slot > 0).then(|| self.holders[slot - 1].as_str())
    }

    /// Every held tile with who holds it, in the map's order.
    pub fn held(&self) -> impl Iterator<Item = (usize, &str)> {
        (0..self.tiles.len()).filter_map(|i| self.owner_at(i).map(|o| (i, o)))
    }

    /// The tiles that changed hands since the working-out at the tick given with them; none when
    /// this one was worked out whole.
    pub fn changed(&self) -> Option<(u64, &[usize])> {
        self.changed.as_ref().map(|(since, tiles)| (*since, tiles.as_slice()))
    }
}

/// How far control of the given strength reaches, in tiles (`controlReach`).
pub fn control_reach(strength: f64) -> f64 {
    TERRITORY_MAX_REACH.min((TERRITORY_REACH_PER_ROOT * strength.sqrt()).floor())
}

/// The control a source projects onto a tile `d` tiles from it (`controlAt`): its full strength
/// on its own tiles, fading to nothing just past its reach.
pub fn control_at(strength: f64, reach: f64, d: f64) -> f64 {
    if d > reach {
        return 0.0;
    }
    strength * (1.0 - d / (reach + 1.0))
}

fn source(id: &str, owner: &str, strength: f64, tiles: Vec<(i32, i32)>) -> ControlSource {
    ControlSource {
        id: id.to_string(),
        owner: owner.to_string(),
        strength,
        reach: control_reach(strength),
        tiles,
    }
}

/// Everything projecting control (`controlSources`): each city from its finished city buildings,
/// by its residents and its armed residents in its area; each finished workplace for each holder
/// guarding it, by the holder's workers there and those guards. `size` is the map's.
// all: a city holds its land, resting or not.
pub fn control_sources(world: &WorldState, size: i32) -> Vec<ControlSource> {
    let mut out: Vec<ControlSource> =
        world.cities.iter().filter_map(|city| city_source(world, city, size)).collect();
    out.extend(guarded_workplaces(world, size));
    out
}

/// What a city projects control from, if anything of it stands.
pub fn city_source(world: &WorldState, city: &City, size: i32) -> Option<ControlSource> {
    let tiles: Vec<(i32, i32)> = city_buildings(world, &city.id)
        .filter(|b| is_city_building(b))
        .flat_map(|b| footprint_tiles(placed(b), size))
        .collect();
    if tiles.is_empty() {
        return None;
    }
    Some(source(&city.id, city_organization(city), city_strength(world, city, size), tiles))
}

/// How strong the control a city projects is: by its residents, wherever they are, and its armed
/// ones in its area.
pub fn city_strength(world: &WorldState, city: &City, size: i32) -> f64 {
    let mut strength = TERRITORY_CITY_BASE;
    for r in city_residents(world, &city.id) {
        strength += TERRITORY_PER_RESIDENT;
        if is_armed(r) && in_city_area(world, &city.id, r.x, r.y, size) {
            strength += TERRITORY_PER_ARMED;
        }
    }
    strength
}

/// What guarded workplaces project control for their holders: only those next to an armed resident
/// of a realm are looked at.
// all: a resting city's soldiers guard where they stood.
pub fn guarded_workplaces(world: &WorldState, size: i32) -> Vec<ControlSource> {
    let mut out = Vec::new();
    let armed: Vec<&Resident> =
        world.residents.iter().filter(|r| r.owner.is_some() && is_armed(r)).collect();
    let mut near: Vec<usize> = armed
        .iter()
        .flat_map(|r| [-1, 0, 1].map(|dy| (r.x as i32, r.y as i32 + dy)))
        .flat_map(|(x, y)| [-1, 0, 1].map(|dx| (x + dx, y)))
        .flat_map(|(x, y)| building_indices_covering(world, x, y, size))
        .collect();
    near.sort_unstable();
    near.dedup();
    for b in near.into_iter().map(|i| &world.buildings[i]) {
        if WORKPLACE_MAX_WORKERS.get(kind_name(b.kind)).is_none() || b.site.is_some() {
            continue;
        }
        let mut guards: IndexMap<&str, f64> = IndexMap::new();
        for r in &armed {
            let Some(owner) = r.owner.as_deref() else { continue };
            if near_footprint(placed(b), (r.x as i32, r.y as i32), 1, size) {
                *guards.entry(owner).or_insert(0.0) += 1.0;
            }
        }
        if guards.is_empty() {
            continue;
        }
        let mut workers: IndexMap<&str, f64> = IndexMap::new();
        for r in workers_of(world, b) {
            if let Some(owner) = r.owner.as_deref() {
                *workers.entry(owner).or_insert(0.0) += 1.0;
            }
        }
        let mut holders: Vec<(&str, f64)> = workers.into_iter().collect();
        holders.sort_by(|a, b| locale_compare(a.0, b.0));
        // Only holders (realms working it) can guard it; a passing soldier of another realm can not.
        for (owner, n) in holders {
            let g = guards.get(owner).copied().unwrap_or(0.0);
            if g == 0.0 {
                continue;
            }
            let strength =
                TERRITORY_WORKPLACE_BASE + n * TERRITORY_PER_RESIDENT + g * TERRITORY_PER_ARMED;
            out.push(source(&b.id, owner, strength, footprint_tiles(placed(b), size)));
        }
    }
    out
}

/// Works out territory (`computeTerritory`): each tile goes to the Organization projecting the
/// most control onto it; a tie between Organizations leaves it to nobody. `size` is the map's.
pub fn compute_territory(world: &WorldState, size: i32) -> Territory {
    territory_from(world.tick, size, &control_sources(world, size))
}

/// The territory these sources project.
pub fn territory_from(tick: u64, size: i32, sources: &[ControlSource]) -> Territory {
    let mut out = Territory::empty(tick, size);
    let mut most = vec![0.0f64; out.tiles.len()];
    for s in sources {
        let slot = out.slot(&s.owner);
        s.project(size, &mut |i, c| contest(&mut out.tiles[i], &mut most[i], slot, c));
    }
    out
}

/// One source's control onto a tile held until now by `slot` with `most`: the strongest holds it,
/// and where the strongest of two Organizations tie, nobody does.
fn contest(slot: &mut u16, most: &mut f64, by: u16, control: f64) {
    if control > *most {
        (*slot, *most) = (by, control);
    } else if control == *most && *slot != by {
        *slot = 0;
    }
}

impl ControlSource {
    /// Hands `onto` every tile it projects control onto, by index, with how much, each tile once.
    fn project(&self, size: i32, onto: &mut dyn FnMut(usize, f64)) {
        // A source with several tiles projects from the nearest of them.
        nearest_within(&self.tiles, self.reach, size, &mut |i, d| {
            let c = control_at(self.strength, self.reach, d);
            if c > 0.0 {
                onto(i, c);
            }
        });
    }

    /// The box round its tiles: its first tile, and how far it runs from there, west, north, east
    /// and south.
    fn extent(&self, size: i32) -> ((i32, i32), [i32; 4]) {
        let o = self.tiles[0];
        let mut far = [0; 4];
        for t in &self.tiles {
            let (dx, dy) = (wrap_delta(o.0, t.0, size), wrap_delta(o.1, t.1, size));
            far = [far[0].min(dx), far[1].min(dy), far[2].max(dx), far[3].max(dy)];
        }
        (o, far)
    }
}

/// The ground a source can project control onto, as a box, to tell which sources can contest a
/// tile with it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spread {
    middle: (f64, f64),
    half: (f64, f64),
}

impl Spread {
    pub fn of(source: &ControlSource, size: i32) -> Self {
        let ((x, y), [west, north, east, south]) = source.extent(size);
        let half = |from: i32, to: i32| f64::from(to - from) / 2.0 + source.reach;
        Spread {
            middle: (
                f64::from(x) + f64::from(west + east) / 2.0,
                f64::from(y) + f64::from(north + south) / 2.0,
            ),
            half: (half(west, east), half(north, south)),
        }
    }

    /// The box `reach` tiles to each side of a tile.
    pub fn around(tile: (i32, i32), reach: f64) -> Self {
        Spread { middle: (f64::from(tile.0), f64::from(tile.1)), half: (reach, reach) }
    }

    /// Whether the two share a tile, the short way round the map.
    pub fn meets(&self, other: &Spread, size: i32) -> bool {
        let gap = |a: f64, b: f64| {
            let d = (a - b).abs() % f64::from(size);
            d.min(f64::from(size) - d)
        };
        gap(self.middle.0, other.middle.0) <= self.half.0 + other.half.0 + 1.0
            && gap(self.middle.1, other.middle.1) <= self.half.1 + other.half.1 + 1.0
    }
}

impl Territory {
    /// Brings it to `tick`, when the sources are `sources` now and `gone` and `come` are those that
    /// are no more and those that are new since: only the tiles one of these projects onto are
    /// worked out again, from every source that can reach them.
    pub fn bring_to(
        &mut self,
        tick: u64,
        sources: &[(&ControlSource, Spread)],
        gone: &[&ControlSource],
        come: &[&ControlSource],
    ) {
        let size = self.size;
        // Each tile to work out again, with who holds it now and by how much.
        let mut again: FxHashMap<usize, (u16, f64)> = FxHashMap::default();
        for s in gone.iter().chain(come) {
            s.project(size, &mut |i, _| {
                again.insert(i, (0, 0.0));
            });
        }
        let spreads: Vec<Spread> = gone.iter().chain(come).map(|s| Spread::of(s, size)).collect();
        for (s, spread) in sources {
            if !spreads.iter().any(|g| g.meets(spread, size)) {
                continue;
            }
            let slot = self.slot(&s.owner);
            s.project(size, &mut |i, c| {
                if let Some((held, most)) = again.get_mut(&i) {
                    contest(held, most, slot, c);
                }
            });
        }
        let mut changed = Vec::new();
        for (i, (slot, _)) in again {
            if self.tiles[i] != slot {
                self.tiles[i] = slot;
                changed.push(i);
            }
        }
        changed.sort_unstable();
        self.changed = Some((self.tick, changed));
        self.tick = tick;
    }
}

/// Hands `reached` every tile within `reach` of the nearest of `tiles` (straight line, the short
/// way round), by index, with that distance, each tile once (`nearestWithin`): an exact distance
/// transform over the box round the tiles.
///
/// On a map narrower than the box (the tiles' extent and twice the reach), the box holds some
/// tiles twice and the tiles' wrapped copies lie in it too: the grid then reaches `reach` further
/// on that side, holds every copy, and each tile takes the nearer of its distances (bug #1724).
fn nearest_within(
    tiles: &[(i32, i32)],
    reach: f64,
    size: i32,
    reached: &mut dyn FnMut(usize, f64),
) {
    let Some(&first) = tiles.first() else { return };
    let reach_i = reach as i32;
    let at: Vec<(i32, i32)> = tiles
        .iter()
        .map(|t| (wrap_delta(first.0, t.0, size), wrap_delta(first.1, t.1, size)))
        .collect();
    let x0 = at.iter().map(|p| p.0).min().expect("a tile") - reach_i;
    let y0 = at.iter().map(|p| p.1).min().expect("a tile") - reach_i;
    let w = at.iter().map(|p| p.0).max().expect("a tile") + reach_i - x0 + 1;
    let h = at.iter().map(|p| p.1).max().expect("a tile") + reach_i - y0 + 1;
    let wraps = w > size || h > size;
    // The grid: the box, and on a side wider than the map a margin of the reach round it.
    let mx = if w > size { reach_i } else { 0 };
    let my = if h > size { reach_i } else { 0 };
    let (gx0, gy0, gw, gh) = (x0 - mx, y0 - my, w + 2 * mx, h + 2 * my);
    let (wu, hu) = (gw as usize, gh as usize);
    let far = f64::from(gw + gh).powi(2);
    let mut grid = vec![far; wu * hu];
    for &(x, y) in &at {
        // Every copy of the tile in the grid: on a box narrower than the map, the tile alone.
        let mut cy = y - (y - gy0).div_euclid(size) * size;
        while cy < gy0 + gh {
            let mut cx = x - (x - gx0).div_euclid(size) * size;
            while cx < gx0 + gw {
                grid[(cy - gy0) as usize * wu + (cx - gx0) as usize] = 0.0;
                cx += size;
            }
            cy += size;
        }
    }
    // Squared distances along each column, then along each row (Felzenszwalb and Huttenlocher).
    let mut column = vec![0.0; wu.max(hu)];
    for x in 0..wu {
        for y in 0..hu {
            column[y] = grid[y * wu + x];
        }
        let d = transform_1d(&column, hu);
        for y in 0..hu {
            grid[y * wu + x] = d[y];
        }
    }
    // A tile the box holds twice is handed on once, at the nearer of its distances.
    let mut nearer: IndexMap<usize, f64> = IndexMap::new();
    for y in my as usize..(my + h) as usize {
        let d = transform_1d(&grid[y * wu..(y + 1) * wu], wu);
        for (x, &sq) in d.iter().enumerate().skip(mx as usize).take(w as usize) {
            let dist = sq.sqrt();
            if dist <= reach {
                let ty = wrap(first.1 + gy0 + y as i32, size);
                let tx = wrap(first.0 + gx0 + x as i32, size);
                let i = (ty * size + tx) as usize;
                if !wraps {
                    reached(i, dist);
                } else if nearer.get(&i).is_none_or(|&seen| dist < seen) {
                    nearer.insert(i, dist);
                }
            }
        }
    }
    for (i, dist) in nearer {
        reached(i, dist);
    }
}

/// The 1D squared distance transform of the first `n` values of `f` (`transform1d`).
fn transform_1d(f: &[f64], n: usize) -> Vec<f64> {
    let mut d = vec![0.0; n];
    let mut v = vec![0usize; n];
    let mut z = vec![0.0f64; n + 1];
    let mut k = 0usize;
    z[0] = f64::NEG_INFINITY;
    if n > 0 {
        z[1] = f64::INFINITY;
    }
    let sq = |i: usize| (i * i) as f64;
    for q in 1..n {
        let mut s = (f[q] + sq(q) - (f[v[k]] + sq(v[k]))) / (2.0 * q as f64 - 2.0 * v[k] as f64);
        while s <= z[k] {
            k -= 1;
            s = (f[q] + sq(q) - (f[v[k]] + sq(v[k]))) / (2.0 * q as f64 - 2.0 * v[k] as f64);
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f64::INFINITY;
    }
    k = 0;
    for (q, out) in d.iter_mut().enumerate() {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        *out = (q as f64 - v[k] as f64).powi(2) + f[v[k]];
    }
    d
}

/// The Organization holding a tile, if any (`territoryOwner`).
pub fn territory_owner(territory: &Territory, x: i32, y: i32) -> Option<&str> {
    let size = territory.size;
    territory.owner_at((wrap(y, size) * size + wrap(x, size)) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every tile within `reach` of the nearest of `tiles`, the short way round, by brute force.
    fn brute(tiles: &[(i32, i32)], reach: f64, size: i32) -> Vec<(usize, f64)> {
        let mut out = Vec::new();
        for y in 0..size {
            for x in 0..size {
                let d = tiles
                    .iter()
                    .map(|t| {
                        f64::from(wrap_delta(t.0, x, size))
                            .hypot(f64::from(wrap_delta(t.1, y, size)))
                    })
                    .fold(f64::INFINITY, f64::min);
                if d <= reach {
                    out.push(((y * size + x) as usize, d));
                }
            }
        }
        out.sort_by_key(|p| p.0);
        out
    }

    fn fast(tiles: &[(i32, i32)], reach: f64, size: i32) -> Vec<(usize, f64)> {
        let mut out = Vec::new();
        nearest_within(tiles, reach, size, &mut |i, d| out.push((i, d)));
        out.sort_by_key(|p| p.0);
        out
    }

    #[test]
    fn nearest_within_measures_the_short_way_on_a_map_narrower_than_its_box() {
        // Bug #1724, scaled down: tiles spanning 29 rows and a reach of 37 on a 96-tile map.
        let tiles: Vec<(i32, i32)> = (-17..=11).map(|dy| (65, wrap(23 + dy, 96))).collect();
        let reached = fast(&tiles, 37.0, 96);
        let (x, y) = (82, 66);
        let d = reached.iter().find(|p| p.0 == (y * 96 + x) as usize).expect("reached").1;
        assert!((d - 17f64.hypot(32.0)).abs() < 1e-9, "{d}");
        for (size, tiles, reach) in [
            (96, tiles.clone(), 37.0),
            (20, vec![(3, 4), (5, 4), (18, 19)], 12.0),
            (16, vec![(0, 0)], 15.0),
            (12, vec![(1, 1), (6, 7), (11, 0)], 20.0),
            (10, vec![(2, 8)], 4.0),
            (40, vec![(0, 0), (39, 39), (20, 0)], 21.0),
        ] {
            let (got, want) = (fast(&tiles, reach, size), brute(&tiles, reach, size));
            assert_eq!(got.len(), want.len(), "size {size} tiles {tiles:?}: tiles reached");
            for (g, w) in got.iter().zip(&want) {
                assert_eq!(g.0, w.0, "size {size} tiles {tiles:?}");
                assert!((g.1 - w.1).abs() < 1e-9, "size {size} tile {}: {} not {}", g.0, g.1, w.1);
            }
        }
    }
}
