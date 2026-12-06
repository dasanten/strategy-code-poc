//! The random-order run's entries for trade and offers (see [`super::GENERATORS`]).

use csp_shared::world::{Building, BuildingKind, Good, Resident};
use serde_json::{json, Map, Value};

use super::{name_of, obj, r_tile, tile, Gen, Make};

/// The entries of the kinds that trade and make, take and answer offers.
pub(super) const TRADE: &[(&str, Make)] = &[
    // Trade.
    ("buy", |g| trade(g, false)),
    ("sell", |g| trade(g, true)),
    ("swap", |g| {
        let warehouses = g.warehouses();
        let (r, _) = g.on_one_of(&warehouses);
        let give = g.carried_good(r.unwrap_or(g.me), &[Good::Coins, Good::Food]);
        let want = g.other_good(give);
        g.for_r(r, json!({ "give": name_of(give), "want": name_of(want), "units": 1 }))
    }),
    ("buyHorse", |g| {
        let w = g.world;
        let npc = g.npc_cities();
        let stables = g.buildings_of(BuildingKind::Stable, &npc);
        let (r, stable) = g.on_one_of(&stables);
        let horses: Vec<&str> = w
            .horses
            .iter()
            .filter(|h| h.realm_id.is_none() && stable.is_some_and(|s| g.covers(s, tile(h.x, h.y))))
            .map(|h| h.id.as_str())
            .collect();
        let h = g.pick(&horses);
        g.for_r(r, json!({ "horseId": h }))
    }),
    ("sellHorse", |g| {
        let w = g.world;
        let realm = g.realm;
        let npc = g.npc_cities();
        let stables = g.buildings_of(BuildingKind::Stable, &npc);
        let mine: Vec<&csp_shared::world::Horse> = w
            .horses
            .iter()
            .filter(|h| {
                h.realm_id.as_deref() == Some(realm)
                    && stables.iter().any(|s| g.covers(s, tile(h.x, h.y)))
            })
            .collect();
        let h = g.pick(&mine);
        let r = g.mine_where(|_, r| h.is_some_and(|h| tile(h.x, h.y) == r_tile(r)));
        g.for_r(r, json!({ "horseId": h.map(|h| h.id.as_str()) }))
    }),
    ("buyCity", |g| {
        let npc = g.npc_cities();
        let halls: Vec<&Building> = g
            .world
            .buildings
            .iter()
            .filter(|b| {
                b.kind == BuildingKind::TownHall
                    && b.city_id.as_deref().is_some_and(|c| npc.contains(&c))
            })
            .collect();
        let (r, hall) = g.on_one_of(&halls);
        g.for_r(r, json!({ "cityId": hall.and_then(|h| h.city_id.as_deref()) }))
    }),
    ("handIn", |g| {
        let warehouses = g.warehouses();
        let (r, _) = g.on_one_of(&warehouses);
        let good = g.carried_good(r.unwrap_or(g.me), &[Good::Coins]);
        g.for_r(
            r,
            json!({ "good": name_of(good), "units": g.between(1, 2), "toCityId": g.other_city() }),
        )
    }),
    ("transfer", |g| {
        let good = g.pick(&[Good::Wood, Good::Food, Good::Stone]).unwrap_or(Good::Wood);
        obj(
            json!({ "fromCityId": g.my_city(), "good": name_of(good), "units": g.between(1, 3), "toCityId": g.other_city() }),
        )
    }),
    ("buyOff", |g| {
        let realm = g.realm;
        let d = g.world.directives.iter().find(|d| d.target == realm).map(|d| d.id.clone());
        let warehouses = g.warehouses();
        let (r, _) = g.on_one_of(&warehouses);
        g.for_r(r, json!({ "directiveId": d }))
    }),
    ("payDebt", |g| {
        let warehouses = g.warehouses();
        let (r, _) = g.on_one_of(&warehouses);
        g.for_r(r, json!({ "coins": g.between(1, 10) }))
    }),
    // Offers.
    ("postOffer", |g| {
        let storages = g.my_buildings(BuildingKind::Storage);
        let s = g.pick(&storages);
        let mut fields = g.offer_terms(s);
        fields.insert("storageId".into(), json!(s.map(|s| s.id.as_str())));
        fields
    }),
    ("takeDownOffer", |g| {
        let realm = g.realm;
        let offers: Vec<&str> =
            g.world.offers.iter().filter(|o| o.realm_id == realm).map(|o| o.id.as_str()).collect();
        obj(json!({ "offerId": g.pick(&offers) }))
    }),
    ("acceptOffer", |g| {
        let w = g.world;
        let realm = g.realm;
        let open: Vec<&csp_shared::world::Offer> = w
            .offers
            .iter()
            .filter(|o| {
                o.realm_id != realm
                    && o.direct.as_ref().is_none_or(|d| d.to_id == realm && d.carried.is_none())
            })
            .collect();
        let at = |g: &Gen, r: &Resident| {
            open.iter().copied().find(|o| {
                w.buildings.iter().any(|b| b.id == o.storage_id && g.covers(b, r_tile(r)))
                    && r.carried.get(&o.wants).is_some_and(|n| *n >= o.wants_units)
            })
        };
        let r = g.mine_where(|g, r| g.grown(r) && at(g, r).is_some());
        let o = r.and_then(|r| at(g, r)).or_else(|| open.first().copied());
        g.for_r(r, json!({ "offerId": o.map(|o| o.id.as_str()), "times": 1 }))
    }),
    ("sendDirectOffer", |g| {
        let storages = g.my_buildings(BuildingKind::Storage);
        let s = g.pick(&storages);
        let mut fields = g.offer_terms(s);
        fields.insert("storageId".into(), json!(s.map(|s| s.id.as_str())));
        fields.insert("toId".into(), json!(g.other_realm()));
        fields
    }),
    ("sendCarriedOffer", |g| {
        let storages = g.my_buildings(BuildingKind::Storage);
        let s = g.pick(&storages);
        let mut fields = g.offer_terms(s);
        let to = g.other_realm();
        let to_city = to.map(|t| g.realm_cities(t)).and_then(|c| c.first().copied());
        fields.insert("toId".into(), json!(to));
        fields.insert("fromCityId".into(), g.my_city());
        fields.insert("toCityId".into(), json!(to_city));
        fields.insert("feeBy".into(), json!(g.pick(&["sender", "split"])));
        fields.insert("times".into(), json!(1));
        fields
    }),
    ("acceptCarriedOffer", |g| directed(g, true)),
    ("declineOffer", |g| directed(g, false)),
];

/// Buy and Sell: by someone standing on a trading warehouse or an NPC city's storage.
fn trade(g: &mut Gen, sell: bool) -> Map<String, Value> {
    let mut places = g.warehouses();
    let npc = g.npc_cities();
    places.extend(g.buildings_of(BuildingKind::Storage, &npc));
    let (r, _) = g.on_one_of(&places);
    let good = if sell {
        g.carried_good(r.unwrap_or(g.me), &[Good::Coins])
    } else {
        g.pick(&[Good::Food, Good::Wood, Good::Stone, Good::Iron]).unwrap_or(Good::Food)
    };
    let units = g.between(1, 3);
    g.for_r(r, json!({ "good": name_of(good), "units": units }))
}

/// Accept carried offer and Decline offer: an offer directed at the realm.
fn directed(g: &mut Gen, carried: bool) -> Map<String, Value> {
    let realm = g.realm;
    let offers: Vec<&str> = g
        .world
        .offers
        .iter()
        .filter(|o| {
            o.direct.as_ref().is_some_and(|d| d.to_id == realm && (!carried || d.carried.is_some()))
        })
        .map(|o| o.id.as_str())
        .collect();
    obj(json!({ "offerId": g.pick(&offers) }))
}
