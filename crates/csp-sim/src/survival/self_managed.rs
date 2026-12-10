//! What becomes of the people of a realm whose Leader died (`CONTEXT.md`: Self-managed city).

use super::*;

/// The resident at `i`, of a realm whose Leader died, now lives in one of `cities`, which just
/// became self-managed (`CONTEXT.md`: Self-managed city): they belong to no realm; away, they walk
/// home (`walk_home_if_away`); otherwise they keep only the orders an NPC city gives itself
/// (`NPC_ORDER_KINDS`). Also for a resident of no city left to go to.
pub fn to_self_managed(world: &mut WorldState, i: usize, cities: &[String], size: i32) {
    world.residents[i].owner = None;
    crate::world_index::residents_moved();
    let city = world.residents[i].city_id.clone().filter(|c| cities.contains(c));
    if let Some(city) = city {
        if walk_home_if_away(world, &city, i, size) {
            return;
        }
    }
    let r = &mut world.residents[i];
    if r.order.as_ref().is_some_and(|o| !is_npc_order(o)) {
        r.order = None;
    }
}

/// What the realm log says of each of `cities`, just self-managed: its name, town hall and how
/// many live there.
pub fn self_managed_cities(world: &WorldState, cities: &[String]) -> Vec<SelfManagedCity> {
    cities
        .iter()
        .filter_map(|id| {
            let c = city_by_id(world, id)?;
            let hall = town_hall_of(world, c)?;
            let residents =
                world.residents.iter().filter(|r| r.city_id.as_deref() == Some(id)).count();
            Some(SelfManagedCity {
                city_id: c.id.clone(),
                name: c.name.clone(),
                x: hall.x,
                y: hall.y,
                residents: residents as f64,
            })
        })
        .collect()
}

/// Of `cities`, the id of the one whose town hall is nearest a spot (`nearestCity`); `None` when
/// there is none.
pub fn nearest_city(
    world: &WorldState,
    cities: &[String],
    at: (i32, i32),
    size: i32,
) -> Option<String> {
    let mut best: Option<(&str, f64)> = None;
    for id in cities {
        let Some(city) = city_by_id(world, id) else { continue };
        let Some(hall) = town_hall_of(world, city) else { continue };
        let d = wrap_distance(size, at, (hall.x as i32, hall.y as i32));
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((&city.id, d));
        }
    }
    best.map(|(id, _)| id.to_string())
}

/// Sends the resident at `i`, of an NPC city, who is away from it home (`walkHomeIfAway`,
/// `npcHome`): one outside its area (`CONTEXT.md`: City area) who is not working one of its
/// workplaces. Returns whether they were sent.
pub fn walk_home_if_away(world: &mut WorldState, city_id: &str, i: usize, size: i32) -> bool {
    let r = &world.residents[i];
    let workplaces = city_by_id(world, city_id).and_then(|c| c.workplace_ids.as_ref());
    let at_work = match &r.order {
        Some(ResidentOrder::WorkAt(o)) => world.buildings.iter().any(|b| {
            b.id == o.building_id
                && (b.city_id.as_deref() == Some(city_id)
                    || workplaces.is_some_and(|w| w.contains(&b.id)))
        }),
        _ => false,
    };
    let Some(home) = npc_home(world, city_id) else { return false };
    let (x, y) = tile_of(r);
    if at_work || in_city_area(world, city_id, x, y, size) {
        return false;
    }
    let to = (home.x, home.y);
    walk_to(&mut world.residents[i], to);
    true
}
