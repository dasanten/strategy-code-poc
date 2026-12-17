//! Moving and fighting (ADR 0049): a tick plays both in `FINE_STEPS` fine steps, as many as the
//! game clock runs faster than its normal speed. In each, whoever moves takes at most one step onto
//! the next tile, and blows, shots, rams, catapults and climbers get that share of a tick further.
//! So everything on somebody's way is met at every tile of it: walls and gates, contact, an
//! archer's reach, an army that waits. Haulers load and unload by hand as often, a handful at a
//! time. Paths, scripts, work and all the rest run once a tick.

use csp_shared::balance::FINE_STEPS;
use csp_shared::terrain::TerrainMap;
use csp_shared::world::{ResidentOrder, SkillName, WorldState};

use crate::alarms::GameAlarms;
use crate::carrying::resolve_carrying_on;
use crate::climbing::{request_climbing, resolve_climbing};
use crate::combat::{request_strikes, resolve_strikes, CombatResult};
use crate::convoy_loading::load_on;
use crate::hauling::request_hauling;
use crate::queries::pace::seafaring_learned;
use crate::random::{hash_str, Mulberry32};
use crate::running::moving;
use crate::tick::{reborrow, Scratch, TickPhase, TickTimer, Walk};
use crate::water_hauling::request_water_hauling;

/// The fine steps of a tick, as a number: a fine step's share of it is one by this.
pub(crate) const FINE: f64 = FINE_STEPS as f64;

/// What moving and fighting did this tick.
#[derive(Debug, Default)]
pub(crate) struct Moved {
    /// The steps, blows and climbs requested.
    pub actions: usize,
    pub combat: CombatResult,
}

/// Whether anybody is on their way or fighting, so a fine step has something to do.
fn anyone_at_it(world: &WorldState) -> bool {
    crate::awake::residents(world).any(|r| {
        moving(r.order.as_ref()).is_some()
            || matches!(
                r.order,
                Some(
                    ResidentOrder::Attack(_)
                        | ResidentOrder::Ram(_)
                        | ResidentOrder::Throw(_)
                        | ResidentOrder::Climb(_)
                )
            )
    })
}

/// Plays this tick's moving and fighting, fine step by fine step. Without `walking` nobody moves.
pub(crate) fn step_moves_and_fights(
    world: &mut WorldState,
    terrain: &TerrainMap,
    scratch: &mut Scratch,
    mut walking: Option<&mut dyn Walk>,
    timer: Option<&TickTimer>,
) -> Moved {
    let mut out = Moved::default();
    for fine in 0..FINE_STEPS {
        if fine > 0 && !anyone_at_it(world) {
            break;
        }
        let mut walk = || match reborrow(&mut walking) {
            Some(w) => w.walk(world, scratch),
            None => 0,
        };
        out.actions += match timer {
            Some(t) => t.time(TickPhase::Walking, walk),
            None => walk(),
        };
        // Whoever came near a resting city wakes it before they do anything there.
        crate::resting::visits::met(world, scratch, terrain.size);
        let mut fight = || fight(world, terrain, scratch, fine, &mut out);
        match timer {
            Some(t) => t.time(TickPhase::Rest, fight),
            None => fight(),
        }
    }
    out
}

/// Haulers load and unload by hand in the tick's other fine steps too, after the first one's takes
/// and puts (`step_rest`), so a load takes the game time it took at the clock's normal speed; so do
/// the `drivers` of caravans and traders at it (`convoy_loading`). How many there were.
pub(crate) fn haul_on(
    world: &mut WorldState,
    terrain: &TerrainMap,
    mut drivers: Vec<String>,
) -> usize {
    let mut done = 0;
    for _ in 1..FINE_STEPS {
        let mut hauls = request_hauling(world, terrain.size);
        hauls.extend(request_water_hauling(world, terrain, true));
        hauls.extend(load_on(world, &mut drivers, terrain.size));
        if hauls.is_empty() {
            break;
        }
        done += hauls.len();
        resolve_carrying_on(world, &hauls, terrain.size, Some(terrain));
    }
    done
}

/// A fine step of rowing or sailing teaches the resident at `i` Seafaring, with their realm's
/// Teaching in (`research::effects::learn_factor`).
pub(crate) fn learn_seafaring(world: &mut WorldState, i: usize, tick: f64) {
    let r = &world.residents[i];
    let learned =
        seafaring_learned(r, tick) * crate::research::effects::learn_factor(world, r) / FINE;
    *world.residents[i].skills.entry(SkillName::Seafaring).or_insert(0.0) += learned;
}

/// Draws whether a blow struck in the tick's fine step `fine` is dodged.
pub(crate) fn dodge_roll(seed: i64, tick: u64, attacker_id: &str, fine: usize) -> f64 {
    let mut key = format!("{seed}:{tick}:{attacker_id}:strike");
    if fine > 0 {
        key += &format!(":{fine}");
    }
    Mulberry32::new(f64::from(hash_str(&key))).next()
}

/// One fine step's fighting, once everyone moved.
fn fight(
    world: &mut WorldState,
    terrain: &TerrainMap,
    scratch: &mut Scratch,
    fine: usize,
    out: &mut Moved,
) {
    let size = terrain.size;
    // Relocating residents who stepped into their new city's area move in (`CONTEXT.md`:
    // Relocate).
    crate::relocating::step_relocating(world, terrain);
    // A lent resident never acts against the city that lent them (`CONTEXT.md`: Hiring from an
    // NPC city).
    crate::lent::drop_orders_against_lender(world);
    // Whatever the scripts moved is equipped before blows are struck.
    crate::equipment::settle_all(world);
    let strikes = request_strikes(world, size, fine);
    out.actions += strikes.len();
    crate::resting::visits::struck(world, scratch, &strikes, size);
    let mut combat = resolve_strikes(world, &strikes, size, &mut GameAlarms, &mut scratch.made);
    // Crewed rams strike the walls and gates next to them (`CONTEXT.md`: Ram).
    let rammed = crate::siege::resolve_ram_strikes(world, size, &mut GameAlarms, &mut scratch.made);
    if !rammed.is_empty() {
        crate::cities::update_city_membership(world, size);
    }
    combat.broken.extend(rammed);
    // Crewed catapults throw Stone at the walls and gates in their reach (`CONTEXT.md`: Catapult).
    let thrown =
        crate::siege::resolve_catapult_shots(world, size, &mut GameAlarms, &mut scratch.made);
    if !thrown.is_empty() {
        crate::cities::update_city_membership(world, size);
    }
    combat.broken.extend(thrown);
    // Whoever was up on a tile that broke falls (`CONTEXT.md`: A tile breaks).
    let (fell, ended) = crate::wall_walk::fall_from_broken(world, terrain, &combat.broken);
    combat.died.extend(fell);
    combat.ended.extend(ended);
    let climbs = request_climbing(world);
    out.actions += climbs.len();
    resolve_climbing(world, &climbs, terrain, &mut GameAlarms);
    out.combat.blows += combat.blows;
    out.combat.died.extend(combat.died);
    out.combat.broken.extend(combat.broken);
    out.combat.ended.extend(combat.ended);
}
