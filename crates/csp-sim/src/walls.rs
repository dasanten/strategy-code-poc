//! Walls and gates as the path searches see them (`CONTEXT.md`: Walls in combat): the `WallMap`
//! and its step rules (`WallTile`, `WallMap`, `strandedOnWall`, `mayStep`), and with the rules
//! (T86.6) the rest of it: building the `WallMap` from the world (`wallMap`, `wallsKey`) and the
//! world queries about walls and gates.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use csp_shared::balance::{
    BROKEN_MATERIALS_RETURNED, STONE_WALL_STRENGTH, WALL_ENCLOSES_MAX, WALL_STRENGTH,
};
use csp_shared::footprint::footprint_tiles;
use csp_shared::terrain::{is_passable_terrain, tile_index, wrap, wrap_delta, TerrainMap};
use csp_shared::world::{Building, BuildingKind, Resident, Stock, UpSide, WorldState};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::Deserialize;

use crate::queries::alliance::allied_realms;
use crate::queries::building::{is_stone, materials_of};
use crate::queries::city::npc_city_refuses;
use crate::queries::names::placed;
use crate::queries::standing::TRADE_ORG;

/// Whether a wall tile is a wall or a gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WallKind {
    Wall,
    Gate,
}

/// A finished wall or gate on a tile, and whose it is.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WallTile {
    pub kind: WallKind,
    /// The realm of the wall's city; `None` for nobody's.
    pub realm_id: Option<String>,
    /// The sides (`wallSide`) that may stand on it and pass its gate while closed: its city's
    /// realm and that realm's allies, or for an NPC city the city itself and its allies. Empty
    /// for nobody's.
    pub realms: Vec<String>,
    /// A gate that is closed.
    pub closed: bool,
    /// The sides an NPC city keeps its gate shut to even while open (`npcCityRefuses`). Empty for
    /// a wall.
    pub shut_to: Vec<String>,
    /// The tower this tile is part of, if it is one's (`CONTEXT.md`: Tower): its room is shared by all of
    /// its tiles.
    #[serde(default)]
    pub tower: Option<String>,
}

impl WallTile {
    /// A wall of nobody's.
    pub fn wall() -> WallTile {
        WallTile {
            kind: WallKind::Wall,
            realm_id: None,
            realms: Vec::new(),
            closed: false,
            shut_to: Vec::new(),
            tower: None,
        }
    }

    /// A gate of nobody's, closed or open.
    pub fn gate(closed: bool) -> WallTile {
        WallTile { kind: WallKind::Gate, closed, ..WallTile::wall() }
    }

    fn of_side(&self, realm_id: Option<&str>) -> bool {
        realm_id.is_some_and(|r| self.realms.iter().any(|s| s == r))
    }
}

/// The finished walls and gates on the map, by tile index, and the tiles they enclose. Nothing
/// that uses it depends on the order of `tiles` or `inside`: only on what they hold, so they hash
/// with the fast `FxHash`: every path search step asks them (T89.6).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WallMap {
    pub size: i32,
    pub tiles: FxHashMap<usize, WallTile>,
    /// Tiles shut in by walls and gates (and impassable land): a wall ring's inside.
    pub inside: FxHashSet<usize>,
}

/// The four tiles next to tile index `t`, across the map's joins too, in `walls.ts`' order.
pub(crate) fn neighbours(size: i32, t: usize) -> [usize; 4] {
    let t = t as i32;
    let x = t % size;
    let y = (t - x) / size;
    [
        (y * size + wrap(x + 1, size)) as usize,
        (y * size + wrap(x - 1, size)) as usize,
        (wrap(y + 1, size) * size + x) as usize,
        (wrap(y - 1, size) * size + x) as usize,
    ]
}

/// Whether tile index `t` is a wall or gate of the realm's own cities or its allies'.
pub(crate) fn own_wall_or_gate(walls: &WallMap, realm_id: Option<&str>, t: usize) -> bool {
    walls.tiles.get(&t).is_some_and(|w| w.of_side(realm_id))
}

/// Whether tile index `t` is plain ground: no wall or gate stands on it.
pub fn plain_ground(walls: &WallMap, t: usize) -> bool {
    !walls.tiles.contains_key(&t)
}

/// Which side of the walls the ground tile `t` lies on (`CONTEXT.md`: Wall walk): inside a ring,
/// or outside it, as is either side of a stretch of wall with no inside.
pub fn side_of(walls: &WallMap, t: usize) -> UpSide {
    if walls.inside.contains(&t) {
        UpSide::Inside
    } else {
        UpSide::Outside
    }
}

/// Whether someone of `realm_id` up on the walk of tile index `t`, having come up from `side`, is
/// stuck there: up on a wall or gate not of their side (it changed hands under them), or on a
/// stretch of their own walk with no ground of their side next to it. Such a one may come down
/// anywhere next to it.
pub fn stranded_on_wall(walls: &WallMap, realm_id: Option<&str>, t: usize, side: UpSide) -> bool {
    if plain_ground(walls, t) {
        return false;
    }
    if !own_wall_or_gate(walls, realm_id, t) {
        return true;
    }
    let mut seen = FxHashSet::from_iter([t]);
    let mut todo = vec![t];
    while let Some(c) = todo.pop() {
        for n in neighbours(walls.size, c) {
            if plain_ground(walls, n) {
                if side_of(walls, n) == side {
                    return false;
                }
            } else if !seen.contains(&n) && own_wall_or_gate(walls, realm_id, n) {
                seen.insert(n);
                todo.push(n);
            }
        }
    }
    true
}

/// Whether someone of `realm_id` on the ground may step onto the next tile `to` (`CONTEXT.md`:
/// Walls in combat), walls and gates aside from the land itself. Nobody walks through a wall: its
/// tile is only reached up on the walk (`may_move`). A gate lets its city's realm and allies through
/// always, everyone else only while open, and an NPC city's gate never those it refuses
/// (`WallTile::shut_to`).
pub fn may_step(walls: &WallMap, realm_id: Option<&str>, to: usize) -> bool {
    let Some(w) = walls.tiles.get(&to) else { return true };
    match w.kind {
        WallKind::Wall => false,
        WallKind::Gate => {
            own_wall_or_gate(walls, realm_id, to)
                || !(w.closed || realm_id.is_some_and(|r| w.shut_to.iter().any(|s| s == r)))
        }
    }
}

/// Whether someone of `realm_id` may go from tile index `from`, on the ground (`up` none) or up on
/// the walk from a side, to the next tile `to`, on the ground or up from `to_up` (`CONTEXT.md`: Wall
/// walk). On the ground it is `may_step`. Only the walls' own side gets up, from plain ground next
/// to its wall or gate, keeping the side they came from; along the walk they go over their side's
/// walls and gates; they come down only onto plain ground of the side they came from, or anywhere
/// when `stranded` (`stranded_on_wall`). Whether the step is straight, and on foot, is the
/// caller's to check.
pub fn may_move(
    walls: &WallMap,
    realm_id: Option<&str>,
    from: usize,
    up: Option<UpSide>,
    to: usize,
    to_up: Option<UpSide>,
    stranded: bool,
) -> bool {
    match (up, to_up) {
        (None, None) => may_step(walls, realm_id, to),
        (None, Some(side)) => {
            plain_ground(walls, from)
                && own_wall_or_gate(walls, realm_id, to)
                && side_of(walls, from) == side
        }
        (Some(side), Some(to_side)) => side == to_side && own_wall_or_gate(walls, realm_id, to),
        (Some(side), None) => plain_ground(walls, to) && (stranded || side_of(walls, to) == side),
    }
}

/// Where someone at tile index `from`, on the ground or `up`, is once they take the first step of
/// `path` (tile indices): up on a wall tile, on the ground on plain ground. Across a gate they stay
/// as they were, unless a wall follows the gates, which they are up on already: a path never gets
/// up from a gate's ground (`may_move`).
pub fn up_after(
    walls: &WallMap,
    from: usize,
    up: Option<UpSide>,
    mut path: impl Iterator<Item = usize>,
) -> Option<UpSide> {
    let gets_up = || Some(up.unwrap_or_else(|| side_of(walls, from)));
    match path.next().and_then(|t| walls.tiles.get(&t)) {
        None => return None,
        Some(w) if w.kind == WallKind::Wall => return gets_up(),
        Some(_) => {}
    }
    loop {
        match path.next().and_then(|t| walls.tiles.get(&t)) {
            Some(w) if w.kind == WallKind::Wall => return gets_up(),
            Some(_) => continue,
            None => return up,
        }
    }
}

// The rest of `packages/shared/src/walls.ts` (T86.6): building the `WallMap` from the world, and
// the world queries about walls and gates.

/// Whose side a resident is on at walls and gates (`wallSide`): their realm, or their NPC city.
pub fn wall_side(r: &Resident) -> Option<&str> {
    r.owner.as_deref().or(r.city_id.as_deref())
}

/// Whether a building is a finished wall or gate (`isWallOrGate`).
pub fn is_wall_or_gate(b: &Building) -> bool {
    crate::queries::walls::is_wall_or_gate(b)
}

/// Whether a gate is closed (`isClosed`); a gate is open until its city's realm closes it.
pub fn is_closed(b: &Building) -> bool {
    b.kind == BuildingKind::Gate && b.closed == Some(true)
}

/// The sides each NPC city refuses, by city id, in the order of the standings (`shutOut`).
pub fn shut_out(world: &WorldState) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for s in &world.standings {
        let Some(city) = crate::world_index::city_index(world, &s.of[..]).map(|i| &world.cities[i])
        else {
            continue;
        };
        if !npc_city_refuses(world, city, &s.toward) {
            continue;
        }
        let sides: Vec<String> = if s.toward == TRADE_ORG {
            world.cities.iter().filter(|c| c.trade_org.is_some()).map(|c| c.id.clone()).collect()
        } else {
            vec![s.toward.clone()]
        };
        match out.iter_mut().find(|(id, _)| *id == city.id) {
            Some((_, have)) => {
                have.extend(sides);
                have.sort();
            }
            None => {
                let mut sides = sides;
                sides.sort();
                out.push((city.id.clone(), sides));
            }
        }
    }
    out
}

/// A key that changes whenever what a `WallMap` is built from changes (`wallsKey`).
pub fn walls_key(world: &WorldState) -> String {
    let mut parts: Vec<String> = Vec::new();
    for b in world.buildings.iter().filter(|b| is_wall_or_gate(b)) {
        let closed = if is_closed(b) { "!" } else { "" };
        parts.push(format!(
            "{}@{},{}:{}{closed}",
            b.id,
            b.x,
            b.y,
            b.city_id.as_deref().unwrap_or("")
        ));
    }
    for c in &world.cities {
        parts.push(format!("{}={}", c.id, c.realm_id.as_deref().unwrap_or("")));
    }
    for a in &world.alliances {
        let members: Vec<&str> = a.members.iter().map(|m| m.realm_id.as_str()).collect();
        parts.push(format!("{}+{}", a.id, members.join(",")));
    }
    for (city_id, sides) in shut_out(world) {
        parts.push(format!("{city_id}-{}", sides.join(",")));
    }
    parts.join(";")
}

thread_local! {
    /// The hash of the standing walls, gates and towers, with what it was read from.
    static STANDING: std::cell::Cell<Option<((crate::world_index::LookupStamp, u64), u64)>> =
        const { std::cell::Cell::new(None) };
}

/// A hash of where the finished walls, gates and towers stand and whose they are, read again only
/// when a building was added, removed, finished or fell.
fn standing_walls(world: &WorldState) -> u64 {
    let read = || {
        let mut h = rustc_hash::FxHasher::default();
        let walls = [BuildingKind::Wall, BuildingKind::Gate, BuildingKind::Tower];
        for (_, b) in crate::world_index::buildings_of_kinds(world, &walls) {
            if is_wall_or_gate(b) {
                (&b.id, b.x.to_bits(), b.y.to_bits(), &b.city_id).hash(&mut h);
            }
        }
        h.finish()
    };
    let stamp =
        (crate::world_index::lookup_stamp(world, 0), crate::resting::reaches::places_changes());
    let kept = STANDING.with(std::cell::Cell::get).filter(|(s, _)| *s == stamp);
    let hash = kept.map_or_else(read, |(_, hash)| hash);
    debug_assert!(
        hash == read(),
        "a wall was finished, fell or changed city in place: \
         call resting::reaches::places_changed() after changing it"
    );
    STANDING.with(|kept| kept.set(Some((stamp, hash))));
    hash
}

/// What `walls_key` is built from, hashed in place: the same parts, kind by kind, without
/// building a string for each wall. `Walking` checks it every tick to know when to build its
/// `WallMap` again, so it has to be cheap near a city with many walls. Two different inputs
/// giving the same 64-bit hash is the only way it differs from comparing `walls_key`s. It hashes
/// with `FxHash`, several times cheaper than the standard SipHash (T89.6).
pub fn walls_fingerprint(world: &WorldState) -> u64 {
    let mut h = rustc_hash::FxHasher::default();
    standing_walls(world).hash(&mut h);
    // Gates open and close without changing what stands.
    for (i, b) in crate::world_index::buildings_of_kinds(world, &[BuildingKind::Gate]) {
        if b.closed == Some(true) && is_wall_or_gate(b) {
            i.hash(&mut h);
        }
    }
    for c in &world.cities {
        1u8.hash(&mut h);
        c.id.hash(&mut h);
        c.realm_id.hash(&mut h);
    }
    for a in &world.alliances {
        2u8.hash(&mut h);
        a.id.hash(&mut h);
        for m in &a.members {
            m.realm_id.hash(&mut h);
        }
    }
    for (city_id, sides) in shut_out(world) {
        3u8.hash(&mut h);
        city_id.hash(&mut h);
        sides.hash(&mut h);
    }
    h.finish()
}

/// The `WallMap` for the world on `terrain` (`wallMap`). A tile is inside when it can't reach far
/// out (`WALL_ENCLOSES_MAX` tiles) on foot without crossing a wall or gate.
pub fn wall_map(world: &WorldState, terrain: &TerrainMap) -> WallMap {
    let mut out = WallMap { size: terrain.size, ..WallMap::default() };
    out.bring_to(world, terrain);
    out
}

/// Where the walls and gates stand, not whose they are, with only what they shut in among `tiles` and around them: for a question
/// about a few tiles, without going round every ring of the map.
pub fn wall_map_at(
    world: &WorldState,
    terrain: &TerrainMap,
    tiles: impl IntoIterator<Item = usize>,
) -> WallMap {
    let mut out = WallMap { size: terrain.size, ..WallMap::default() };
    // Only where they stand: whose they are is not asked.
    let kinds = [BuildingKind::Wall, BuildingKind::Gate, BuildingKind::Tower];
    for (_, b) in crate::world_index::buildings_of_kinds(world, &kinds) {
        if is_wall_or_gate(b) {
            let tiles = footprint_tiles(placed(b), terrain.size).into_iter();
            let gate = b.kind == BuildingKind::Gate;
            let tile = || if gate { WallTile::gate(is_closed(b)) } else { WallTile::wall() };
            out.tiles.extend(tiles.map(|(x, y)| (tile_index(terrain.size, x, y), tile())));
        }
    }
    out.enclose(terrain, tiles);
    out
}

impl WallMap {
    /// Brings the map to the world as it is now, going round only the ground next to the walls that
    /// came or went since: the land beyond them is shut in as before.
    pub fn bring_to(&mut self, world: &WorldState, terrain: &TerrainMap) {
        let size = self.size;
        let changed = self.place(world);
        let beside: Vec<usize> = changed
            .into_iter()
            .flat_map(|t| std::iter::once(t).chain(neighbours(size, t)))
            .collect();
        // What was shut in there may be so no more.
        let mut todo: Vec<usize> = beside.clone();
        while let Some(t) = todo.pop() {
            if self.inside.remove(&t) {
                todo.extend(neighbours(size, t));
            }
        }
        self.enclose(terrain, beside);
    }

    /// Puts every finished wall, gate and tower on its tiles and takes the others off; answers the
    /// tiles where one came or went.
    fn place(&mut self, world: &WorldState) -> Vec<usize> {
        let size = self.size;
        let realms: HashMap<&str, Option<&str>> =
            world.cities.iter().map(|c| (c.id.as_str(), c.realm_id.as_deref())).collect();
        let shut: HashMap<String, Vec<String>> = shut_out(world).into_iter().collect();
        let mut sides: HashMap<&str, Vec<String>> = HashMap::new();
        let mut changed: Vec<usize> = Vec::new();
        let mut now: FxHashSet<usize> =
            FxHashSet::with_capacity_and_hasher(self.tiles.len(), Default::default());
        let kinds = [BuildingKind::Wall, BuildingKind::Gate, BuildingKind::Tower];
        let mut walls: Vec<(usize, &Building)> =
            crate::world_index::buildings_of_kinds(world, &kinds)
                .filter(|(_, b)| is_wall_or_gate(b))
                .collect();
        // Of two on one tile the later in the world counts.
        walls.sort_unstable_by_key(|(i, _)| *i);
        for (_, b) in walls {
            let city = b.city_id.as_deref();
            let realm_id = city.and_then(|id| realms.get(id).copied().flatten());
            let of = match realm_id.or(city) {
                Some(id) => sides.entry(id).or_insert_with(|| allied_realms(world, id)).as_slice(),
                None => &[],
            };
            let gate = b.kind == BuildingKind::Gate;
            let shut_to = city.filter(|_| gate).and_then(|id| shut.get(id));
            let shut_to = shut_to.map_or(&[][..], Vec::as_slice);
            // A tower is wall on every tile of its footprint (`CONTEXT.md`: Tower).
            let kind = if gate { WallKind::Gate } else { WallKind::Wall };
            let closed = is_closed(b);
            let tower = (b.kind == BuildingKind::Tower).then_some(b.id.as_str());
            for (x, y) in footprint_tiles(placed(b), size) {
                let t = tile_index(size, x, y);
                now.insert(t);
                let had = self.tiles.get(&t);
                if had.is_some_and(|w| {
                    w.kind == kind
                        && w.closed == closed
                        && w.realm_id.as_deref() == realm_id
                        && w.tower.as_deref() == tower
                        && w.realms == of
                        && w.shut_to == shut_to
                }) {
                    continue;
                }
                if had.is_none() {
                    changed.push(t);
                }
                let tile = WallTile {
                    kind,
                    realm_id: realm_id.map(str::to_string),
                    realms: of.to_vec(),
                    closed,
                    shut_to: shut_to.to_vec(),
                    tower: tower.map(str::to_string),
                };
                self.tiles.insert(t, tile);
            }
        }
        if now.len() < self.tiles.len() {
            self.tiles.retain(|t, _| {
                let stays = now.contains(t);
                if !stays {
                    changed.push(*t);
                }
                stays
            });
        }
        changed
    }

    /// Adds what is shut in by walls of the ground around each of `starts`. Land with no wall next to
    /// it is never inside, however small.
    fn enclose(&mut self, terrain: &TerrainMap, starts: impl IntoIterator<Item = usize>) {
        let size = self.size;
        let passable = |t: usize| is_passable_terrain(terrain.tiles[t]);
        // What was gone round already and is not shut in.
        let mut outside: FxHashSet<usize> = FxHashSet::default();
        for start in starts {
            let open = !self.tiles.contains_key(&start)
                && passable(start)
                && !self.inside.contains(&start)
                && !outside.contains(&start);
            if !open {
                continue;
            }
            // Go round from here; ground that grows too large, or runs into the outside, is out.
            let mut seen: FxHashSet<usize> = FxHashSet::from_iter([start]);
            let mut todo = vec![start];
            let (mut out, mut walled) = (false, false);
            while !out {
                let Some(t) = todo.pop() else { break };
                for n in neighbours(size, t) {
                    if self.tiles.contains_key(&n) {
                        walled = true;
                        continue;
                    }
                    if seen.contains(&n) || !passable(n) {
                        continue;
                    }
                    if outside.contains(&n) || seen.len() as f64 >= WALL_ENCLOSES_MAX {
                        out = true;
                        break;
                    }
                    seen.insert(n);
                    todo.push(n);
                }
            }
            if out || !walled {
                outside.extend(seen);
            } else {
                self.inside.extend(seen);
            }
        }
    }
}

/// Whether a resident stands on a wall of their own side or an ally's (`onOwnWall`).
pub fn on_own_wall(world: &WorldState, r: &Resident) -> bool {
    let on = crate::world_index::building_indices_on(
        world,
        r.x as i32,
        r.y as i32,
        csp_shared::balance::MAP_SIZE,
    );
    let wall = on.into_iter().map(|i| &world.buildings[i]).find(|b| {
        b.x == r.x && b.y == r.y && b.kind == BuildingKind::Wall && crate::ruins::standing(b)
    });
    wall.is_some_and(|w| of_wall_side(world, w, r))
}

/// Whether a resident is of the side of a wall or gate (`wallSide`): its city's realm or that
/// realm's allies; an NPC city's walls are its own residents' and its allies'.
pub fn of_wall_side(world: &WorldState, wall: &Building, r: &Resident) -> bool {
    let city = wall
        .city_id
        .as_deref()
        .and_then(|id| crate::world_index::city_index(world, id))
        .map(|i| &world.cities[i]);
    let (Some(city), Some(side)) = (city, wall_side(r)) else { return false };
    let of = city.realm_id.as_deref().unwrap_or(&city.id);
    of == side || allied_realms(world, of).iter().any(|m| m == side)
}

/// Damage a finished wall or gate takes before it falls (`wallStrength`).
pub fn wall_strength(b: &Building) -> f64 {
    let of = if is_stone(b.kind, b.material) { STONE_WALL_STRENGTH } else { WALL_STRENGTH };
    match b.kind {
        BuildingKind::Gate => of.gate,
        BuildingKind::Tower => of.tower,
        // Only walls, gates and towers take damage this way; the rest never ask.
        BuildingKind::TownHall
        | BuildingKind::House
        | BuildingKind::Storage
        | BuildingKind::Warehouse
        | BuildingKind::Wall
        | BuildingKind::Farm
        | BuildingKind::Stable
        | BuildingKind::Mine
        | BuildingKind::Quarry
        | BuildingKind::LumberCamp
        | BuildingKind::Smelter
        | BuildingKind::Mint
        | BuildingKind::Smithy
        | BuildingKind::TrainingGround
        | BuildingKind::Road
        | BuildingKind::Carriage
        | BuildingKind::Haven
        | BuildingKind::Boat
        | BuildingKind::Ship
        | BuildingKind::Ram
        | BuildingKind::Catapult => of.wall,
    }
}

/// Damage a wall or gate can still take before it falls (`wallStrengthLeft`).
pub fn wall_strength_left(b: &Building) -> f64 {
    0f64.max(wall_strength(b) - b.damage.unwrap_or(0.0))
}

/// Goods left on the tile of a broken wall or gate (`brokenReturns`).
pub fn broken_returns(b: &Building) -> Stock {
    let mut out = Stock::new();
    for (good, units) in materials_of(b) {
        let back = (units * BROKEN_MATERIALS_RETURNED).floor();
        if back > 0.0 {
            out.insert(good, back);
        }
    }
    out
}

/// The finished wall or gate `wall_id` a resident of `realm_id` may break or climb, or why not
/// (`foreignWall`).
pub fn foreign_wall<'w>(
    world: &'w WorldState,
    realm_id: Option<&str>,
    wall_id: Option<&str>,
) -> Result<&'w Building, String> {
    let b = wall_id
        .and_then(|id| crate::world_index::building_index(world, id))
        .map(|i| &world.buildings[i]);
    let Some(b) = b.filter(|b| {
        matches!(b.kind, BuildingKind::Wall | BuildingKind::Gate | BuildingKind::Tower)
    }) else {
        return Err("no such wall or gate".into());
    };
    if b.site.is_some() {
        return Err("that wall is not finished yet".into());
    }
    let city = b
        .city_id
        .as_deref()
        .and_then(|id| crate::world_index::city_index(world, id))
        .map(|i| &world.cities[i]);
    if let Some(own) = city.and_then(|c| c.realm_id.as_deref()) {
        if Some(own) == realm_id {
            return Err("that is one of your own walls".into());
        }
    }
    Ok(b)
}

/// Where a climber at `from` comes down after climbing over the wall or gate at `wall`
/// (`climbLanding`).
pub fn climb_landing(
    world: &WorldState,
    terrain: &TerrainMap,
    from: (i32, i32),
    wall: (i32, i32),
) -> (i32, i32) {
    let size = terrain.size;
    let x = wrap(wall.0 + wrap_delta(from.0, wall.0, size), size);
    let y = wrap(wall.1 + wrap_delta(from.1, wall.1, size), size);
    let t = tile_index(size, x, y);
    // Walls and gates are 1×1 (`CONTEXT.md`: Footprint): their tile is their footprint.
    let walled =
        world.buildings.iter().any(|b| b.x as i32 == x && b.y as i32 == y && is_wall_or_gate(b));
    if walled || !is_passable_terrain(terrain.tiles[t]) {
        return wall;
    }
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row of three tiles on a 9-wide map: inside (0), own wall (1), outside (2).
    fn ring() -> WallMap {
        let mut tiles = FxHashMap::default();
        tiles.insert(
            1,
            WallTile { realm_id: Some("r1".into()), realms: vec!["r1".into()], ..WallTile::wall() },
        );
        WallMap { size: 9, tiles, inside: FxHashSet::from_iter([0]) }
    }

    #[test]
    fn only_the_realm_gets_up_and_down_only_to_the_side_it_came_from() {
        let walls = ring();
        let (r1, inside, outside) = (Some("r1"), Some(UpSide::Inside), Some(UpSide::Outside));
        // Nobody walks onto a wall on the ground.
        assert!(!may_step(&walls, r1, 1));
        // Its realm gets up from either side, keeping the side; nobody else does.
        assert!(may_move(&walls, r1, 0, None, 1, inside, false));
        assert!(may_move(&walls, r1, 2, None, 1, outside, false));
        assert!(!may_move(&walls, r1, 2, None, 1, inside, false));
        assert!(!may_move(&walls, Some("r2"), 0, None, 1, inside, false));
        // Down only to the side they came up from, unless stranded.
        assert!(may_move(&walls, r1, 1, inside, 0, None, false));
        assert!(!may_move(&walls, r1, 1, inside, 2, None, false));
        assert!(may_move(&walls, r1, 1, outside, 2, None, false));
        assert!(!may_move(&walls, r1, 1, outside, 0, None, false));
        assert!(may_move(&walls, r1, 1, inside, 2, None, true));
    }

    #[test]
    fn the_walk_goes_over_a_gate_and_nobody_gets_up_from_under_it() {
        let mut walls = ring();
        walls.tiles.insert(10, WallTile { realms: vec!["r1".into()], ..WallTile::gate(false) });
        let (r1, inside) = (Some("r1"), Some(UpSide::Inside));
        assert!(may_move(&walls, r1, 1, inside, 10, inside, false));
        assert!(may_move(&walls, r1, 10, inside, 1, inside, false));
        assert!(may_step(&walls, Some("r2"), 10));
        assert!(!may_move(&walls, r1, 10, None, 1, inside, false));
        assert!(!may_move(&walls, r1, 1, inside, 10, None, false));
        // Onto a wall they are up; across gates as they were, unless a wall follows.
        assert_eq!(up_after(&walls, 0, None, [1].into_iter()), inside);
        assert_eq!(up_after(&walls, 0, None, [10, 19].into_iter()), None);
        assert_eq!(up_after(&walls, 1, inside, [10, 19].into_iter()), inside);
        assert_eq!(up_after(&walls, 1, inside, [0].into_iter()), None);
        assert_eq!(up_after(&walls, 11, None, [10, 1].into_iter()), Some(UpSide::Outside));
    }

    #[test]
    fn a_closed_gate_lets_only_its_side_through() {
        let mut walls = WallMap { size: 9, ..WallMap::default() };
        walls.tiles.insert(
            1,
            WallTile {
                realms: vec!["r1".into()],
                shut_to: vec!["r3".into()],
                ..WallTile::gate(true)
            },
        );
        assert!(may_step(&walls, Some("r1"), 1));
        assert!(!may_step(&walls, Some("r2"), 1));
        assert!(!may_step(&walls, None, 1));
        walls.tiles.get_mut(&1).unwrap().closed = false;
        assert!(may_step(&walls, Some("r2"), 1));
        assert!(!may_step(&walls, Some("r3"), 1));
    }

    #[test]
    fn stranded_on_a_foreign_wall_or_one_with_no_way_down() {
        let walls = ring();
        let (inside, outside) = (UpSide::Inside, UpSide::Outside);
        assert!(stranded_on_wall(&walls, Some("r2"), 1, inside));
        assert!(!stranded_on_wall(&walls, Some("r1"), 1, inside));
        assert!(!stranded_on_wall(&walls, Some("r1"), 1, outside));
        assert!(!stranded_on_wall(&walls, Some("r2"), 2, inside));
        let mut cut_off = ring();
        cut_off.inside.clear();
        assert!(stranded_on_wall(&cut_off, Some("r1"), 1, inside));
        assert!(!stranded_on_wall(&cut_off, Some("r1"), 1, outside));
    }

    /// A world with realm r1's city c1 and a wall and a gate of it, on plains.
    fn walled() -> WorldState {
        let terrain = TerrainMap {
            size: 32,
            tiles: vec![csp_shared::terrain::Terrain::Plains as u8; 32 * 32],
        };
        let mut world = crate::world::create_world(&terrain, 1);
        let json = serde_json::json!({
            "realms": [{"id": "r1", "userId": 1, "leaderId": "a1"}],
            "cities": [{"id": "c1", "name": "Ashford", "realmId": "r1", "townHallId": "c1-hall", "occupation": null}],
            "buildings": [
                {"id": "c1-hall", "kind": "townHall", "cityId": "c1", "x": 8, "y": 8},
                {"id": "w1", "kind": "wall", "cityId": "c1", "x": 5, "y": 5},
                {"id": "g1", "kind": "gate", "cityId": "c1", "x": 6, "y": 5}
            ]
        });
        world.realms = serde_json::from_value(json["realms"].clone()).expect("realms");
        world.cities = serde_json::from_value(json["cities"].clone()).expect("cities");
        world.buildings = serde_json::from_value(json["buildings"].clone()).expect("buildings");
        world
    }

    #[test]
    fn the_walls_fingerprint_changes_with_the_walls_and_stays_otherwise() {
        let mut world = walled();
        let fingerprint = walls_fingerprint(&world);
        let key = walls_key(&world);
        // What the wall map is not built from leaves it as it was.
        world.tick += 100;
        let mut road: Building = serde_json::from_value(serde_json::json!(
            {"id": "rd1", "kind": "road", "cityId": "c1", "x": 9, "y": 9}
        ))
        .expect("a road");
        world.buildings.push(road.clone());
        assert_eq!(walls_fingerprint(&world), fingerprint);
        assert_eq!(walls_key(&world), key);
        // A wall added, a gate closed, a city changing hands, an alliance: each changes it, as it
        // changes `walls_key`.
        let mut seen = vec![fingerprint];
        let changed = |world: &WorldState, seen: &mut Vec<u64>| {
            let f = walls_fingerprint(world);
            assert!(!seen.contains(&f), "the fingerprint changed");
            assert_ne!(walls_key(world), key);
            seen.push(f);
        };
        road.id = "w2".into();
        road.kind = BuildingKind::Wall;
        world.buildings.push(road);
        changed(&world, &mut seen);
        world.buildings.iter_mut().find(|b| b.id == "g1").expect("the gate").closed = Some(true);
        changed(&world, &mut seen);
        world.cities[0].realm_id = None;
        changed(&world, &mut seen);
        world.alliances.push(
            serde_json::from_value(serde_json::json!({"id": "al1", "name": "North", "leaderId": "r1",
                "members": [{"realmId": "r1", "joinedAt": 0, "leaving": null}], "invites": [], "army": []}))
            .expect("an alliance"),
        );
        changed(&world, &mut seen);
        // Back as it was, it is the same again.
        world.alliances.clear();
        world.cities[0].realm_id = Some("r1".into());
        world.buildings.iter_mut().find(|b| b.id == "g1").expect("the gate").closed = None;
        world.buildings.retain(|b| b.id != "w2");
        assert_eq!(walls_fingerprint(&world), fingerprint);
    }

    /// Times `walls_key` against `walls_fingerprint` on a city ringed by walls, as near the HQ.
    #[test]
    #[ignore = "a timing to read, not a check"]
    fn the_walls_fingerprint_is_cheaper_than_the_key() {
        let mut world = walled();
        for i in 0..2000 {
            let wall = serde_json::json!({"id": format!("ring{i}"), "kind": "wall", "cityId": "c1", "x": i % 32, "y": i / 32});
            world.buildings.push(serde_json::from_value(wall).expect("a wall"));
        }
        let time = |f: &dyn Fn()| {
            let from = std::time::Instant::now();
            for _ in 0..200 {
                f();
            }
            from.elapsed().as_secs_f64() * 1000.0 / 200.0
        };
        let key = time(&|| drop(std::hint::black_box(walls_key(&world))));
        let fingerprint = time(&|| {
            std::hint::black_box(walls_fingerprint(&world));
        });
        println!("walls_key {key:.3} ms, walls_fingerprint {fingerprint:.3} ms a call, 2000 walls");
    }
}
