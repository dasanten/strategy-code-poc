//! Driving (`CONTEXT.md`: Carriage, Hitched horse, Supply line, Stealing a carriage or horse): the
//! drive, unhitch and hitch orders.

use crate::world_index::resident_by_id;
use csp_shared::balance::MAP_SIZE;
use csp_shared::terrain::TerrainMap;
use csp_shared::world::{Army, DriveOrder, OrderRequest, ResidentOrder, Tile, WorldState};

use crate::order_meta::{OrderMeta, StepGroup};
use crate::order_sender::{commands, ordered_resident, realm_of, OrderSender};
use crate::orders::{int_field, str_field, OrderKind};
use crate::queries::alliance::commander_of;
use crate::queries::carriages::driver_of;
use crate::queries::command::{commands_carriage, steals_carriage};
use crate::queries::driving::{
    carriage_can_go_to, drive_off_problem, drive_problem, hitch_off_problem, hitch_problem,
    horse_to_steal, unhitch_problem,
};
use crate::running::{
    driver_goes_on, no_ties_mut, Arrival, By, Going, GoingMut, RunningOrder, Ties, To,
};
use crate::script_actions::{arg, place, ActionGroup, Request, ScriptAction};
use crate::script_views::ScriptType;
use crate::stealing::{take_over, Taken};
use csp_shared::world::Resident;

/// The realm's army a carriage goes after, or why it can't (`armyToSupply`).
pub fn army_to_supply<'w>(
    world: &'w WorldState,
    realm_id: &str,
    army_id: Option<&str>,
) -> Result<&'w Army, &'static str> {
    world
        .armies
        .iter()
        .find(|a| Some(a.id.as_str()) == army_id && a.realm_id == realm_id)
        .ok_or("not one of your armies")
}

/// Where an army stands to start with: its first member's tile (`armyStart`).
pub fn army_start(world: &WorldState, army: &Army) -> Tile {
    let first = army.member_ids.first().and_then(|id| resident_by_id(world, id));
    Tile { x: first.map_or(0.0, |r| r.x), y: first.map_or(0.0, |r| r.y) }
}

/// The drive order (`drive`): one of the Player's adult residents drives one of the Player's
/// carriages to a tile, or after an army of theirs as its supply wagon. Naming another
/// organization's carriage steals it, with a free horse of another organization on the tile when
/// it has none; for the realm's own carriage, only a horse the order names (`horseId`).
pub struct Drive;

impl OrderKind for Drive {
    fn validate(
        &self,
        world: &WorldState,
        sender: &OrderSender,
        order: &OrderRequest,
        terrain: Option<&TerrainMap>,
    ) -> Option<String> {
        let realm = realm_of(world, sender.user_id);
        let r = str_field(order, "residentId")
            .and_then(|id| crate::world_index::resident_index(world, id))
            .map(|i| &world.residents[i]);
        let (Some(realm), Some(r)) = (realm, r) else {
            return Some("not one of your residents".into());
        };
        if !commands(world, &realm.id, Some(r)) {
            return Some("not one of your residents".into());
        }
        let Some(carriage) =
            world.carriages.iter().find(|k| Some(k.id.as_str()) == str_field(order, "carriageId"))
        else {
            return Some("not one of your carriages".into());
        };
        let steals = steals_carriage(world, &realm.id, carriage);
        if !steals && !commands_carriage(world, &realm.id, Some(carriage)) {
            return Some("not one of your carriages".into());
        }
        if order.fields.contains_key("armyId") {
            if let Err(e) = army_to_supply(world, &realm.id, str_field(order, "armyId")) {
                return Some(e.into());
            }
        } else {
            let (Some(x), Some(y)) = (int_field(order, "x"), int_field(order, "y")) else {
                return Some("the target must be a tile".into());
            };
            if terrain.is_some_and(|t| !carriage_can_go_to(world, t, x as i32, y as i32)) {
                return Some("a carriage can’t go there".into());
            }
        }
        if steals {
            let size = terrain.map_or(MAP_SIZE, |t| t.size);
            return drive_off_problem(world, r, carriage, &realm.id, size);
        }
        if let Some(named) = str_field(order, "horseId") {
            if carriage.realm_id.as_deref() == Some(realm.id.as_str()) {
                return hitch_off_problem(world, r, carriage, &realm.id, Some(named));
            }
        }
        drive_problem(world, r, carriage)
    }

    fn apply(
        &self,
        world: &mut WorldState,
        _sender: &OrderSender,
        order: &OrderRequest,
        terrain: Option<&TerrainMap>,
    ) {
        let Some(i) = str_field(order, "residentId")
            .and_then(|id| crate::world_index::resident_index(world, id))
        else {
            return;
        };
        let Some(k) = world
            .carriages
            .iter()
            .position(|x| Some(x.id.as_str()) == str_field(order, "carriageId"))
        else {
            return;
        };
        let army_given = order.fields.contains_key("armyId");
        let army = army_given
            .then(|| {
                world
                    .armies
                    .iter()
                    .find(|a| Some(a.id.as_str()) == str_field(order, "armyId"))
                    .cloned()
            })
            .flatten();
        if army_given && army.is_none() {
            return;
        }
        let size = terrain.map_or(MAP_SIZE, |t| t.size);
        let r = &world.residents[i];
        let realm_id = commander_of(world, &r.id, r.owner.as_deref());
        let carriage = &world.carriages[k];
        match realm_id.as_deref() {
            Some(realm) if steals_carriage(world, realm, carriage) => {
                // Taken or driven by someone else since the order came: it goes no further.
                if drive_off_problem(world, r, carriage, realm, size).is_some() {
                    return;
                }
                let hitched = carriage
                    .horse_id
                    .as_deref()
                    .and_then(|id| crate::world_index::horse_index(world, &id[..]));
                let stolen = horse_to_steal(world, r, carriage, realm, None).map(|h| {
                    crate::world_index::horse_index(world, &h.id[..]).expect("a horse of the world")
                });
                let horse = hitched.or(stolen);
                // A taking from each owner is one theft, so a stranger's horse is one of its own.
                let together = horse.is_some_and(|h| {
                    world.horses[h].realm_id == carriage.realm_id
                        && world.horses[h].city_id == carriage.city_id
                });
                let thief = r.id.clone();
                let realm = realm.to_string();
                let taken = Taken {
                    carriage: Some(k),
                    horse: if together { horse } else { None },
                    vessel: None,
                };
                take_over(world, &thief, &realm, taken, size);
                if let Some(h) = stolen {
                    if !together {
                        take_over(
                            world,
                            &thief,
                            &realm,
                            Taken { carriage: None, horse: Some(h), vessel: None },
                            size,
                        );
                    }
                    world.carriages[k].horse_id = Some(world.horses[h].id.clone());
                }
            }
            Some(realm)
                if str_field(order, "horseId").is_some()
                    && carriage.realm_id.as_deref() == Some(realm) =>
            {
                let named = str_field(order, "horseId");
                if hitch_off_problem(world, r, carriage, realm, named).is_some() {
                    return;
                }
                let stolen = horse_to_steal(world, r, carriage, realm, named).map(|h| {
                    crate::world_index::horse_index(world, &h.id[..]).expect("a horse of the world")
                });
                if let Some(h) = stolen {
                    let (thief, realm) = (r.id.clone(), realm.to_string());
                    take_over(
                        world,
                        &thief,
                        &realm,
                        Taken { carriage: None, horse: Some(h), vessel: None },
                        size,
                    );
                    world.carriages[k].horse_id = Some(world.horses[h].id.clone());
                }
            }
            // Two drivers ordered onto one carriage in the same tick: the first one drives it.
            _ => {
                if drive_problem(world, r, carriage).is_some() {
                    return;
                }
            }
        }
        let carriage_id = world.carriages[k].id.clone();
        let order = match army {
            None => DriveOrder {
                carriage_id,
                target: Tile {
                    x: int_field(order, "x").unwrap_or(0.0),
                    y: int_field(order, "y").unwrap_or(0.0),
                },
                path: None,
                progress: 0.0,
                army: None,
                near: None,
            },
            Some(army) => DriveOrder {
                carriage_id,
                target: army_start(world, &army),
                path: None,
                progress: 0.0,
                army: Some(army.id.clone()),
                near: None,
            },
        };
        world.residents[i].order = Some(ResidentOrder::Drive(order));
    }
}

pub(crate) static DRIVE_META: OrderMeta = OrderMeta::request("drive", &Drive)
    .queue_step(StepGroup::Move)
    .gets_off_first()
    .adults_only()
    .script(&[DRIVE_ACTION]);

const DRIVE_ACTION: ScriptAction = ScriptAction {
    name: "drive",
    group: ActionGroup::Movement,
    request: Request::Fields(&[arg("carriageId"), arg("x"), arg("y"), arg("horseId")]),
    cost: 10.0,
    description: "Drive the carriage on my tile to a tile. Another realm’s carriage is stolen by that: it joins my realm at once, which is theft (see Standing). A carriage of mine with no horse of my realm there takes another realm’s only if I name it as `horseId`, which steals it too.",
    returns: ScriptType::String,
};

impl RunningOrder for DriveOrder {
    fn going(&self) -> Option<Going<'_>> {
        Some(Going {
            path: &self.path,
            progress: self.progress,
            now: true,
            by: By::Carriage { id: &self.carriage_id, keeps_food: 0.0 },
            to: To::tile(&self.target),
            near: self.near == Some(true),
            after: self.army.as_deref(),
            estimated: true,
        })
    }
    fn going_mut(&mut self) -> Option<GoingMut<'_>> {
        Some(GoingMut {
            after: Some(&mut self.target),
            ..GoingMut::new(&mut self.path, &mut self.progress)
        })
    }
    fn arrive(&mut self) -> Arrival {
        // A supply wagon's drive lasts as long as its army.
        if self.army.is_none() {
            return Arrival::Done;
        }
        GoingMut::new(&mut self.path, &mut self.progress).reset();
        Arrival::GoesOn
    }
    fn resume(&mut self, world: &WorldState, r: &Resident) -> bool {
        GoingMut::new(&mut self.path, &mut self.progress).reset_found();
        driver_goes_on(world, r, &self.carriage_id)
    }
    fn same(&self, kept: &Self) -> bool {
        self.carriage_id == kept.carriage_id
            && self.target == kept.target
            && self.army == kept.army
            && self.near == kept.near
    }
    fn ties(&self) -> Ties<'_> {
        Ties { supplies: self.army.as_deref(), ..Ties::NONE }
    }
    no_ties_mut!();
}

/// The unhitch order (`unhitch`): a grown resident of the carriage's realm on its tile unhitches
/// its horse, which stands free on the tile. A carriage being driven stops first.
pub struct Unhitch;

impl OrderKind for Unhitch {
    fn validate(
        &self,
        world: &WorldState,
        sender: &OrderSender,
        order: &OrderRequest,
        _terrain: Option<&TerrainMap>,
    ) -> Option<String> {
        let Some(r) = ordered_resident(world, sender, str_field(order, "residentId"))
            .map(|i| &world.residents[i])
        else {
            return Some("not one of your residents".into());
        };
        let carriage =
            world.carriages.iter().find(|k| Some(k.id.as_str()) == str_field(order, "carriageId"));
        unhitch_problem(r, carriage, world.tick as f64)
    }

    fn apply(
        &self,
        world: &mut WorldState,
        _sender: &OrderSender,
        order: &OrderRequest,
        _terrain: Option<&TerrainMap>,
    ) {
        let r = str_field(order, "residentId")
            .and_then(|id| crate::world_index::resident_index(world, id))
            .map(|i| &world.residents[i]);
        let Some(k) = world
            .carriages
            .iter()
            .position(|x| Some(x.id.as_str()) == str_field(order, "carriageId"))
        else {
            return;
        };
        let Some(r) = r else { return };
        if unhitch_problem(r, Some(&world.carriages[k]), world.tick as f64).is_some() {
            return;
        }
        let driver = driver_of(world, &world.carriages[k].id).map(|d| d.id.clone());
        if let Some(d) = driver {
            if let Some(d) =
                crate::world_index::resident_index(world, &d[..]).map(|i| &mut world.residents[i])
            {
                d.order = None;
            }
        }
        world.carriages[k].horse_id = None;
    }
}

pub(crate) static UNHITCH_META: OrderMeta = OrderMeta::request("unhitch", &Unhitch)
    .queue_step(StepGroup::Move)
    .gets_off_first()
    .script(&[UNHITCH_ACTION]);

const UNHITCH_ACTION: ScriptAction = ScriptAction {
    name: "unhitch",
    group: ActionGroup::Movement,
    request: Request::Fields(&[place("carriage", "carriageId")]),
    cost: 10.0,
    description: "Unhitch the horse from a carriage of my realm on my tile, by it or its id; the horse stands free there, and a driver stops.",
    returns: ScriptType::String,
};

/// The hitch order (`hitch`): a grown resident of the carriage's realm on its tile hitches the
/// horse they name, at once. Only the realm's own horses.
pub struct Hitch;

impl OrderKind for Hitch {
    fn validate(
        &self,
        world: &WorldState,
        sender: &OrderSender,
        order: &OrderRequest,
        _terrain: Option<&TerrainMap>,
    ) -> Option<String> {
        let Some(r) = ordered_resident(world, sender, str_field(order, "residentId"))
            .map(|i| &world.residents[i])
        else {
            return Some("not one of your residents".into());
        };
        let carriage =
            world.carriages.iter().find(|k| Some(k.id.as_str()) == str_field(order, "carriageId"));
        hitch_problem(world, r, carriage, str_field(order, "horseId"))
    }

    fn apply(
        &self,
        world: &mut WorldState,
        _sender: &OrderSender,
        order: &OrderRequest,
        _terrain: Option<&TerrainMap>,
    ) {
        let r = str_field(order, "residentId")
            .and_then(|id| crate::world_index::resident_index(world, id))
            .map(|i| &world.residents[i]);
        let Some(k) = world
            .carriages
            .iter()
            .position(|x| Some(x.id.as_str()) == str_field(order, "carriageId"))
        else {
            return;
        };
        let horse_id = str_field(order, "horseId");
        // Two hitching one horse in the same tick: the first one gets it.
        let Some(r) = r else { return };
        if hitch_problem(world, r, Some(&world.carriages[k]), horse_id).is_some() {
            return;
        }
        world.carriages[k].horse_id = horse_id.map(str::to_string);
    }
}

pub(crate) static HITCH_META: OrderMeta = OrderMeta::request("hitch", &Hitch)
    .queue_step(StepGroup::Move)
    .gets_off_first()
    .script(&[HITCH_ACTION]);

const HITCH_ACTION: ScriptAction = ScriptAction {
    name: "hitch",
    group: ActionGroup::Movement,
    request: Request::Fields(&[place("carriage", "carriageId"), place("horse", "horseId")]),
    cost: 10.0,
    description: "Hitch a horse to a carriage of my realm on my tile, each by it or its id, at once: a horse of my realm on that tile that pulls no carriage, nobody rides and isn’t Down. A horse already hitched stands free there.",
    returns: ScriptType::String,
};

#[cfg(test)]
mod mountain_tests;
#[cfg(test)]
mod tests;
