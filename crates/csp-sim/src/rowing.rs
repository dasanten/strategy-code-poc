//! Rowing (`CONTEXT.md`: Rowing, Seafaring): the row order, by which a grown resident aboard a
//! boat of their realm, or beside it (boarding first), takes its oars and rows it to a water tile.
//! The steps themselves are found and taken by the walking (`walking.rs`), over water only.

use csp_shared::balance::{MAP_SIZE, PASSENGER_WEIGHT};
use csp_shared::terrain::TerrainMap;
use csp_shared::world::{
    OrderRequest, Resident, ResidentOrder, RowOrder, Tile, Vessel, VesselKind, WorldState,
};

use crate::order_meta::{OrderMeta, StepGroup};
use crate::order_sender::{ordered_resident, realm_of, OrderSender};
use crate::orders::{int_field, str_field, OrderKind};
use crate::queries::carriages::driven_carriage_id;
use crate::queries::residents::can_work;
use crate::queries::vessels::{
    beside_vessel, row_off_problem, row_target, steals_vessel, vessel_by_id, vessel_of_resident,
    vessel_room,
};
use crate::running::{no_ties, same_when_equal, Arrival, By, Going, GoingMut, RunningOrder, To};
use crate::script_actions::{arg, place, ActionGroup, Request, ScriptAction};
use crate::script_views::ScriptType;
use crate::stealing::{take_over, Taken};

/// Why a resident can't take a vessel's oars now (`CONTEXT.md`: Rowing): grown, of its realm,
/// aboard it or beside it, on no horse and driving nothing. One boarding from beside it who would
/// put its rower among the passengers needs room for them.
pub fn row_problem(world: &WorldState, r: &Resident, v: &Vessel) -> Option<String> {
    let aboard_it = r.aboard.as_deref() == Some(v.id.as_str());
    let problem = if v.kind == VesselKind::Ship {
        // `CONTEXT.md`: Sailing: a ship is sailed by its crew, never rowed.
        "a ship is sailed, not rowed"
    } else if !can_work(r.born_at, world.tick as f64) {
        "children can’t row"
    } else if !vessel_of_resident(v, r) {
        "not a boat of your realm"
    } else if r.aboard.is_some() && !aboard_it {
        "aboard another carriage or boat"
    } else if !aboard_it && !beside_vessel(world, v, r.x, r.y) {
        "that boat is not beside the resident"
    } else if driven_carriage_id(r).is_some() {
        "the driver can’t row"
    } else if r.riding.is_some() {
        "no horse goes aboard: dismount first"
    } else if !aboard_it
        && v.rower_id.as_deref().is_some_and(|id| id != r.id)
        && vessel_room(world, v) < PASSENGER_WEIGHT - 1e-9
    {
        // The one at the oars becomes a passenger.
        "the boat is full"
    } else {
        return None;
    };
    Some(problem.to_string())
}

/// A checked row order: the rower and the boat, by their places in the world, the water tile to
/// row to (with the map at hand), and the realm that steals the boat by it, if it does.
type Checked = (usize, usize, Option<(i32, i32)>, Option<String>);

/// The row order (`row`): one of the Player's residents rows a boat (`vesselId`) to (x, y), or the
/// nearest free water tile beside it when it is land. Beside the boat, they board it first. They
/// take its oars, and the one at them before becomes a passenger. Naming another organization's
/// boat beside them steals it with its load (`CONTEXT.md`: Stealing a carriage or horse).
pub struct Row;

impl Row {
    /// The resident (by index), the boat and the water tile to row to, or why not.
    fn check(
        world: &WorldState,
        sender: &OrderSender,
        order: &OrderRequest,
        terrain: Option<&TerrainMap>,
    ) -> Result<Checked, String> {
        let Some(i) = ordered_resident(world, sender, str_field(order, "residentId")) else {
            return Err("not one of your residents".into());
        };
        let Some(v) = str_field(order, "vesselId").and_then(|id| vessel_by_id(world, id)) else {
            return Err("no such boat".into());
        };
        // Another organization's boat, or nobody's, is stolen by rowing it off, only by a
        // resident of the ordering realm itself (`CONTEXT.md`: Stealing a carriage or horse).
        let r = &world.residents[i];
        let thief_realm = realm_of(world, sender.user_id)
            .filter(|_| sender.npc_city_id.is_none())
            .map(|realm| realm.id.clone())
            .filter(|realm| r.owner.as_deref() == Some(realm.as_str()) && steals_vessel(v, realm));
        let problem = match &thief_realm {
            Some(realm) => row_off_problem(world, r, v, realm),
            None => row_problem(world, r, v),
        };
        if let Some(p) = problem {
            return Err(p);
        }
        let (Some(x), Some(y)) = (int_field(order, "x"), int_field(order, "y")) else {
            return Err("the target must be a tile".into());
        };
        let to = match terrain {
            Some(map) => Some(
                row_target(world, map, v, x as i32, y as i32)
                    .ok_or("no free water beside that tile")?,
            ),
            None => None,
        };
        let vi = world.vessels.iter().position(|x| x.id == v.id).expect("a vessel of the world");
        Ok((i, vi, to, thief_realm))
    }
}

impl OrderKind for Row {
    fn validate(
        &self,
        world: &WorldState,
        sender: &OrderSender,
        order: &OrderRequest,
        terrain: Option<&TerrainMap>,
    ) -> Option<String> {
        Row::check(world, sender, order, terrain).err()
    }

    fn apply(
        &self,
        world: &mut WorldState,
        sender: &OrderSender,
        order: &OrderRequest,
        terrain: Option<&TerrainMap>,
    ) {
        // Taken or rowed by someone else since the order came: it goes nowhere.
        let Ok((i, vi, to, thief_realm)) = Row::check(world, sender, order, terrain) else {
            return;
        };
        if let Some(realm) = thief_realm {
            let (thief, size) =
                (world.residents[i].id.clone(), terrain.map_or(MAP_SIZE, |t| t.size));
            take_over(world, &thief, &realm, Taken { vessel: Some(vi), ..Taken::default() }, size);
        }
        let (x, y) = to.unwrap_or_else(|| {
            (
                int_field(order, "x").unwrap_or(0.0) as i32,
                int_field(order, "y").unwrap_or(0.0) as i32,
            )
        });
        let v = &mut world.vessels[vi];
        let (vid, vx, vy) = (v.id.clone(), v.x, v.y);
        v.rower_id = Some(world.residents[i].id.clone());
        let r = &mut world.residents[i];
        r.aboard = Some(vid.clone());
        (r.x, r.y) = (vx, vy);
        crate::crowd::moved();
        r.order = Some(ResidentOrder::Row(RowOrder {
            vessel_id: vid,
            target: Tile { x: f64::from(x), y: f64::from(y) },
            path: None,
            progress: 0.0,
        }));
    }
}

pub(crate) static ROW_META: OrderMeta =
    OrderMeta::request("row", &Row).queue_step(StepGroup::Move).adults_only().script(&[ROW_ACTION]);

const ROW_ACTION: ScriptAction = ScriptAction {
    name: "row",
    group: ActionGroup::Movement,
    request: Request::Fields(&[place("vessel", "vesselId"), arg("x"), arg("y")]),
    cost: 10.0,
    description: "Row a boat of my realm, by it or its id, to the water tile x, y, or to the nearest free water tile beside it when x, y is land. I must be aboard it or beside it (I board first), and grown. A Step at a time over water; my Strength and Seafaring set the pace, and rowing teaches Seafaring. My order is \"row\" until it gets there.",
    returns: ScriptType::String,
};

impl RunningOrder<Row> for RowOrder {
    fn going(&self) -> Option<Going<'_>> {
        Some(Going {
            path: &self.path,
            progress: self.progress,
            now: true,
            by: By::Oars(&self.vessel_id),
            to: To::tile(&self.target),
            near: false,
            after: None,
            // Over water: no arrival estimate until rowing has a pace of its own (Daniel,
            // 2026-11-25, #1621).
            estimated: false,
        })
    }
    fn going_mut(&mut self) -> Option<GoingMut<'_>> {
        Some(GoingMut::new(&mut self.path, &mut self.progress))
    }
    fn arrive(&mut self) -> Arrival {
        Arrival::Done
    }
    fn resume(&mut self, _: &WorldState, _: &Resident) -> bool {
        // Found again from where they stand: they may have moved meanwhile (#1619).
        GoingMut::new(&mut self.path, &mut self.progress).reset_found();
        true
    }
    same_when_equal!();
    no_ties!();
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod theft_tests;
