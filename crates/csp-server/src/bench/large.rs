//! A world many times the live one, built in seconds (T134.1, ADR 0049): today's generated world
//! with more cities founded on its free land until it holds the number asked for.
//!
//! Each added city is founded in a world of its own that holds only the nodes near it, and what
//! came of it is moved over. Founding reads the whole world several times, so in the large world
//! itself the last of 3,000 cities would go through every building of the others.

use std::collections::{HashMap, HashSet};

use csp_shared::balance::{
    NpcCitySize, CITY_BUILDING_REACH, MAP_SIZE, NPC_PLAN_TICKS, NPC_TOWN, NPC_VILLAGE, TRADING_POST,
};
use csp_shared::footprint::{middle_of, FOOTPRINT};
use csp_shared::terrain::{tile_index, wrap, wrap_delta, wrap_distance, Terrain, TerrainMap};
use csp_shared::world::{Good, Heading, WorldState};
use csp_sim::caravans::place_caravans;
use csp_sim::cities::given_city_name;
use csp_sim::land_sites::{carriage_reach, LandSites};
use csp_sim::npc_cities::{
    found_npc_city, give_npc_horses, npc_site_fits_among, taken_ground, SiteWorld,
};
use csp_sim::placing::Ground;
use csp_sim::queries::carriages::caravan_food_for;
use csp_sim::queries::city::town_hall_of;
use csp_sim::queries::city_area::side as side_of;
use csp_sim::queries::names::placed;
use csp_sim::queries::trade_org::trade_org_hq;
use csp_sim::random::Mulberry32;
use csp_sim::starting_city::FARM_RING;
use csp_sim::terrain_gen::generate_terrain;
use csp_sim::trading_posts::{common_resource, found_trading_post, Region};
use csp_sim::world::{create_world, generate_world};
use csp_sim::world_index::forget_building_lookups;

use super::{plains, Scene};

/// Ticks the large scenes step before anything is counted: one planning pass of every NPC city
/// (`NPC_PLAN_TICKS`), in which the caravans also find their ways.
pub const LARGE_WARM_UP: usize = NPC_PLAN_TICKS as usize;

/// Of the cities added, one in this many is a trading post with a caravan of its own.
const POST_EVERY: usize = 10;
/// Of the others, one in this many is a town and the rest villages.
const TOWN_EVERY: usize = 3;

/// How near a resource node is to an added city for the city to be founded with it in mind (its
/// farms keep off it, a post works the nearest of the commonest kind).
const NODES_WITHIN: i32 = 300;

/// The world of `bench-sim large-<count>`: the full-size generated world of seed 1 with `count`
/// cities. Its open Plains hold about 1,800; for more, `fill` levels land under them.
pub fn large(count: usize) -> Scene {
    let terrain = generate_terrain(1, MAP_SIZE);
    let world = generate_world(&terrain, 1);
    let mut scene = fill(Scene { world, terrain, warm_up: 0 }, count);
    scene.warm_up = LARGE_WARM_UP;
    scene
}

/// What an added city is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Post,
    Town,
    Village,
}

impl Kind {
    /// The kind the next city should be, after `posts` and `towns` among `all` added.
    fn next(all: usize, posts: usize, towns: usize) -> Kind {
        if posts * POST_EVERY <= all {
            Kind::Post
        } else if towns * TOWN_EVERY <= all - posts {
            Kind::Town
        } else {
            Kind::Village
        }
    }

    /// The size it is founded with.
    fn size(self) -> NpcCitySize {
        match self {
            Kind::Post => {
                NpcCitySize { size: TRADING_POST.size, farms: TRADING_POST.farms, ..NPC_TOWN }
            }
            Kind::Town => NPC_TOWN,
            Kind::Village => NPC_VILLAGE,
        }
    }

    /// Tiles along each side of its square with the ring round it, which has to be open.
    fn ringed(self) -> i32 {
        self.size().size as i32 + 2 * FARM_RING
    }

    /// Tiles along each side of all the ground it may take: its farms stand on the ring's outer
    /// tiles and reach past it.
    fn across(self) -> i32 {
        let farm = FOOTPRINT.get("farm").expect("a footprint");
        self.ringed() + 2 * (farm - 1)
    }
}

/// Where a city is added: its top-left wall tile and what it is.
struct Site {
    x: i32,
    y: i32,
    kind: Kind,
}

/// Adds cities to the scene until it has `count`: trading posts with their caravans, towns and
/// villages, spread over all the land the Trade Org HQ's carriages reach. The caravans of the
/// whole world then stand somewhere on their ways instead of all at the HQ.
///
/// When the open Plains don't hold that many, the Forest and Hills under the added cities, and only
/// there, become Plains. Panics when even that gives too few sites.
pub fn fill(scene: Scene, count: usize) -> Scene {
    let Scene { mut world, mut terrain, warm_up } = scene;
    let mut rng = Mulberry32::new((world.seed * 6_700_417 + 134) as f64);
    let mut rand = || rng.next();
    let missing = count.saturating_sub(world.cities.len());
    let mut sites = sites(&world, &terrain, &terrain, missing, &mut rand);
    if sites.len() < missing {
        eprintln!(
            "open Plains hold {} of the {missing} cities to add: their Forest and Hills are levelled",
            sites.len()
        );
        let level = levelled(&terrain);
        sites = self::sites(&world, &terrain, &level, missing, &mut rand);
        let nodes: HashSet<usize> =
            world.nodes.iter().map(|n| tile_index(terrain.size, n.x as i32, n.y as i32)).collect();
        for s in &sites {
            level_under(&mut terrain, s, &nodes);
        }
    }
    assert_eq!(sites.len(), missing, "the land has no room for {count} cities");
    // Founding reads only what is near: an empty world with the near nodes does.
    let mut empty = create_world(&plains(1), world.seed);
    empty.nodes.clear();
    for &Site { x, y, kind } in &sites {
        let mut own = empty.clone();
        own.tick = world.tick;
        own.next_id = world.next_id;
        own.nodes = world
            .nodes
            .iter()
            .filter(|n| {
                wrap_delta(x, n.x as i32, terrain.size).abs() <= NODES_WITHIN
                    && wrap_delta(y, n.y as i32, terrain.size).abs() <= NODES_WITHIN
            })
            .cloned()
            .collect();
        forget_building_lookups();
        match kind {
            Kind::Post => {
                // A node with a workplace on it, of a post from before, is not there to take.
                own.nodes.retain(|n| !world.buildings.iter().any(|b| (b.x, b.y) == (n.x, n.y)));
                let side = f64::from(2 * NODES_WITHIN);
                let (x0, y0) = (f64::from(x - NODES_WITHIN), f64::from(y - NODES_WITHIN));
                let near = Region { x: x0, y: y0, width: side, height: side };
                let resource = common_resource(&own, &near);
                found_trading_post(&mut own, &terrain, x, y, resource, &mut rand);
            }
            Kind::Town | Kind::Village => {
                let id = found_npc_city(&mut own, &terrain, &kind.size(), x, y, &mut rand, None);
                give_npc_horses(&mut own, &terrain, &id);
            }
        }
        for city in &mut own.cities {
            city.name = given_city_name(&world, &city.name);
        }
        world.next_id = own.next_id;
        world.cities.append(&mut own.cities);
        world.buildings.append(&mut own.buildings);
        world.residents.append(&mut own.residents);
        world.horses.append(&mut own.horses);
        world.piles.append(&mut own.piles);
    }
    forget_building_lookups();
    place_caravans(&mut world);
    put_caravans_on_the_road(&mut world, &terrain, &mut rand);
    Scene { world, terrain, warm_up }
}

/// The terrain with its Forest and Hills as Plains: carriages drive on all three, so what a carriage
/// reaches stays the same.
fn levelled(terrain: &TerrainMap) -> TerrainMap {
    let level = |&t: &u8| {
        if t == Terrain::Forest as u8 || t == Terrain::Hills as u8 {
            Terrain::Plains as u8
        } else {
            t
        }
    };
    TerrainMap { size: terrain.size, tiles: terrain.tiles.iter().map(level).collect() }
}

/// Makes the Forest and Hills on the ground a site takes Plains, but for the nodes' own tiles.
fn level_under(terrain: &mut TerrainMap, site: &Site, nodes: &HashSet<usize>) {
    let across = site.kind.across();
    let out = (across - site.kind.size().size as i32) / 2;
    for y in site.y - out..site.y - out + across {
        for x in site.x - out..site.x - out + across {
            let t = tile_index(terrain.size, wrap(x, terrain.size), wrap(y, terrain.size));
            let rough = [Terrain::Forest as u8, Terrain::Hills as u8].contains(&terrain.tiles[t]);
            if rough && !nodes.contains(&t) {
                terrain.tiles[t] = Terrain::Plains as u8;
            }
        }
    }
}

/// Sites for `count` more cities, spread over the land the HQ's carriages reach, or over all land
/// in a world with no HQ, as far apart as still gives enough of them.
/// They are sites on `level`: the terrain itself, or `levelled`.
fn sites(
    world: &WorldState,
    terrain: &TerrainMap,
    level: &TerrainMap,
    count: usize,
    rand: &mut dyn FnMut() -> f64,
) -> Vec<Site> {
    if count == 0 {
        return Vec::new();
    }
    let land = LandSites::of(world, terrain);
    let ground = taken_ground(world, level);
    let reached = reached_by_hq(world, terrain);
    let nobody = SiteWorld::new(&create_world(&plains(1), 0));
    let size = terrain.size;
    let open = OpenGround::of(level, &ground);
    let mut middles = Vec::new();
    for y in (0..size).step_by(SITE_STEP) {
        for x in (0..size).step_by(SITE_STEP) {
            if open.square(x, y, Kind::Village.ringed())
                && reached.as_ref().is_none_or(|r| r[tile_index(size, x, y)])
            {
                middles.push((x, y));
            }
        }
    }
    for i in (1..middles.len()).rev() {
        middles.swap(i, (rand() * (i + 1) as f64) as usize);
    }
    // Nearer than `CITY_BUILDING_REACH` to another city's walls, the two would be one.
    // No added farm comes onto what stands within it either.
    let built: Vec<(i32, i32, i32)> =
        world.buildings.iter().map(|b| (b.x as i32, b.y as i32, side_of(b.kind))).collect();
    let apart_from_the_old = |x: i32, y: i32, side: i32| {
        let gap = CITY_BUILDING_REACH as i32 + 1;
        let near = |d: i32, its: i32| d + its > -gap && d < side + gap;
        !built
            .iter()
            .any(|b| near(wrap_delta(x, b.0, size), b.2) && near(wrap_delta(y, b.1, size), b.2))
    };
    let fits = |x: i32, y: i32, kind: Kind| {
        let side = kind.size().size as i32;
        let (x, y) = (x - side / 2, y - side / 2);
        let site = Site { x, y, kind };
        let fits = land.clear(x, y, side, FARM_RING)
            && apart_from_the_old(x, y, side)
            && npc_site_fits_among(&nobody, level, &kind.size(), x, y, &ground, false);
        fits.then_some(site)
    };
    let closest = Kind::Village.across();
    let mut apart = ((middles.len() * SITE_STEP * SITE_STEP / count) as f64).sqrt() as i32;
    loop {
        apart = apart.max(closest);
        let sites = pick(&middles, apart, count, &open, &fits);
        if sites.len() >= count {
            return sites;
        }
        if apart == closest {
            break;
        }
        apart = apart * 9 / 10;
    }
    // Taken at random they leave gaps no city fits in. Row by row holds the most; those too many
    // are left out all over the map.
    middles.sort_unstable_by_key(|&(x, y)| (y, x));
    let mut sites = pick(&middles, closest, usize::MAX, &open, &fits);
    while sites.len() > count {
        sites.swap_remove((rand() * sites.len() as f64) as usize);
    }
    sites
}

/// How far apart the tiles tried as a city's middle lie.
const SITE_STEP: usize = 4;

/// A middle taken (x, y) and how far its city reaches across.
type Taken = (i32, i32, i32);

/// Takes the middles in their order as cities `apart` or more from each other (the longer of the
/// two directions), and never on each other's ground, until there are `count`.
fn pick(
    middles: &[(i32, i32)],
    apart: i32,
    count: usize,
    open: &OpenGround,
    fits: &dyn Fn(i32, i32, Kind) -> Option<Site>,
) -> Vec<Site> {
    // The middles taken, by squares no smaller than the farthest two can matter to each other.
    let square = apart.max(Kind::Town.across()).max(Kind::Post.across());
    let mut taken: HashMap<(i32, i32), Vec<Taken>> = HashMap::new();
    let mut sites: Vec<Site> = Vec::new();
    let (mut posts, mut towns) = (0, 0);
    for &(x, y) in middles {
        if sites.len() == count {
            break;
        }
        let room = |across: i32| {
            let (sx, sy) = (x / square, y / square);
            let near = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (sx + dx, sy + dy)));
            near.filter_map(|s| taken.get(&s)).flatten().all(|&(ox, oy, other)| {
                (x - ox).abs().max((y - oy).abs()) >= apart.max((across + other + 1) / 2)
            })
        };
        // A post or a town where one is due and has room, else a village.
        let site = [Kind::next(sites.len(), posts, towns), Kind::Village]
            .into_iter()
            .filter(|k| open.square(x, y, k.ringed()) && room(k.across()))
            .find_map(|k| fits(x, y, k));
        let Some(site) = site else { continue };
        posts += usize::from(site.kind == Kind::Post);
        towns += usize::from(site.kind == Kind::Town);
        taken.entry((x / square, y / square)).or_default().push((x, y, site.kind.across()));
        sites.push(site);
    }
    sites
}

/// How many tiles a city can't stand on lie above and left of each tile, so that whether a square
/// is free of them is four lookups.
struct OpenGround {
    size: i32,
    shut: Vec<u32>,
}

impl OpenGround {
    fn of(terrain: &TerrainMap, ground: &Ground) -> OpenGround {
        let size = terrain.size;
        let row = size as usize + 1;
        let mut shut = vec![0u32; row * row];
        for y in 0..size {
            let mut in_row = 0;
            for x in 0..size {
                let plain = terrain.tiles[tile_index(size, x, y)] == Terrain::Plains as u8;
                in_row += u32::from(!plain || !ground.free(x, y));
                let at = (y as usize + 1) * row + x as usize + 1;
                shut[at] = shut[at - row] + in_row;
            }
        }
        OpenGround { size, shut }
    }

    /// Whether a square `across` tiles wide with its middle at (x, y) is all open and on the map.
    fn square(&self, x: i32, y: i32, across: i32) -> bool {
        let (x0, y0) = (x - across / 2, y - across / 2);
        let (x1, y1) = (x0 + across, y0 + across);
        if x0 < 0 || y0 < 0 || x1 > self.size || y1 > self.size {
            return false;
        }
        let shut = |x: i32, y: i32| self.shut[y as usize * (self.size as usize + 1) + x as usize];
        shut(x1, y1) + shut(x0, y0) == shut(x0, y1) + shut(x1, y0)
    }
}

/// The tiles the HQ's carriages drive to on the terrain alone, by tile index; none with no HQ.
fn reached_by_hq(world: &WorldState, terrain: &TerrainMap) -> Option<Vec<bool>> {
    Some(carriage_reach(terrain, hall_middle(world, &trade_org_hq(world)?.id, terrain.size)?))
}

/// The middle tile of a city's town hall.
fn hall_middle(world: &WorldState, city_id: &str, size: i32) -> Option<(i32, i32)> {
    let city = world.cities.iter().find(|c| c.id == city_id)?;
    Some(middle_of(placed(town_hall_of(world, city)?), size))
}

/// Every caravan with its crew, carriage and horse goes to a random place between the HQ and its
/// post, every other one on its way home, with the Food its crew keep on board.
fn put_caravans_on_the_road(
    world: &mut WorldState,
    terrain: &TerrainMap,
    rand: &mut dyn FnMut() -> f64,
) {
    let size = terrain.size;
    let Some(hq) = trade_org_hq(world).and_then(|c| hall_middle(world, &c.id, size)) else {
        return;
    };
    let Some(reached) = reached_by_hq(world, terrain) else { return };
    let ground = taken_ground(world, terrain);
    for i in 0..world.caravans.len() {
        let Some(post) = hall_middle(world, &world.caravans[i].post_id, size) else { continue };
        let far = wrap_distance(size, hq, post);
        // A place off the straight way where a carriage can stand, as near it as there is one.
        let along = 0.1 + 0.8 * rand();
        let on = |from: i32, to: i32| {
            wrap(from + (f64::from(wrap_delta(from, to, size)) * along) as i32, size)
        };
        let Some((x, y)) = nearest_stand(
            (on(hq.0, post.0), on(hq.1, post.1)),
            far as i32,
            &ground,
            &reached,
            size,
        ) else {
            continue;
        };
        let (x, y) = (f64::from(x), f64::from(y));
        let caravan = &mut world.caravans[i];
        caravan.heading = if i % 2 == 0 { Heading::Post } else { Heading::Hq };
        let food = caravan_food_for(caravan.escort_ids.len() as f64);
        let crew: HashSet<&String> =
            caravan.escort_ids.iter().chain(caravan.driver_id.as_ref()).collect();
        for r in world.residents.iter_mut().filter(|r| crew.contains(&r.id)) {
            (r.x, r.y) = (x, y);
        }
        let carriage = world.carriages.iter_mut().find(|k| k.id == caravan.carriage_id);
        let carriage = carriage.expect("a caravan's carriage");
        (carriage.x, carriage.y) = (x, y);
        carriage.load.insert(Good::Food, food);
        for h in world.horses.iter_mut().filter(|h| Some(&h.id) == carriage.horse_id.as_ref()) {
            (h.x, h.y) = (x, y);
        }
    }
}

/// The tile nearest to (x, y), ring by ring up to `within`, that the HQ's carriages reach and
/// nothing stands on.
fn nearest_stand(
    (x, y): (i32, i32),
    within: i32,
    ground: &Ground,
    reached: &[bool],
    size: i32,
) -> Option<(i32, i32)> {
    (0..=within.max(1)).find_map(|r| {
        let ring = (-r..=r).flat_map(|d| [(d, -r), (d, r), (-r, d), (r, d)]);
        ring.map(|(dx, dy)| (wrap(x + dx, size), wrap(y + dy, size)))
            .find(|&(tx, ty)| reached[(ty * size + tx) as usize] && ground.free(tx, ty))
    })
}
