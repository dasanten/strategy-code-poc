//! Breeding horses (`CONTEXT.md`: Breeding, Horse market): a resident at a stable tends two horses,
//! a tick at a time, until a foal is born. The breed order is a plain `validate`/`apply` pair for
//! the order queue (T86.2).

use crate::world_index::{building_by_id, building_index, resident_index};
use csp_shared::balance::{
    FOAL_STAT_SPREAD, MAP_SIZE, MAX_HEALTH, MAX_HUNGER, STABLE_BREED_DAYS, STABLE_CAPACITY,
};
use csp_shared::footprint::is_at;
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{
    BreedOrder, Building, Horse, HorseStats, KeptBreeding, OrderRequest, RealmEventWhat,
    ResidentOrder, Tile, WorldState,
};

use crate::awake;
use crate::events::record_event;
use crate::horses::horse_name;
use crate::order_meta::OrderMeta;
use crate::order_sender::{ordered_resident, OrderSender};
use crate::orders::{ids_field, text_field};
use crate::queries::breeding::{breed_problem, kept_breeding, ALREADY_BRED};
use crate::queries::horses::{horses_in, HorseOwner};
use crate::queries::js_round;
use crate::queries::names::placed;
use crate::queries::people::CARRYING_A_CHILD;
use crate::queries::residents::can_work;
use crate::random::{hash_str, Mulberry32};
use crate::running::{in_place, no_ties_mut, RunningOrder, Ties};
use crate::script_actions::{arg, ActionGroup, Request, ScriptAction};
use crate::script_views::ScriptType;

/// Ticks of tending a foal takes (`STABLE_BREED_TICKS` of shared `horses.ts`).
pub const STABLE_BREED_TICKS: f64 = STABLE_BREED_DAYS * TICKS_PER_GAME_DAY;

/// An action a resident with a breed order requests (`BreedAction`): tend the two horses a tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreedAction {
    pub resident_id: String,
}

/// The input of a breed order (`BreedRequest`).
#[derive(Debug, Clone, Default)]
pub struct BreedRequest {
    pub resident_id: Option<String>,
    pub stable_id: Option<String>,
    /// `None` for no list; the problem check says what is wrong with one.
    pub horse_ids: Option<Vec<String>>,
}

/// Whose horses the sender's residents breed (`ownerOf`): the Player's realm's, or the NPC city's.
fn owner_of<'w>(world: &'w WorldState, sender: &'w OrderSender) -> Option<HorseOwner<'w>> {
    if let Some(city) = &sender.npc_city_id {
        return Some(HorseOwner::City(city));
    }
    world.realms.iter().find(|r| r.user_id == sender.user_id).map(|r| HorseOwner::Realm(&r.id))
}

fn at(p: (f64, f64), b: &Building, size: i32) -> bool {
    is_at((p.0 as i32, p.1 as i32), placed(b), size)
}

/// `breed.validate` (`CONTEXT.md`: Breeding): one of the Player's adult residents, at a finished
/// stable, tends two fed horses of the Player's realm in it (`breedProblem`).
pub fn validate_breed(
    world: &WorldState,
    sender: &OrderSender,
    o: &BreedRequest,
) -> Option<&'static str> {
    let r = ordered_resident(world, sender, o.resident_id.as_deref());
    let owner = owner_of(world, sender);
    let (Some(r), Some(owner)) = (r, owner) else { return Some("not one of your residents") };
    let r = &world.residents[r];
    if !can_work(r.born_at, world.tick as f64) {
        return Some("children can’t breed horses");
    }
    if r.carrying.is_some() {
        return Some(CARRYING_A_CHILD);
    }
    let Some(stable) = o
        .stable_id
        .as_deref()
        .and_then(|id| crate::world_index::building_index(world, id))
        .map(|i| &world.buildings[i])
    else {
        return Some("not standing at that stable");
    };
    if !at((r.x, r.y), stable, MAP_SIZE) {
        return Some("not standing at that stable");
    }
    breed_problem(world, stable, owner, Some(&r.id), o.horse_ids.as_deref())
}

/// `breed.apply`: a pair the stable kept breeding progress for carries on where it stopped.
pub fn apply_breed(world: &mut WorldState, o: &BreedRequest) {
    let Some(ri) =
        o.resident_id.as_deref().and_then(|id| crate::world_index::resident_index(world, id))
    else {
        return;
    };
    let (Some(stable_id), Some(ids)) = (o.stable_id.clone(), o.horse_ids.as_ref()) else { return };
    let ids = [ids.first().cloned().unwrap_or_default(), ids.get(1).cloned().unwrap_or_default()];
    let progress = building_by_id(world, &stable_id)
        .and_then(|s| kept_breeding(s, &ids))
        .map_or(0.0, |k| k.progress);
    let r = &mut world.residents[ri];
    r.order = Some(ResidentOrder::Breed(BreedOrder {
        stable_id,
        horse_ids: ids,
        at: Tile { x: r.x, y: r.y },
        progress,
    }));
}

fn breed_request(o: &OrderRequest) -> BreedRequest {
    BreedRequest {
        resident_id: text_field(o, "residentId"),
        stable_id: text_field(o, "stableId"),
        horse_ids: ids_field(o, "horseIds"),
    }
}

/// A breed order waiting for the next tick takes its horses as a running one does (#1759): another
/// resident's order for either of them at that stable is turned down. The same resident's later
/// order replaces theirs, so it is not.
fn breed_against_waiting(new: &OrderRequest, waiting: &OrderRequest) -> Option<&'static str> {
    let (new, waiting) = (breed_request(new), breed_request(waiting));
    let ids = new.horse_ids.unwrap_or_default();
    let shared = waiting.horse_ids.unwrap_or_default().iter().any(|id| ids.contains(id));
    (new.stable_id == waiting.stable_id && new.resident_id != waiting.resident_id && shared)
        .then_some(ALREADY_BRED)
}

pub(crate) static BREED_META: OrderMeta = OrderMeta::fns(
    "breed",
    |w, s, o, _| validate_breed(w, s, &breed_request(o)).map(str::to_string),
    |w, _, o, _| apply_breed(w, &breed_request(o)),
)
.gets_off_first()
.adults_only()
.npc_city()
.blocked_carrying_child()
.against_waiting(breed_against_waiting)
.script(&[BREED_ACTION]);

const BREED_ACTION: ScriptAction = ScriptAction {
    name: "breed",
    group: ActionGroup::Work,
    request: Request::Fields(&[arg("stableId"), arg("horseIds")]),
    cost: 10.0,
    description: "At the stable I stand at, tend two fed horses of mine in it, like [\"h1\", \"h2\"], until their foal is born.",
    returns: ScriptType::String,
};

impl RunningOrder for BreedOrder {
    in_place!();
    fn ties(&self) -> Ties<'_> {
        Ties { crew_of: Some(&self.stable_id), ..Ties::NONE }
    }
    no_ties_mut!();
}

/// Requests this tick's tending from residents' breed orders (`requestBreeding`).
pub fn request_breeding(world: &WorldState) -> Vec<BreedAction> {
    awake::residents(world)
        .filter(|r| matches!(r.order, Some(ResidentOrder::Breed(_))))
        .map(|r| BreedAction { resident_id: r.id.clone() })
        .collect()
}

/// Whether a resident's breeding goes on (`breedingGoesOn`): they still stand where they started,
/// at the finished stable, and both horses are alive and in it.
pub fn breeding_goes_on(world: &WorldState, ri: usize, size: i32) -> bool {
    let r = &world.residents[ri];
    let Some(ResidentOrder::Breed(o)) = &r.order else { return false };
    if r.x != o.at.x || r.y != o.at.y {
        return false;
    }
    let Some(stable) = building_by_id(world, &o.stable_id) else { return false };
    if stable.site.is_some() || !at((r.x, r.y), stable, size) {
        return false;
    }
    o.horse_ids.iter().all(|id| {
        crate::world_index::horse_index(world, &id[..])
            .map(|i| &world.horses[i])
            .is_some_and(|h| at((h.x, h.y), stable, size))
    })
}

/// Drops the breeding progress stables keep for pairs that broke up (`dropLostBreedings`).
pub fn drop_lost_breedings(world: &mut WorldState, size: i32) {
    // all: the horses of the stables gone through.
    let horses = &world.horses;
    let mut by_id: Option<rustc_hash::FxHashMap<&str, &Horse>> = None;
    for i in awake::building_indices(world) {
        let stable = &mut world.buildings[i];
        let Some(breedings) = stable.breedings.take() else { continue };
        let by_id =
            by_id.get_or_insert_with(|| horses.iter().rev().map(|h| (h.id.as_str(), h)).collect());
        let kept: Vec<KeptBreeding> = breedings
            .into_iter()
            .filter(|k| {
                let find = |id: &String| by_id.get(id.as_str()).copied();
                let (Some(a), Some(b)) = (find(&k.horse_ids[0]), find(&k.horse_ids[1])) else {
                    return false;
                };
                if !at((a.x, a.y), stable, size) || !at((b.x, b.y), stable, size) {
                    return false;
                }
                a.realm_id == b.realm_id && a.city_id == b.city_id
            })
            .collect();
        if !kept.is_empty() {
            stable.breedings = Some(kept);
        }
    }
}

/// Ends the breeding a horse is part of as it changes hands (`endBreedingOf`).
// all: the stable and breeder of a horse that went.
pub fn end_breeding_of(world: &mut WorldState, horse_id: &str) {
    for r in &mut world.residents {
        if matches!(&r.order, Some(ResidentOrder::Breed(o)) if o.horse_ids.iter().any(|h| h == horse_id))
        {
            r.order = None;
        }
    }
    for stable in &mut world.buildings {
        let Some(breedings) = stable.breedings.take() else { continue };
        let kept: Vec<KeptBreeding> =
            breedings.into_iter().filter(|k| !k.horse_ids.iter().any(|h| h == horse_id)).collect();
        if !kept.is_empty() {
            stable.breedings = Some(kept);
        }
    }
}

/// A foal's stats (`foalStats`): its parents' average in each, plus or minus up to
/// `FOAL_STAT_SPREAD`, whole and at least 1.
pub fn foal_stats(rand: &mut Mulberry32, a: &HorseStats, b: &HorseStats) -> HorseStats {
    let mut stat = |x: f64, y: f64| {
        let noise = (rand.next() * (2.0 * FOAL_STAT_SPREAD + 1.0)).floor() - FOAL_STAT_SPREAD;
        1f64.max(js_round((x + y) / 2.0) + noise)
    };
    let speed = stat(a.speed, b.speed);
    let strength = stat(a.strength, b.strength);
    let endurance = stat(a.endurance, b.endurance);
    HorseStats { speed, strength, endurance }
}

/// Resolves breeding (`resolveBreeding`): stables drop what broke up, then breeding that no longer
/// goes on stops, a stable with no room pauses, and otherwise the resident tends the horses a tick;
/// after `STABLE_BREED_TICKS` a foal is born in the stable. Returns the foals' ids.
pub fn resolve_breeding(world: &mut WorldState, actions: &[BreedAction], size: i32) -> Vec<String> {
    drop_lost_breedings(world, size);
    let mut foals = Vec::new();
    for a in actions {
        let Some(ri) = resident_index(world, &a.resident_id) else { continue };
        let Some(ResidentOrder::Breed(o)) = &world.residents[ri].order else { continue };
        let o = o.clone();
        if !breeding_goes_on(world, ri, size) {
            world.residents[ri].order = None;
            continue;
        }
        let si = building_index(world, &o.stable_id).expect("breeding goes on");
        let kept = kept_breeding(&world.buildings[si], &o.horse_ids).map(|k| k.progress);
        set_progress(world, ri, kept.unwrap_or(0.0));
        // all: what stands in this stable.
        if horses_in(&world.horses, &world.buildings[si]).len() as f64 >= STABLE_CAPACITY {
            continue;
        }
        let stable = &mut world.buildings[si];
        let breedings = stable.breedings.get_or_insert_with(Vec::new);
        let k = match breedings.iter().position(|k| {
            o.horse_ids.contains(&k.horse_ids[0]) && o.horse_ids.contains(&k.horse_ids[1])
        }) {
            Some(k) => k,
            None => {
                breedings.push(KeptBreeding { horse_ids: o.horse_ids.clone(), progress: 0.0 });
                breedings.len() - 1
            }
        };
        breedings[k].progress += 1.0;
        let progress = breedings[k].progress;
        set_progress(world, ri, progress);
        if progress < STABLE_BREED_TICKS {
            continue;
        }
        world.residents[ri].order = None;
        let stable = &mut world.buildings[si];
        if let Some(b) = &mut stable.breedings {
            b.remove(k);
            if b.is_empty() {
                stable.breedings = None;
            }
        }
        let find = |id: &String| {
            crate::world_index::horse_index(world, &id[..])
                .map(|i| &world.horses[i])
                .expect("breeding goes on")
                .clone()
        };
        let (mother, father) = (find(&o.horse_ids[0]), find(&o.horse_ids[1]));
        let foal = new_foal(world, si, &mother, &father);
        let what = RealmEventWhat::Foaled {
            horse_id: foal.id.clone(),
            stable_id: o.stable_id.clone(),
            name: Some(foal.name.clone()),
        };
        let realm = foal.realm_id.clone();
        foals.push(foal.id.clone());
        world.horses.push(foal);
        record_event(world, realm.as_deref(), what);
    }
    foals
}

fn set_progress(world: &mut WorldState, ri: usize, progress: f64) {
    if let Some(ResidentOrder::Breed(o)) = &mut world.residents[ri].order {
        o.progress = progress;
    }
}

/// A foal of the two horses, born now in the stable, fed and healthy (`newFoal`).
fn new_foal(world: &mut WorldState, si: usize, a: &Horse, b: &Horse) -> Horse {
    let id = format!("horse{}", world.next_id);
    world.next_id += 1;
    let mut rand = Mulberry32::new(f64::from(hash_str(&format!("{}:foal:{id}", world.seed))));
    let stats = foal_stats(&mut rand, &a.stats, &b.stats);
    let stable = &world.buildings[si];
    Horse {
        name: horse_name(&mut || rand.next()),
        id,
        realm_id: a.realm_id.clone(),
        city_id: a.city_id.clone(),
        x: stable.x,
        y: stable.y,
        hunger: MAX_HUNGER,
        health: MAX_HEALTH,
        stats,
        born_at: world.tick as f64,
        down_until: None,
    }
}

#[cfg(test)]
mod npc_tests;
#[cfg(test)]
mod tests;
