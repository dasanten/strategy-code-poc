//! What the Player is told of their realm on the socket besides what is in sight: how the veins
//! it works stand (`CONTEXT.md`: Running dry), whether drifters come (Drifters on the city card),
//! the goods on their way (Goods in the top bar) and its research (`docs/context/research.md`).
//! All of it in the welcome, then each only once it changed.

use csp_shared::world::WorldState;
use csp_sim::drifters::drifter_card;
use csp_sim::goods_on_the_way::goods_on_the_way;
use csp_sim::research::card::research_card;
use csp_sim::vein_stands::veins_seen_by;
use serde_json::{json, Map, Value};

use super::{if_changed, json_of};

/// Each card as the Player was last sent it, as JSON.
#[derive(Default)]
pub(super) struct RealmCards {
    veins: String,
    drifters: String,
    on_the_way: String,
    research: String,
}

impl RealmCards {
    /// Each card as it stands now, by its key in the socket's messages.
    fn now(world: &WorldState, realm_id: &str) -> [(&'static str, Value); 4] {
        [
            ("veins", json!(veins_seen_by(world, realm_id))),
            ("drifters", json!(drifter_card(world, realm_id))),
            ("onTheWay", json!(goods_on_the_way(world, realm_id))),
            ("research", json!(research_card(world, realm_id))),
        ]
    }

    /// What each card was last sent as, in the order of [`RealmCards::now`].
    fn last(&mut self) -> [&mut String; 4] {
        [&mut self.veins, &mut self.drifters, &mut self.on_the_way, &mut self.research]
    }

    /// Every card into the welcome `message`.
    pub(super) fn welcome(&mut self, world: &WorldState, realm_id: &str, message: &mut Value) {
        let message = message.as_object_mut().expect("a welcome is an object");
        for ((key, value), last) in Self::now(world, realm_id).into_iter().zip(self.last()) {
            *last = json_of(&value);
            message.insert(key.into(), value);
        }
    }

    /// Each card that changed since it was last sent into the `tick`.
    pub(super) fn tick(
        &mut self,
        world: &WorldState,
        realm_id: &str,
        tick: &mut Map<String, Value>,
    ) {
        for ((key, value), last) in Self::now(world, realm_id).into_iter().zip(self.last()) {
            if_changed(tick, key, last, value);
        }
    }
}
