//! A full NPC city calls its people far out home to set out with its founding party
//! (`CONTEXT.md`: Founding, Scout): its workers (Daniel, 2026-11-18, #1379) and its scouts
//! (Daniel, 2026-12-11, #1843).

use csp_shared::world::{Building, City, CityJob, CityJobKind, WorldState};

use super::{far_out, founding_lacks, job, saving_to_found};
use crate::npc_behaviour::{npc_home, Jobs};
use crate::queries::city::in_city_area;
use crate::resting::changes::changed;
use crate::tick::Scratch;
use crate::world_index::{building_by_id, resident_by_id};

/// Whether a job is that of a hand called home to set out with its city's founding party: idle,
/// naming the workplace it was called from, or for a scout the city's home (`CONTEXT.md`: Founding;
/// Daniel, 2026-11-18, #1379). They stand at home like the idle, but don't count as idle hands to
/// give work to.
pub fn called_home(job: &CityJob) -> bool {
    job.kind == CityJobKind::Idle && job.building_id.is_some()
}

/// Whether a city has a founding party to send and too few at hand for it (`CONTEXT.md`: Founding):
/// it saves for the party with its site picked, as the pass that picks one sends the party at once
/// if it can. A dip that only holds the party up counts. Not while it lacks the party's materials
/// again (`founding_lacks`): its hands gather those first, and a scout may have to find them. While
/// it waits it sends no scout (`pick_scouts`; Daniel, 2026-12-11, #1843).
pub fn waits_for_hands(world: &WorldState, city: &City, size: i32) -> bool {
    saving_to_found(world, city)
        && world.city_plans.get(&city.id).is_some_and(|p| p.founding_site.is_some())
        && founding_lacks(world, city, npc_home(world, &city.id), size).is_empty()
}

/// Calls home a full city's people far out while its founding party can't be picked
/// (`CONTEXT.md`: Founding): each worker whose workplace or who themself is further from home than
/// `far_out` (Daniel, 2026-11-18, #1379: Millbrook held all its party took, but five of its seven
/// workers were at workplaces far out, so it never had a party to send), and every scout (Daniel,
/// 2026-12-11, #1843: a town's two scouts were always out, and the six at home could not carry what
/// a party sets out with). A scout still far out comes whatever else the pass gave them in place of
/// scouting, the road crew too.
pub(super) fn call_home(
    world: &WorldState,
    city: &City,
    adults: &[usize],
    jobs: &mut Jobs,
    home: &Building,
    size: i32,
) {
    let home_at = (home.x as i32, home.y as i32);
    let far = |x: f64, y: f64| far_out((x as i32, y as i32), home_at, size);
    let scouts = world.city_plans.get(&city.id).and_then(|p| p.scouts.as_ref());
    for &i in adults {
        let r = &world.residents[i];
        let Some(planned) = jobs.get(&r.id) else { continue };
        let scout_out = || far(r.x, r.y) && scouts.is_some_and(|s| s.contains_key(&r.id));
        let from = match planned.kind {
            CityJobKind::Scout => Some(home.id.clone()),
            CityJobKind::Road | CityJobKind::Idle if r.carrying.is_none() && scout_out() => {
                Some(home.id.clone())
            }
            CityJobKind::Work => planned.building_id.clone().filter(|at| {
                far(r.x, r.y) || building_by_id(world, at).is_some_and(|b| far(b.x, b.y))
            }),
            CityJobKind::Soldier
            | CityJobKind::Teach
            | CityJobKind::Train
            | CityJobKind::Farm
            | CityJobKind::Build
            | CityJobKind::Road
            | CityJobKind::Trade
            | CityJobKind::Found
            | CityJobKind::Revive
            | CityJobKind::Feed
            | CityJobKind::Research
            | CityJobKind::Idle => None,
        };
        if from.is_some() {
            jobs.insert(r.id.clone(), CityJob { building_id: from, ..job(CityJobKind::Idle) });
        }
    }
}

/// Wakes the cities a scout called home for their founding party comes back to in this tick
/// (`CONTEXT.md`: Waking, Founding): somebody coming home leaves a measured day true, so a city could
/// rest on before a planning pass sends the party. Once for each, before `step_scouts` ends the trip.
pub fn wake_for_scouts_home(world: &mut WorldState, scratch: &mut Scratch, size: i32) {
    let comes_home = |city: &String| {
        let Some(plan) = world.city_plans.get(city) else { return false };
        plan.scouts.iter().flat_map(|s| s.keys()).any(|id| {
            plan.jobs.get(id).is_some_and(called_home)
                && resident_by_id(world, id)
                    .is_some_and(|r| in_city_area(world, city, r.x as i32, r.y as i32, size))
        })
    };
    let cities: Vec<String> =
        world.city_rests.keys().filter(|id| comes_home(id)).cloned().collect();
    for id in cities {
        changed(world, scratch, &[&id]);
    }
}
