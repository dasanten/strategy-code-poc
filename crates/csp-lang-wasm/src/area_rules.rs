//! City areas for the client (T122.7, `CONTEXT.md`: City area): `csp-sim`'s own rules, asked of
//! the buildings the client passes in rather than of the mirror, as the client draws and checks
//! areas from the buildings it knows, those it remembers out of sight too (Last seen), which the
//! mirror doesn't hold. Each call crosses once with a typed array of buildings and answers for all
//! the tiles it is asked about.
//!
//! A building is four numbers: its north-west tile `x`, `y`, its kind as its place in
//! `BuildingKind::ALL` (the client's `BUILDING_KINDS`), and its city, a number the client gives
//! each city it asks about (-1 for none), plus 1000 when it is a construction site.

use std::cell::Cell;
use std::collections::HashMap;

use csp_shared::world::{Building, BuildingKind, City, ConstructionSite, WorldState};
use csp_sim::queries::city_area;
use csp_sim::queries::reach::Reaches;
use wasm_bindgen::prelude::wasm_bindgen;

/// What the client adds to a building's city number when it is a site.
const SITE: i32 = 1000;

thread_local! {
    /// Each world built here gets a `next_id` of its own, so `csp-sim`'s building lookups, cached
    /// by the world they were read from, never take one for another.
    static WORLDS: Cell<u64> = const { Cell::new(0) };
}

/// A world of just these buildings, each of the city `"<n>"` its number names.
fn world_of(buildings: &[i32]) -> Result<WorldState, String> {
    if !buildings.len().is_multiple_of(4) {
        return Err("buildings come four numbers each".into());
    }
    let next_id = WORLDS.with(|n| {
        n.set(n.get() + 1);
        n.get()
    });
    let mut world = WorldState { next_id, ..WorldState::default() };
    for (i, b) in buildings.as_chunks::<4>().0.iter().enumerate() {
        let kind = *usize::try_from(b[2])
            .ok()
            .and_then(|k| BuildingKind::ALL.get(k))
            .ok_or_else(|| format!("no building kind {}", b[2]))?;
        // A site of no city is -1 + `SITE`.
        let (city, site) = if b[3] >= SITE - 1 { (b[3] - SITE, true) } else { (b[3], false) };
        let city_id = (city >= 0).then(|| city.to_string());
        world.buildings.push(building(i, kind, (b[0], b[1]), city_id, site));
    }
    Ok(world)
}

/// The building `i` of those passed in, with only what the area rules read of one.
fn building(
    i: usize,
    kind: BuildingKind,
    (x, y): (i32, i32),
    city_id: Option<String>,
    site: bool,
) -> Building {
    Building {
        id: format!("b{i}"),
        kind,
        city_id,
        realm_id: None,
        x: f64::from(x),
        y: f64::from(y),
        stock: None,
        site: site.then(|| ConstructionSite { delivered: Default::default(), work: 0.0 }),
        teardown: None,
        closed: None,
        damage: None,
        breedings: None,
        decay: None,
        repair: None,
        ruined_at: None,
        material: None,
        topic: None,
    }
}

/// The reaches of the cities a client knows (`Reaches`, `CONTEXT.md`: Reach), worked out once for
/// its buildings and then asked about whatever moves.
#[wasm_bindgen]
pub struct CityReaches {
    reaches: Reaches,
    /// The cities' ids, and each one's place among them.
    ids: Vec<String>,
    numbers: HashMap<String, i32>,
    of_buildings: Vec<i32>,
}

/// What `CityReaches::new` is told of a building that doesn't simply stand.
const UNFINISHED: i32 = 1;
const RUINED: i32 = 2;

#[wasm_bindgen]
impl CityReaches {
    /// `buildings` are five numbers each: `x`, `y`, the kind's place in `BuildingKind::ALL`, the
    /// place in `city_ids` of its city or of the city whose books it is on (-1 for none), and 0
    /// for one that stands, 1 for a construction site, 2 for a ruin. `city_ids` are the cities' ids,
    /// one per line, read for which city is older on a tie.
    #[wasm_bindgen(constructor)]
    pub fn new(buildings: &[i32], city_ids: &str, size: i32) -> Result<CityReaches, String> {
        if !buildings.len().is_multiple_of(5) {
            return Err("buildings come five numbers each".into());
        }
        let ids: Vec<&str> =
            if city_ids.is_empty() { Vec::new() } else { city_ids.split('\n').collect() };
        let mut world = world_of(&[])?;
        for (i, b) in buildings.as_chunks::<5>().0.iter().enumerate() {
            let kind = *usize::try_from(b[2])
                .ok()
                .and_then(|k| BuildingKind::ALL.get(k))
                .ok_or_else(|| format!("no building kind {}", b[2]))?;
            let city_id = usize::try_from(b[3]).ok().and_then(|c| ids.get(c));
            let city_id = city_id.map(|id| (*id).to_string());
            let mut made = building(i, kind, (b[0], b[1]), city_id, b[4] == UNFINISHED);
            made.ruined_at = (b[4] == RUINED).then_some(0.0);
            world.buildings.push(made);
        }
        let reaches = Reaches::of(&world, size);
        let numbers: HashMap<String, i32> =
            ids.iter().enumerate().map(|(n, id)| ((*id).to_string(), n as i32)).collect();
        let of_buildings = (0..world.buildings.len())
            .map(|i| number(&numbers, reaches.city_of_building(&world, i)))
            .collect();
        let ids = ids.into_iter().map(str::to_string).collect();
        Ok(CityReaches { reaches, ids, numbers, of_buildings })
    }

    /// The city whose reach each building is in (`Reaches::city_of_building`), by its place in
    /// `city_ids`, -1 for none, in the buildings' order.
    #[wasm_bindgen(js_name = ofBuildings)]
    pub fn of_buildings(&self) -> Vec<i32> {
        self.of_buildings.clone()
    }

    /// The city whose reach each of `things` is in (`Reaches::city_of`), by its place in
    /// `city_ids`, -1 for none. A thing is three numbers: its tile `x`, `y` and the place in
    /// `city_ids` of its home city, -1 for none: a resident, horse, carriage or a bare tile.
    #[wasm_bindgen(js_name = ofThings)]
    pub fn of_things(&self, things: &[i32]) -> Vec<i32> {
        let things = things.as_chunks::<3>().0.iter();
        things
            .map(|t| {
                let home = usize::try_from(t[2]).ok().and_then(|c| self.ids.get(c));
                let home = home.map(String::as_str);
                number(&self.numbers, self.reaches.city_of(home, f64::from(t[0]), f64::from(t[1])))
            })
            .collect()
    }
}

fn number(numbers: &HashMap<String, i32>, id: Option<&str>) -> i32 {
    id.and_then(|id| numbers.get(id)).copied().unwrap_or(-1)
}

/// Every tile in the area of city `city` among `buildings` (`cityAreaTiles`), each once, as
/// `x, y` pairs.
#[wasm_bindgen(js_name = cityAreaTiles)]
pub fn city_area_tiles(buildings: &[i32], city: i32, size: i32) -> Result<Vec<i32>, String> {
    let world = world_of(buildings)?;
    let tiles = city_area::city_area_tiles(&world, &city.to_string(), size);
    Ok(tiles.into_iter().flat_map(|(x, y)| [x, y]).collect())
}

/// For each tile of `tiles` (`x, y` pairs), whether it lies in the area of city `city` among
/// `buildings` or within `reach` tiles of it (`inCityArea`, `nearCityArea`): 1 or 0.
#[wasm_bindgen(js_name = nearCityArea)]
pub fn near_city_area(
    buildings: &[i32],
    city: i32,
    tiles: &[i32],
    reach: f64,
    size: i32,
) -> Result<Vec<u8>, String> {
    let world = world_of(buildings)?;
    let id = city.to_string();
    Ok(tiles
        .as_chunks::<2>()
        .0
        .iter()
        .map(|t| {
            let (x, y) = (f64::from(t[0]), f64::from(t[1]));
            u8::from(city_area::near_city_area(&world, &id, x, y, reach, size))
        })
        .collect())
}

/// The cities whose area tile (x, y) lies in (`cityIdsAt`), by their numbers, in the order of
/// their first building among `buildings`.
#[wasm_bindgen(js_name = cityIdsAt)]
pub fn city_ids_at(buildings: &[i32], x: i32, y: i32, size: i32) -> Result<Vec<i32>, String> {
    let world = world_of(buildings)?;
    Ok(city_area::city_ids_at(&world, f64::from(x), f64::from(y), size)
        .iter()
        .filter_map(|id| id.parse().ok())
        .collect())
}

/// Which city each of `buildings` belongs to (`cityMembership`, `CONTEXT.md`: City building): for
/// each building, in order, the place in `city_ids` of its city, -1 for none. `city_ids` are the
/// cities' ids, one per line, read for which city is older on a tie (`idNumber`); `halls` the place
/// among `buildings` of each one's town hall, -1 when it isn't among them. The buildings' own city
/// numbers are not read: membership is worked out from the town halls outward.
#[wasm_bindgen(js_name = cityMembership)]
pub fn city_membership(
    buildings: &[i32],
    city_ids: &str,
    halls: &[i32],
    size: i32,
) -> Result<Vec<i32>, String> {
    let mut world = world_of(buildings)?;
    let ids: Vec<&str> =
        if city_ids.is_empty() { Vec::new() } else { city_ids.split('\n').collect() };
    if ids.len() != halls.len() {
        return Err("one town hall for each city".into());
    }
    for (id, &hall) in ids.iter().zip(halls) {
        // Built, not read: a reader of `City` would add about 15 KB to the module.
        world.cities.push(City {
            id: (*id).to_string(),
            name: String::new(),
            game_name: None,
            realm_id: None,
            town_hall_id: format!("b{hall}"),
            trade_org: None,
            workplace_ids: None,
            scouted: None,
            former_player: None,
            occupation: None,
            outsiders: None,
            alarmed_attackers: None,
            layout: None,
            outweighed: None,
            threats: None,
            danger_places: None,
            temperament: None,
            stance: None,
            retaliating: None,
        });
    }
    let members = city_area::city_membership(&world, size);
    Ok((0..world.buildings.len())
        .map(|i| {
            members
                .get(&format!("b{i}"))
                .and_then(|c| ids.iter().position(|id| id == c))
                .map_or(-1, |p| p as i32)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn membership_answers_as_csp_sim_does() {
        let size = 64;
        let hall = kind(BuildingKind::TownHall);
        // Two halls; houses chain from each; one house far from both.
        let b = [
            10, 10, hall, -1, 15, 10, HOUSE, -1, 18, 10, HOUSE, -1, 40, 40, hall, -1, 44, 40,
            HOUSE, -1, 60, 20, HOUSE, -1, 20, 10, HOUSE, 999,
        ];
        let got = city_membership(&b, "c2\nc7", &[0, 3], size).unwrap();
        assert_eq!(got, [0, 0, 0, 1, 1, -1, -1]);
        assert_eq!(city_membership(&b, "", &[], size).unwrap(), [-1; 7]);
        assert!(city_membership(&b, "c2", &[], size).is_err());
    }

    const HOUSE: i32 = 1;

    fn kind(k: BuildingKind) -> i32 {
        BuildingKind::ALL.iter().position(|x| *x == k).unwrap() as i32
    }

    #[test]
    fn reads_the_kinds_in_their_order() {
        assert_eq!(kind(BuildingKind::House), HOUSE);
    }

    #[test]
    fn answers_as_csp_sim_does_on_the_same_buildings() {
        let size = 64;
        let b = [10, 10, HOUSE, 0, 30, 30, HOUSE, 1, 12, 10, HOUSE, 1000];
        let world = world_of(&b).unwrap();
        let ours = city_area_tiles(&b, 0, size).unwrap();
        let theirs: Vec<i32> = city_area::city_area_tiles(&world, "0", size)
            .into_iter()
            .flat_map(|(x, y)| [x, y])
            .collect();
        assert_eq!(ours, theirs);
        assert!(!ours.is_empty());
        assert_eq!(near_city_area(&b, 0, &[10, 10, 31, 31], 0.0, size).unwrap(), [1, 0]);
        assert_eq!(city_ids_at(&b, 31, 31, size).unwrap(), [1]);
        // A site counts toward no area.
        assert!(city_area_tiles(&[12, 10, HOUSE, 1000], 0, size).unwrap().is_empty());
    }

    #[test]
    fn reaches_answer_by_the_clients_numbers() {
        let mine = kind(BuildingKind::Mine);
        // c7 at home on (10, 10), c2 on (200, 10): a mine, a site and a ruin beside c7, one on
        // c2's books.
        let b = [
            [10, 10, HOUSE, 0, 0],
            [200, 10, HOUSE, 1, 0],
            [30, 10, mine, -1, 0],
            [40, 10, mine, -1, 1],
            [50, 10, mine, -1, 2],
            [140, 10, mine, 1, 0],
        ];
        let r = CityReaches::new(&b.concat(), "c7\nc2", 512).unwrap();
        assert_eq!(r.of_buildings(), [0, 1, 0, -1, -1, 1]);
        // In the city; on the way to the mine, its own and a stranger; far off.
        let things = [[12, 12, -1], [20, 10, 0], [20, 10, 1], [300, 300, 0]];
        assert_eq!(r.of_things(&things.concat()), [0, 0, -1, -1]);
        assert!(CityReaches::new(&[1, 2, 3], "", 512).is_err());
    }

    #[test]
    fn never_takes_one_worlds_lookup_for_anothers() {
        let size = 64;
        for (x, want) in [(10, [1u8]), (40, [0u8]), (10, [1u8])] {
            assert_eq!(near_city_area(&[x, 10, HOUSE, 0], 0, &[10, 10], 0.0, size).unwrap(), want);
        }
    }
}
