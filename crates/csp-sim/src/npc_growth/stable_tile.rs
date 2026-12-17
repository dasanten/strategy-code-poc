//! Where an NPC city puts its stable (`npc_growth`).

use super::*;

/// Where an NPC city puts its stable (`stableTile`): over its horses when one fits there, off its
/// streets unless they stand on one; else where it would put a house.
pub fn stable_tile(
    world: &WorldState,
    city: &City,
    home: &Building,
    terrain: &TerrainMap,
    rings: Option<&Rings>,
) -> Option<(i32, i32)> {
    let size = terrain.size;
    let horses: Vec<_> =
        world.horses.iter().filter(|h| owns_horse(HorseOwner::City(&city.id), h)).collect();
    if let Some(first) = horses.first() {
        let area: HashSet<(i32, i32)> =
            city_area_tiles(world, &city.id, size).into_iter().collect();
        let ground = Ground::new(world, terrain, []);
        let side = FOOTPRINT.get("stable").expect("a footprint");
        let middle = side / 2;
        let far = side - 1;
        let (fx, fy) = (first.x as i32, first.y as i32);
        let mut corners = vec![(wrap(fx - middle, size), wrap(fy - middle, size))];
        corners.extend(footprint_tiles(at_kind(BuildingKind::Stable, fx - far, fy - far), size));
        let over: Vec<(i32, i32)> = corners
            .into_iter()
            .filter(|&(x, y)| {
                horses.iter().all(|h| {
                    covers(at_kind(BuildingKind::Stable, x, y), h.x as i32, h.y as i32, size)
                })
            })
            .collect();
        let lanes = layout_plan(world, city, home, rings.map(Rings::gate_at), size);
        let in_area = |tx: i32, ty: i32| area.contains(&(tx, ty));
        let off_street =
            |tx: i32, ty: i32| in_area(tx, ty) && !lanes.as_ref().is_some_and(|l| l.street(tx, ty));
        let allowed: [&dyn Fn(i32, i32) -> bool; 2] = [&off_street, &in_area];
        for allowed in allowed {
            for &(x, y) in &over {
                if ground.fits(BuildingKind::Stable, x, y, Some(allowed)) {
                    return Some((x, y));
                }
            }
        }
    }
    house_tile(world, city, home, terrain, rings, BuildingKind::Stable)
}
