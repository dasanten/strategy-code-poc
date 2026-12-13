//! Pairing, carrying and children (`CONTEXT.md`: Pairing, Carrying, Child): a pair requests a carry
//! once its wait is over and a birth once the carrying is done (ADR 0002); the world resolves them
//! at the end of the tick. The pair order is a plain `validate`/`apply` pair for the order queue
//! (T86.2) to wire.

use csp_shared::balance::{CARRYING_TICKS, PAIRING_WAIT_TICKS};
use csp_shared::terrain::wrap_distance;
use csp_shared::world::{
    BuildingKind, Carrying, OrderRequest, Pair, RealmEventWhat, Resident, ResidentOrder, WorldState,
};

use crate::awake;
use crate::events::record_event;
use crate::names::resident_names_taken;
use crate::npc_behaviour::walk_to;
use crate::order_meta::OrderMeta;
use crate::order_sender::commands;
use crate::order_sender::OrderSender;
use crate::orders::str_field;
use crate::queries::city_area::{
    free_housing, has_food_surplus, in_city_area, is_city_building, tile_of,
};
use crate::queries::people::CARRYING_A_CHILD;
use crate::queries::residents::can_work;
use crate::random::{hash_str, Mulberry32};
use crate::residents::{base_stats, new_child, NewResident};
use crate::script_actions::{arg, ActionGroup, Request, ScriptAction};
use crate::script_views::ScriptType;
use crate::world_index::{buildings_of_city, resident_by_id, resident_index, resident_mut};

/// An action a pair requests (`BirthAction`): one of them starts carrying, or a child is born.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BirthAction {
    Carry { parent_ids: [String; 2] },
    Birth { parent_id: String },
}

/// Orders a carrying resident can't hold (`CARRYING_BLOCKS`): working, building, tearing down,
/// gathering, breeding horses, hauling and relocating.
pub fn carrying_blocks(o: &ResidentOrder) -> bool {
    crate::order_meta::running_meta(o).blocked_carrying_child
}

/// The input of a pairing order (`PairRequest`).
#[derive(Debug, Clone, Copy, Default)]
pub struct PairRequest<'a> {
    pub resident_id: Option<&'a str>,
    pub partner_id: Option<&'a str>,
}

/// `pair.validate` (`CONTEXT.md`: Pairing): two adult residents of the same city, both the
/// Player's, neither carrying a child.
pub fn validate_pair(
    world: &WorldState,
    sender: &OrderSender,
    o: &PairRequest,
) -> Option<&'static str> {
    let realm = world.realms.iter().find(|r| r.user_id == sender.user_id);
    let mine = |id: Option<&str>| {
        let x = id.and_then(|id| resident_by_id(world, id));
        realm.filter(|realm| commands(world, &realm.id, x)).and(x)
    };
    let (Some(r), Some(partner)) = (mine(o.resident_id), mine(o.partner_id)) else {
        return Some("not one of your residents");
    };
    if r.id == partner.id {
        return Some("a resident can’t pair with themselves");
    }
    let tick = world.tick as f64;
    if !can_work(r.born_at, tick) || !can_work(partner.born_at, tick) {
        return Some("children can’t pair");
    }
    if r.city_id.is_none() || r.city_id != partner.city_id {
        return Some("they must live in the same city");
    }
    if r.carrying.is_some() || partner.carrying.is_some() {
        return Some(CARRYING_A_CHILD);
    }
    None
}

fn paired_with(r: &Resident, partner: &Resident) -> bool {
    r.pair.as_ref().is_some_and(|p| p.partner_id == partner.id)
}

/// `pair.apply`: both get a pair naming the other; a pair ordered again keeps its time.
pub fn apply_pair(world: &mut WorldState, o: &PairRequest) {
    let find = |id: Option<&str>| id.and_then(|id| resident_index(world, id));
    let (Some(a), Some(b)) = (find(o.resident_id), find(o.partner_id)) else { return };
    let (r, partner) = (&world.residents[a], &world.residents[b]);
    if r.carrying.is_some() || partner.carrying.is_some() {
        return;
    }
    let since = if paired_with(r, partner) && paired_with(partner, r) {
        r.pair.as_ref().map_or(0.0, |p| p.since)
    } else {
        world.tick as f64
    };
    let (rid, pid) = (r.id.clone(), partner.id.clone());
    world.residents[a].pair = Some(Pair { partner_id: pid, since });
    world.residents[b].pair = Some(Pair { partner_id: rid, since });
}

fn pair_request(o: &OrderRequest) -> PairRequest<'_> {
    PairRequest { resident_id: str_field(o, "residentId"), partner_id: str_field(o, "partnerId") }
}

pub(crate) static PAIR_META: OrderMeta = OrderMeta::fns(
    "pair",
    |w, s, o, _| validate_pair(w, s, &pair_request(o)).map(str::to_string),
    |w, _, o, _| apply_pair(w, &pair_request(o)),
)
.keeps_script()
.script(&[PAIR_ACTION]);

const PAIR_ACTION: ScriptAction = ScriptAction {
    name: "pair",
    group: ActionGroup::Work,
    request: Request::Fields(&[arg("partnerId")]),
    cost: 10.0,
    description: "Pair with an adult of my city to have children.",
    returns: ScriptType::String,
};

/// Ends pairs that no longer hold, stops what carrying residents can't do, then requests a carry
/// for every pair whose wait is over with no child on the way, and a birth for every resident who
/// has carried long enough (`requestBirths`).
pub fn request_births(world: &mut WorldState) -> Vec<BirthAction> {
    let broken: Vec<usize> = awake::resident_indices(world)
        .filter(|&i| {
            let r = &world.residents[i];
            let Some(p) = &r.pair else { return false };
            match resident_by_id(world, &p.partner_id) {
                None => true,
                Some(partner) => {
                    !paired_with(partner, r) || r.city_id.is_none() || partner.city_id != r.city_id
                }
            }
        })
        .collect();
    for i in broken {
        world.residents[i].pair = None;
    }
    for i in awake::resident_indices(world) {
        let r = &mut world.residents[i];
        if r.carrying.is_some() && r.order.as_ref().is_some_and(carrying_blocks) {
            r.order = None;
        }
    }
    let tick = world.tick as f64;
    let mut actions = Vec::new();
    for r in awake::residents(world) {
        if let Some(c) = &r.carrying {
            if tick - c.since >= CARRYING_TICKS {
                actions.push(BirthAction::Birth { parent_id: r.id.clone() });
            }
            continue;
        }
        let Some(p) = &r.pair else { continue };
        let partner_carries =
            resident_by_id(world, &p.partner_id).is_some_and(|x| x.carrying.is_some());
        if r.id > p.partner_id || partner_carries {
            continue;
        }
        if tick - p.since >= PAIRING_WAIT_TICKS {
            actions.push(BirthAction::Carry { parent_ids: [r.id.clone(), p.partner_id.clone()] });
        }
    }
    actions
}

/// Resolves birth actions one after another (`resolveBirths`). Returns the ids of the children
/// born.
pub fn resolve_births(world: &mut WorldState, actions: &[BirthAction], size: i32) -> Vec<String> {
    let mut born = Vec::new();
    for action in actions {
        match action {
            BirthAction::Carry { parent_ids } => start_carrying(world, parent_ids, size),
            BirthAction::Birth { parent_id } => {
                if let Some(child) = give_birth(world, parent_id) {
                    born.push(child);
                }
            }
        }
    }
    born
}

/// Where the two of a pair stand in `world.residents` if one of them can start carrying now: they
/// are still paired, and their city has free housing (counting the children on the way) and a food
/// surplus.
// all: everyone of the city who carries a child.
pub fn can_start_carrying(world: &WorldState, parent_ids: &[String; 2]) -> Option<(usize, usize)> {
    let find = |id: &str| resident_index(world, id);
    let (a, b) = (find(&parent_ids[0])?, find(&parent_ids[1])?);
    let (ra, rb) = (&world.residents[a], &world.residents[b]);
    if !paired_with(ra, rb)
        || !paired_with(rb, ra)
        || ra.carrying.is_some()
        || rb.carrying.is_some()
    {
        return None;
    }
    let city = world.cities.iter().find(|c| ra.city_id.as_ref() == Some(&c.id))?;
    if rb.city_id.as_ref() != Some(&city.id) {
        return None;
    }
    let on_the_way = crate::queries::city::city_residents(world, &city.id)
        .into_iter()
        .filter(|r| r.carrying.is_some() && r.city_id.as_ref() == Some(&city.id))
        .count() as f64;
    let room = free_housing(world, &city.id) - on_the_way > 0.0;
    (room && has_food_surplus(world, city)).then_some((a, b))
}

/// A pair that can (`can_start_carrying`) starts carrying (`startCarrying`): one partner, at
/// random, carries.
fn start_carrying(world: &mut WorldState, parent_ids: &[String; 2], size: i32) {
    let Some((a, b)) = can_start_carrying(world, parent_ids) else { return };
    let (ra, rb) = (&world.residents[a], &world.residents[b]);
    let mut rand = Mulberry32::new(f64::from(hash_str(&format!(
        "{}:{}:{}:{}",
        world.seed, world.tick, ra.id, rb.id
    ))));
    let (carrier, other) = if rand.next() < 0.5 { (a, b) } else { (b, a) };
    let o = &world.residents[other];
    let carrying = Carrying {
        since: world.tick as f64,
        partner_id: o.id.clone(),
        partner_name: o.name.clone(),
        partner_base: base_stats(o),
    };
    let partner = o.name.clone();
    let c = &mut world.residents[carrier];
    c.carrying = Some(carrying);
    c.order = None;
    c.script = None;
    // A defence or Alarm script ended this way ends what it kept aside too (invariant
    // `interrupted-runs-defence`).
    c.interrupted = None;
    walk_home(world, carrier, size);
    let c = &world.residents[carrier];
    // The realm log says so (`CONTEXT.md`: Carrying), and when the child is due.
    let what = RealmEventWhat::CarryingChild {
        resident_id: c.id.clone(),
        name: c.name.clone(),
        partner,
        due: world.tick as f64 + CARRYING_TICKS,
    };
    let realm = c.owner.clone();
    record_event(world, realm.as_deref(), what);
}

/// A Player's resident who starts carrying away from their city's area walks home into it and waits
/// there, where refilling at home feeds them (`CONTEXT.md`: Carrying; #1914, decided overnight
/// 2026-12-13, Daniel to confirm). They walk to the nearest of their city's finished city
/// buildings that isn't a wall. One already in the area stays where they are, and one aboard a
/// boat stays aboard. NPC cities already send their carriers to a house (`npc_behaviour`).
fn walk_home(world: &mut WorldState, i: usize, size: i32) {
    let r = &world.residents[i];
    let Some(city_id) = r.city_id.as_deref() else { return };
    let players = world.cities.iter().any(|c| c.id == city_id && c.realm_id.is_some());
    if !players || r.aboard.is_some() || in_city_area(world, city_id, r.x, r.y, size) {
        return;
    }
    let at = (r.x as i32, r.y as i32);
    let home = buildings_of_city(world, city_id)
        .filter(|(_, b)| is_city_building(b) && b.kind != BuildingKind::Wall)
        .map(|(_, b)| tile_of(b))
        .min_by(|p, q| wrap_distance(size, at, *p).total_cmp(&wrap_distance(size, at, *q)));
    if let Some((x, y)) = home {
        walk_to(&mut world.residents[i], (f64::from(x), f64::from(y)));
    }
}

/// A child is born when its time has come (`giveBirth`): on the carrying parent's tile, into their
/// city and realm, inheriting both parents' base stats; the realm log says so, and the pair ends.
fn give_birth(world: &mut WorldState, parent_id: &str) -> Option<String> {
    let pi = resident_index(world, parent_id)?;
    let parent = &world.residents[pi];
    let carrying = parent.carrying.clone()?;
    if (world.tick as f64) - carrying.since < CARRYING_TICKS {
        return None;
    }
    let id = format!("r{}", world.next_id);
    world.next_id += 1;
    let parent = &world.residents[pi];
    let mut taken = resident_names_taken(world, parent.owner.as_deref(), parent.city_id.as_deref());
    let mut rand = Mulberry32::new(f64::from(hash_str(&format!("{}:{id}", world.seed))));
    let place = NewResident {
        id: &id,
        owner: parent.owner.as_deref(),
        city_id: parent.city_id.as_deref(),
        x: parent.x,
        y: parent.y,
        tick: world.tick as f64,
    };
    let child = new_child(
        &mut || rand.next(),
        [&base_stats(parent), &carrying.partner_base],
        &place,
        Some(&mut taken),
    );
    let parent_name = parent.name.clone();
    let partner_id = parent.pair.as_ref().map(|p| p.partner_id.clone());
    world.residents.push(child.clone());
    world.residents[pi].carrying = None;
    if let Some(partner_id) = partner_id {
        if let Some(partner) = resident_mut(world, &partner_id) {
            if partner.pair.as_ref().is_some_and(|p| p.partner_id == parent_id) {
                partner.pair = None;
            }
        }
    }
    world.residents[pi].pair = None;
    let what = RealmEventWhat::Born {
        resident_id: child.id.clone(),
        name: child.name.clone(),
        parents: [parent_name, carrying.partner_name],
    };
    record_event(world, child.owner.as_deref(), what);
    Some(child.id)
}

#[cfg(test)]
mod tests;
