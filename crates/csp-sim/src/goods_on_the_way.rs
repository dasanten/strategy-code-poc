//! Goods on the way (`CONTEXT.md`: Goods in the top bar; Daniel, 2026-12-12): what will reach a
//! realm's storages without a new order, shown beside the stored amounts so the top bar moves
//! while the first loads are still walking home. Only what the Player is told: what counts as
//! the realm's stock (costs, scripts) stays what its storages hold.
//!
//! Two parts: what lies on the piles of the workplaces the realm's residents work
//! (`workplace_worked`, so a crew away carrying its output still counts its pile), and what its
//! living residents carry, Food only beyond their own food (`OWN_FOOD`), which they keep.

use csp_shared::balance::OWN_FOOD;
use csp_shared::protocol::OnTheWay;
use csp_shared::world::{Good, Resident, Stock, WorldState};

use crate::queries::building::building_pile;
use crate::vein_stands::workplace_worked;
use crate::world_index::building_by_id;

/// Whether a resident is alive, Down ones too.
fn living(r: &Resident) -> bool {
    r.health > 0.0 || r.down_until.is_some()
}

fn add(to: &mut Stock, good: Good, units: f64) {
    if units > 0.0 {
        *to.entry(good).or_insert(0.0) += units;
    }
}

/// What a resident carries towards a storage: all they carry, Food beyond their own food.
fn carried_on_the_way(r: &Resident) -> impl Iterator<Item = (Good, f64)> + '_ {
    r.carried.iter().map(|(&good, &units)| {
        let units = if good == Good::Food { units - OWN_FOOD.min(units) } else { units };
        (good, units)
    })
}

/// The goods on the way to realm `realm_id`'s storages, for the whole realm and by city
/// (`OnTheWay`): each workplace's pile counted once for the realm, and once for each city whose
/// residents work it.
pub fn goods_on_the_way(world: &WorldState, realm_id: &str) -> OnTheWay {
    let mut out = OnTheWay::default();
    // Each workplace worked, with the cities of those who work it, in the order first found.
    let mut worked: Vec<(&str, Vec<&str>)> = Vec::new();
    // all: the realm's residents wherever they are, awake or not; asked once per client and tick.
    for r in world.residents.iter().filter(|r| living(r) && r.owner.as_deref() == Some(realm_id)) {
        let city = r.city_id.as_deref();
        for (good, units) in carried_on_the_way(r) {
            add(&mut out.realm.carried, good, units);
            if let Some(city) = city {
                add(&mut out.cities.entry(city.to_string()).or_default().carried, good, units);
            }
        }
        let Some(id) = workplace_worked(r) else { continue };
        let at = match worked.iter().position(|(w, _)| *w == id) {
            Some(i) => i,
            None => {
                worked.push((id, Vec::new()));
                worked.len() - 1
            }
        };
        if let Some(city) = city {
            if !worked[at].1.contains(&city) {
                worked[at].1.push(city);
            }
        }
    }
    for (id, cities) in worked {
        let Some(b) = building_by_id(world, id) else { continue };
        let Some(pile) = building_pile(world, b) else { continue };
        for (&good, &units) in &pile.goods {
            add(&mut out.realm.piles, good, units);
            for city in &cities {
                add(&mut out.cities.entry(city.to_string()).or_default().piles, good, units);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use csp_shared::world::{Building, BuildingKind, Pile, ResidentOrder, Tile, WorkOrder};
    use serde_json::json;

    use super::*;

    fn resident(id: &str, owner: &str, city: Option<&str>, carried: Stock) -> Resident {
        let mut r: Resident = serde_json::from_value(json!({
            "id": id, "name": id, "owner": owner, "cityId": city, "x": 0, "y": 0,
            "stats": {
                "strength": { "base": 10, "trained": 0 }, "endurance": { "base": 10, "trained": 0 },
                "agility": { "base": 10, "trained": 0 }, "intellect": { "base": 10, "trained": 0 }
            },
            "skills": {}, "health": 100, "hunger": 100, "bornAt": 0, "lifespan": 1e9,
            "carried": {}, "order": null
        }))
        .unwrap();
        r.carried = carried;
        r
    }

    fn works(mut r: Resident, building: &str) -> Resident {
        r.order = Some(ResidentOrder::WorkAt(WorkOrder {
            building_id: building.into(),
            at: Tile { x: 5.0, y: 5.0 },
            progress: 0.0,
            makes: None,
            mends: false,
        }));
        r
    }

    fn stock(pairs: &[(Good, f64)]) -> Stock {
        pairs.iter().copied().collect()
    }

    fn quarry() -> Building {
        serde_json::from_value(
            json!({ "id": "q1", "kind": "quarry", "cityId": null, "x": 5, "y": 5 }),
        )
        .unwrap()
    }

    #[test]
    fn counts_worked_piles_once_and_what_residents_carry_beyond_their_own_food() {
        let mut world = WorldState::default();
        world.buildings.push(quarry());
        assert_eq!(world.buildings[0].kind, BuildingKind::Quarry);
        world.piles.push(Pile {
            id: "p1".into(),
            x: 5.0,
            y: 5.0,
            goods: stock(&[(Good::Stone, 7.0), (Good::Food, 3.0)]),
        });
        world.residents = vec![
            works(resident("a", "me", Some("c1"), stock(&[(Good::Food, OWN_FOOD + 2.0)])), "q1"),
            works(resident("b", "me", Some("c2"), stock(&[(Good::Wood, 5.0)])), "q1"),
            // Their own food only: nothing on the way.
            resident("c", "me", Some("c1"), stock(&[(Good::Food, OWN_FOOD)])),
            // Another realm's, at the same workplace: theirs, not counted.
            works(resident("d", "them", None, stock(&[(Good::Coins, 9.0)])), "q1"),
        ];
        let way = goods_on_the_way(&world, "me");
        assert_eq!(way.realm.piles, stock(&[(Good::Stone, 7.0), (Good::Food, 3.0)]));
        assert_eq!(way.realm.carried, stock(&[(Good::Food, 2.0), (Good::Wood, 5.0)]));
        assert_eq!(way.cities["c1"].piles, way.realm.piles);
        assert_eq!(way.cities["c2"].piles, way.realm.piles);
        assert_eq!(way.cities["c1"].carried, stock(&[(Good::Food, 2.0)]));
        assert_eq!(way.cities["c2"].carried, stock(&[(Good::Wood, 5.0)]));
    }

    #[test]
    fn a_pile_nobody_of_the_realm_works_is_not_on_the_way() {
        let mut world = WorldState::default();
        world.buildings.push(quarry());
        world.piles.push(Pile {
            id: "p1".into(),
            x: 5.0,
            y: 5.0,
            goods: stock(&[(Good::Stone, 7.0)]),
        });
        world.residents = vec![resident("a", "me", Some("c1"), Stock::new())];
        assert_eq!(goods_on_the_way(&world, "me"), OnTheWay::default());
    }
}
