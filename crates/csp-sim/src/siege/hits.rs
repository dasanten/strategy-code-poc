//! What a machine's blow does to a wall, gate or tower (`CONTEXT.md`: Ram, Catapult).

use super::*;

/// One hit of a machine at a wall, gate or tower (`CONTEXT.md`: Ram, Catapult): it raises the
/// alarm as a blow at the wall does and does `blow` to it. One that has taken its strength falls,
/// leaving `BROKEN_MATERIALS_RETURNED` of its materials, and breaking another Organization's is a
/// crime of tearing down by `attacker_id`. Returns it if it fell.
pub(super) fn hit_wall(
    world: &mut WorldState,
    size: i32,
    alarms: &mut dyn Alarms,
    made: &mut GoodsMade,
    attacker_id: &str,
    target_id: &str,
    blow: f64,
) -> Option<Building> {
    alarms.raise_wall_attacked(world, attacker_id, target_id, size);
    let bi = building_index(world, target_id)?;
    // Its holder's Fortification makes each blow do less (`docs/context/research.md`).
    let blow = blow / crate::research::effects::wall_factor(world, &world.buildings[bi]);
    let b = &mut world.buildings[bi];
    b.damage = Some(wall_strength(b).min(b.damage.unwrap_or(0.0) + blow));
    if wall_strength_left(b) > 0.0 {
        return None;
    }
    let against = CrimeAgainst {
        victim_org: building_organization(world, &world.buildings[bi]),
        building: Some(world.buildings[bi].kind),
        ..CrimeAgainst::default()
    };
    commit_crime(world, size, CrimeKind::TearDown, attacker_id, against);
    let b = world.buildings.remove(bi);
    let returned = broken_returns(&b);
    drop_goods(world, b.x, b.y, &returned, size);
    made.note(&returned);
    Some(b)
}

/// Orders at walls and gates that fell this tick end: ramming, throwing at or attacking them.
pub(super) fn end_orders_on(world: &mut WorldState, broken: &[Building]) {
    if broken.is_empty() {
        return;
    }
    let gone: Vec<&str> = broken.iter().map(|b| b.id.as_str()).collect();
    for r in &mut world.residents {
        let on_gone =
            r.order.as_ref().and_then(|o| o.ties().falls_with).is_some_and(|id| gone.contains(&id));
        if on_gone {
            r.order = None;
        }
    }
}
