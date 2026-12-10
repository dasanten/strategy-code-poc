//! The gate order (`CONTEXT.md`: Walls in combat): a city's realm opens or closes one of its
//! gates, at the start of the next tick like an alliance's decision.

use csp_shared::terrain::TerrainMap;
use csp_shared::world::{BuildingKind, OrderRequest, WorldState};

use crate::order_meta::OrderMeta;
use crate::order_sender::{realm_of, OrderSender};
use crate::orders::{bool_field, str_field, OrderKind};

/// Where in `world.buildings` the finished gate `gate_id` of one of the sender's cities stands, or
/// why there is none (`ownGate`).
fn own_gate(
    world: &WorldState,
    sender: &OrderSender,
    gate_id: Option<&str>,
) -> Result<usize, &'static str> {
    let realm = realm_of(world, sender.user_id);
    let i = gate_id
        .and_then(|id| crate::world_index::building_index(world, id))
        .filter(|&i| world.buildings[i].kind == BuildingKind::Gate)
        .ok_or("no such gate")?;
    let gate = &world.buildings[i];
    if gate.site.is_some() {
        return Err("that gate is not finished yet");
    }
    let city = gate
        .city_id
        .as_deref()
        .and_then(|id| crate::world_index::city_index(world, id))
        .map(|i| &world.cities[i]);
    match (realm, city) {
        (Some(realm), Some(city)) if city.realm_id.as_deref() == Some(realm.id.as_str()) => Ok(i),
        _ => Err("not a gate of your cities"),
    }
}

/// The gate order (`setGate`).
pub struct SetGate;

impl OrderKind for SetGate {
    fn validate(
        &self,
        world: &WorldState,
        sender: &OrderSender,
        order: &OrderRequest,
        _terrain: Option<&TerrainMap>,
    ) -> Option<String> {
        if bool_field(order, "open").is_none() {
            return Some("say whether the gate should be open".into());
        }
        own_gate(world, sender, str_field(order, "gateId")).err().map(str::to_string)
    }

    fn apply(
        &self,
        world: &mut WorldState,
        sender: &OrderSender,
        order: &OrderRequest,
        _terrain: Option<&TerrainMap>,
    ) {
        let Ok(i) = own_gate(world, sender, str_field(order, "gateId")) else { return };
        let gate = &mut world.buildings[i];
        // `open` is checked when the order comes; `if (open)` treats anything else as closing.
        gate.closed = if bool_field(order, "open") == Some(true) { None } else { Some(true) };
    }
}

pub(crate) static SET_GATE_META: OrderMeta = OrderMeta::request("setGate", &SetGate);

#[cfg(test)]
mod tests;
