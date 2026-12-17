//! A town ready to found a daughter, as the founding tests start from.

use super::*;
use crate::npc_growth::far_stable_spot;

/// A town alone on a Plains map of `size` with its storage full of everything its reserve wants,
/// so it is short of nothing, and more hands than its farms take (`fullTown`). It has its stable
/// already, as one this far along does (`CONTEXT.md`: NPC horses), with nothing left to build but
/// a daughter.
pub(super) fn full_town(size: i32) -> Town {
    full_town_laid_out(size, 5.0)
}

/// A full town (`full_town`) laid out by the random numbers of `seed`.
pub(super) fn full_town_laid_out(size: i32, seed: f64) -> Town {
    let terrain = plains(size);
    let mut world = create_world(&terrain, 1);
    let mut m = Mulberry32::new(seed);
    let city = found_npc_city(&mut world, &terrain, &NPC_TOWN, 60, 60, &mut || m.next(), None);
    let mut t = Town { world, terrain, city };
    *t.home_stock() = Stock::from([
        (Good::Food, 3000.0),
        (Good::Wood, 800.0),
        (Good::Stone, 800.0),
        (Good::Iron, 200.0),
        (Good::Spear, 20.0),
        (Good::Coins, 1000.0),
    ]);
    let (x, y) = far_stable_spot(&t.world, t.city(), &t.home(), &t.terrain).expect("a spot");
    let stable = crate::test_support::building(
        "stable0",
        BuildingKind::Stable,
        Some(&t.city),
        f64::from(x),
        f64::from(y),
    );
    t.world.buildings.push(stable);
    // Its wall already of stone: a town holding Stone beyond its reserve upgrades it first
    // (`CONTEXT.md`: Wood or stone).
    for b in t.world.buildings.iter_mut().filter(|b| b.city_id.as_deref() == Some(&t.city)) {
        if matches!(b.kind, BuildingKind::Wall | BuildingKind::Gate) {
            b.material = Some(csp_shared::world::WallMaterial::Stone);
        }
    }
    // Knowing what its Iron and Spears take (`docs/context/research.md`).
    crate::npc_research::know_unlocking(&mut t.world, &t.city);
    t
}

/// The town with its Academy up, else it builds one (`docs/context/research.md`).
pub(super) fn with_academy(mut t: Town) -> Town {
    let city = t.city.clone();
    crate::npc_research::give_academy(&mut t.world, &t.terrain, &city);
    t
}
