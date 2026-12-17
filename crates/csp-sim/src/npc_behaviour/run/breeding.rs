//! An NPC city breeds its horses (`npc_behaviour::run`).

use super::*;

/// Two fed horses of the city in a stable a resident there can breed (`breedingPair`).
fn breeding_pair(world: &WorldState, stable: &Building, city_id: &str) -> Option<[String; 2]> {
    let [a, b] =
        crate::queries::breeding::breeding_pair(world, stable, HorseOwner::City(city_id), None)?;
    Some([a.id.clone(), b.id.clone()])
}

/// Has one of the city's residents breed its horses (`breedHorses`). Whether they were given it.
pub(super) fn breed_horses(world: &mut WorldState, city: &City, i: usize) -> bool {
    if city.trade_org.is_some() || food_short(world, city) {
        return false;
    }
    let horses = world.horses.iter().filter(|h| owns_horse(HorseOwner::City(&city.id), h)).count();
    let foals = city_residents(world, &city.id)
        .iter()
        .filter(|x| x.script.as_ref().is_some_and(|s| s.task == Some(Task::Breed)))
        .count();
    if (horses + foals) as f64 >= npc_horses_wanted(world, city) {
        return false;
    }
    let stables: Vec<Building> = city_buildings(world, &city.id)
        .filter(|b| b.kind == BuildingKind::Stable && b.site.is_none())
        .cloned()
        .collect();
    for stable in &stables {
        let tending = world.residents.iter().any(|x| {
            x.script.as_ref().is_some_and(|s| {
                s.task == Some(Task::Breed)
                    && s.memory.get("stableId").and_then(Value::as_str) == Some(stable.id.as_str())
            })
        });
        let breeding = world
            .residents
            .iter()
            .any(|x| matches!(&x.order, Some(ResidentOrder::Breed(o)) if o.stable_id == stable.id));
        if tending || breeding {
            continue;
        }
        let Some(pair) = breeding_pair(world, stable, &city.id) else { continue };
        let memory = json!({ "stableId": stable.id, "horseIds": pair });
        world.residents[i].script = Some(default_script(Task::Breed, memory));
        return true;
    }
    false
}
