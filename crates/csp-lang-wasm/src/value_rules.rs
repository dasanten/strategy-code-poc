//! The rules that take only values, no world (T122.5): costs, recipes, prices, fees, capacities,
//! paces, names and checks of what a Player sends. One entry, [`rule`], called by name with its
//! arguments as a JSON array and answering JSON, so a rule is one line here and one in
//! `packages/lang-wasm/src/rules.ts`. Each line calls `csp-sim`'s (or `csp-shared`'s) own function;
//! where the client's shape differs, the line converts.

use csp_lang::ParamInfo;
use csp_shared::world::{
    BuildingKind, CarriedFeeBy, Directive, DirectiveGoal, Good, ResourceKind, Stock, Task,
    TrainingSubject, WallMaterial, Waypoint,
};
use csp_shared::world::{Offer, OrderRequest, TradeSide};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use wasm_bindgen::prelude::wasm_bindgen;

use csp_sim::queries::{
    building, building_info, carriages, combat, demand, direct_offer, npc_trade, people, residents,
    transfer, walls, warehouse, warehouse_trade,
};

/// A tile as a rule takes it: (x, y).
type Tile = (f64, f64);

/// The arguments of a call, read as the tuple the rule takes.
fn args<T: DeserializeOwned>(name: &str, json: &str) -> Result<T, String> {
    serde_json::from_str(json).map_err(|e| format!("{name}: {e}"))
}

/// A building the client passes: a `SeenBuilding` as it was sent (its `is` too) or a plain one,
/// read the way the world mirror reads one, so the module needs no other reader for it.
fn building_arg(mut v: Value) -> Result<csp_shared::world::Building, String> {
    if let Some(map) = v.as_object_mut() {
        // What a Player sees of it besides the building, which these rules don't read.
        for key in ["is", "prices", "offers"] {
            map.remove(key);
        }
    }
    serde_json::from_value::<csp_shared::protocol::SeenBuilding>(v)
        .map(|seen| seen.building)
        .map_err(|e| format!("a building: {e}"))
}

/// The building in a call's only argument.
fn one_building(name: &str, json: &str) -> Result<csp_shared::world::Building, String> {
    let (b,): (Value,) = args(name, json)?;
    building_arg(b)
}

/// A resident the client passes, as a Player sees them (`SeenResident`) or whole, read the way the
/// world mirror reads one (`csp_sim::mirror::resident`). What the rules here never read of a
/// whole resident (their script, its log, what interrupted it) is left out first.
fn resident_arg(mut v: Value) -> Result<csp_shared::world::Resident, String> {
    if let Some(map) = v.as_object_mut() {
        for key in ["is", "script", "scriptLog", "interrupted", "givenUnderAttack"] {
            map.remove(key);
        }
    }
    serde_json::from_value::<csp_shared::protocol::SeenResident>(v)
        .map(csp_sim::mirror::resident)
        .map_err(|e| format!("a resident: {e}"))
}

/// A horse the client passes, as a Player sees it or whole (`csp_sim::mirror::horse`).
fn horse_arg(mut v: Value) -> Result<csp_shared::world::Horse, String> {
    if let Some(map) = v.as_object_mut() {
        map.remove("is");
    }
    serde_json::from_value::<csp_shared::protocol::SeenHorse>(v)
        .map(csp_sim::mirror::horse)
        .map_err(|e| format!("a horse: {e}"))
}

/// A carriage the client passes, as a Player sees it or whole (`csp_sim::mirror::carriage`).
fn carriage_arg(mut v: Value) -> Result<csp_shared::world::Carriage, String> {
    if let Some(map) = v.as_object_mut() {
        map.remove("is");
    }
    serde_json::from_value::<csp_shared::protocol::SeenCarriage>(v)
        .map(csp_sim::mirror::carriage)
        .map_err(|e| format!("a carriage: {e}"))
}

/// A trade holder as the client passes it: what it holds and the room it has left.
#[derive(serde::Deserialize)]
struct Holder {
    stock: Stock,
    room: f64,
}

impl Holder {
    fn as_holder(&self) -> warehouse_trade::TradeHolder<'_> {
        warehouse_trade::TradeHolder { stock: &self.stock, room: self.room }
    }
}

/// What stops a trade short, as the client names it.
fn limit_name(limit: warehouse_trade::TradeLimit) -> &'static str {
    use warehouse_trade::TradeLimit::*;
    match limit {
        Coins => "coins",
        Held => "held",
        Room => "room",
        Stock => "stock",
        TheirCoins => "theirCoins",
        TheirRoom => "theirRoom",
        Unwanted => "unwanted",
        Refused => "refused",
    }
}

/// A trade quote as the client has it: its limit only when something cut it short.
fn trade_quote(q: warehouse_trade::TradeQuote) -> Value {
    let mut out = json!({ "units": q.units, "coins": q.coins });
    if let Some(limit) = q.limit {
        out["limit"] = json!(limit_name(limit));
    }
    out
}

/// A price as the client has it.
fn price(p: warehouse::Price) -> Value {
    json!({ "buy": p.buy, "sell": p.sell })
}

/// A recipe as the client has it: its input and output, keyed by good.
fn recipe(r: &csp_shared::balance::Recipe) -> Value {
    serde_json::to_value(r).expect("serialisable")
}

/// Calls the rule `name` with `args`, a JSON array of its arguments; answers its result as JSON,
/// or an error for a rule it doesn't know or arguments it can't read.
#[wasm_bindgen(js_name = rule)]
pub fn rule(name: &str, json: &str) -> Result<String, String> {
    let out: Value = match name {
        // Building, repairing, rebuilding (`CONTEXT.md`: Construction site, Repairing, Ruin).
        "buildingWork" => {
            let (kind, under, material): (BuildingKind, Option<u8>, Option<WallMaterial>) =
                args(name, json)?;
            json!(building::build_work_for(kind, material) * building::work_factor(kind, under))
        }
        "materialsOfKind" => {
            let (kind, material): (BuildingKind, Option<WallMaterial>) = args(name, json)?;
            json!(building::build_materials_of(kind, material))
        }
        "workOfKind" => {
            let (kind, material): (BuildingKind, Option<WallMaterial>) = args(name, json)?;
            json!(building::build_work_for(kind, material))
        }
        "workFactor" => {
            let (kind, under): (BuildingKind, Option<u8>) = args(name, json)?;
            json!(building::work_factor(kind, under))
        }
        "hasChoice" => {
            let (kind,): (BuildingKind,) = args(name, json)?;
            json!(building::has_choice(kind))
        }
        "recipeFor" => {
            let (kind, makes): (BuildingKind, Option<Good>) = args(name, json)?;
            building::recipe_for(kind, makes.map(Good::name)).map_or(Value::Null, recipe)
        }
        "buildMenu" => {
            let (node,): (Option<ResourceKind>,) = args(name, json)?;
            json!(building::build_menu(node))
        }
        "buildingInfo" => {
            let (kind, node): (BuildingKind, Option<ResourceKind>) = args(name, json)?;
            let i = building_info::building_info(kind, node);
            json!({
                "kind": i.kind,
                "purpose": i.purpose,
                "recipes": i.recipes.iter().map(recipe).collect::<Vec<_>>(),
                "yields": i.yields,
                "skill": i.skill,
                "maxWorkers": i.max_workers,
                "footprint": i.footprint,
                "materials": i.materials,
                "work": i.work,
            })
        }
        "repairMaterials" => {
            let (kind,): (BuildingKind,) = args(name, json)?;
            json!(csp_sim::repair::repair_materials(kind))
        }
        "repairWork" => {
            let (kind,): (BuildingKind,) = args(name, json)?;
            json!(csp_sim::repair::repair_work(kind))
        }
        "rebuildMaterials" => {
            let (kind,): (BuildingKind,) = args(name, json)?;
            json!(csp_sim::ruins::rebuild_materials(kind))
        }
        "rebuildWork" => {
            let (kind,): (BuildingKind,) = args(name, json)?;
            json!(csp_sim::ruins::rebuild_work(kind))
        }
        // Carrying: weights, loads, food for the way (`CONTEXT.md`: Carriage, Caravan).
        "stockWeight" => {
            let (stock,): (Stock,) = args(name, json)?;
            json!(residents::stock_weight(&stock))
        }
        "loadLevel" => {
            let (load, capacity): (Stock, f64) = args(name, json)?;
            json!(carriages::load_level(&load, capacity))
        }
        "putAwayUnits" => {
            let (good, carried, own_food): (Good, f64, Option<f64>) = args(name, json)?;
            let own_food = own_food.unwrap_or(csp_shared::balance::OWN_FOOD);
            json!(csp_shared::goods::put_away_units(good.name(), carried, own_food))
        }
        // Prices and fees (`CONTEXT.md`: Warehouse, Transfer, Trader, NPC city prices).
        "priceFor" => {
            let (good, stock, floor): (Good, f64, f64) = args(name, json)?;
            price(warehouse::price_for(good, stock, floor))
        }
        "deliveryFee" => {
            let (kg, tiles): (f64, f64) = args(name, json)?;
            json!(warehouse_trade::delivery_fee(kg, tiles))
        }
        "transferLoad" => {
            let (good,): (Good,) = args(name, json)?;
            json!(transfer::transfer_load(good))
        }
        "transferLoadsFee" => {
            let (goods, tiles): (Stock, f64) = args(name, json)?;
            json!(demand::transfer_loads_fee(&goods, tiles))
        }
        "goodsToHandOver" => {
            let (goods, free): (Stock, Stock) = args(name, json)?;
            json!(demand::goods_to_hand_over(&goods, &free))
        }
        // NPC cities (`CONTEXT.md`: NPC city).
        // Checks of what a Player sends.
        "nameProblem" => {
            let (name_value, max_length): (Value, f64) = args(name, json)?;
            json!(people::name_problem(name_value.as_str(), max_length))
        }
        "foundingProblem" => {
            let (realm, leader): (Value, Value) = args(name, json)?;
            json!(people::founding_problem(realm.as_str(), leader.as_str()))
        }
        "demandNoteProblem" => {
            let (note,): (Option<Value>,) = args(name, json)?;
            json!(demand::demand_note_problem(note.as_ref()))
        }
        "queueStepsProblem" => {
            let (items,): (Option<Value>,) = args(name, json)?;
            json!(csp_sim::queue::queue_steps_problem(items.as_ref()))
        }
        "isParamNumber" => {
            let (value,): (Value,) = args(name, json)?;
            json!(csp_sim::script_api::is_param_number(&value))
        }
        // Research (`docs/context/research.md`: Cost of a topic, Improvement topic).
        "topicLevel" => {
            let (topic, level): (csp_shared::world::Topic, u32) = args(name, json)?;
            let (work, goods) = csp_sim::research::level_cost(topic, level);
            json!({ "work": work, "goods": goods })
        }
        // Time and places.
        "gameTime" => {
            let (tick,): (f64,) = args(name, json)?;
            let t = csp_shared::time::game_time(tick);
            json!({ "year": t.year, "day": t.day, "hour": t.hour, "minute": t.minute })
        }
        "formatGameTime" => {
            let (tick,): (f64,) = args(name, json)?;
            json!(csp_shared::time::format_game_time(tick))
        }
        "inContact" => {
            let (size, a, b): (i32, (i32, i32), (i32, i32)) = args(name, json)?;
            json!(combat::in_contact(size, a, b))
        }
        // Rules on a few fields of one thing (T122.5b): the client passes the fields.
        // A resident seen without a birth (`SeenResident`) has no age: NaN, as the client had it.
        "ageInYears" => {
            let (born_at, tick): (Option<f64>, f64) = args(name, json)?;
            let born_at = born_at.unwrap_or(f64::NAN);
            json!(residents::age_in_years(born_at, tick))
        }
        "canWork" => {
            let (born_at, tick): (Option<f64>, f64) = args(name, json)?;
            let born_at = born_at.unwrap_or(f64::NAN);
            json!(residents::can_work(born_at, tick))
        }
        "canHandle" => {
            let (born_at, tick, goods): (Option<f64>, f64, Vec<Value>) = args(name, json)?;
            let born_at = born_at.unwrap_or(f64::NAN);
            // A word that is no good is no child's good either.
            let goods: Option<Vec<Good>> =
                goods.into_iter().map(|g| serde_json::from_value(g).ok()).collect();
            json!(match goods {
                Some(goods) => csp_sim::queries::goods::can_handle(born_at, tick, &goods),
                None => residents::can_work(born_at, tick),
            })
        }
        "transferTiles" => {
            let (size, warehouse, from, to): (i32, Tile, Option<Tile>, Tile) = args(name, json)?;
            json!(transfer::transfer_tiles(size, warehouse, from, to))
        }
        "quoteTransfer" => {
            let (held, good, wanted, tiles, unload_share): (Stock, Good, f64, f64, f64) =
                args(name, json)?;
            let (units, fee) = transfer::quote_transfer(&held, good, wanted, tiles, unload_share);
            json!({ "units": units, "fee": fee })
        }
        "addWaypointProblem" => {
            let (held, x, y, label, size): (
                Vec<Waypoint>,
                Option<Value>,
                Option<Value>,
                Option<Value>,
                i32,
            ) = args(name, json)?;
            json!(csp_sim::waypoints::add_waypoint_problem(
                &held,
                x.as_ref(),
                y.as_ref(),
                label.as_ref(),
                size
            ))
        }
        "conditionProblem" => {
            let (c,): (Option<Value>,) = args(name, json)?;
            json!(csp_sim::conditions::condition_of(c.as_ref()).err())
        }
        "npcSwapRates" => {
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Line {
                good: Good,
                for_sale: f64,
                wanted: f64,
                buy: f64,
                sell: f64,
            }
            let (lines,): (Vec<Line>,) = args(name, json)?;
            let prices: Vec<npc_trade::NpcCityPrice> = lines
                .into_iter()
                .map(|l| npc_trade::NpcCityPrice {
                    good: l.good,
                    stock: 0.0,
                    for_sale: l.for_sale,
                    wanted: l.wanted,
                    buy: l.buy,
                    sell: l.sell,
                })
                .collect();
            let rates = csp_sim::queries::trade_quotes::npc_swap_rates(&prices);
            json!(rates
                .iter()
                .map(|r| json!({ "give": r.give, "gives": r.gives, "want": r.want, "units": r.units }))
                .collect::<Vec<_>>())
        }
        "targetParam" => {
            let (task,): (Option<Task>,) = args(name, json)?;
            json!(csp_sim::default_scripts::target_param(task))
        }
        "isWorkScript" => {
            let (params,): (Vec<ParamInfo>,) = args(name, json)?;
            json!(csp_sim::default_scripts::is_work_script(&params))
        }
        "paramNeedsValue" => {
            let (param,): (ParamInfo,) = args(name, json)?;
            json!(csp_sim::default_scripts::param_needs_value(&param))
        }
        "isParamChoice" => {
            let (param, value): (ParamInfo, Value) = args(name, json)?;
            json!(csp_sim::script_api::is_param_choice(&param, &value))
        }
        // Rules on one building (T122.5b): the client passes the building.
        "materialsNeeded" => json!(building::materials_needed(&one_building(name, json)?)),
        "workNeeded" => json!(building::work_needed(&one_building(name, json)?)),
        "teardownWork" => json!(building::teardown_work(&one_building(name, json)?)),
        "teardownLeft" => json!(building::teardown_left(&one_building(name, json)?)),
        "teardownReturns" => json!(building::teardown_returns(&one_building(name, json)?)),
        "conditionOf" => {
            let b = one_building(name, json)?;
            json!(csp_sim::repair::condition_of(&b).map(|c| c.name()))
        }
        "repairable" => json!(csp_sim::repair::repairable(&one_building(name, json)?)),
        "wallStrength" => json!(walls::wall_strength(&one_building(name, json)?)),
        "wallStrengthLeft" => json!(walls::wall_strength_left(&one_building(name, json)?)),
        // Rules on one resident or horse (T122.5b): the client passes them.
        "madePerDay" => {
            let (r, kind, good, tick): (Value, BuildingKind, Good, f64) = args(name, json)?;
            json!(csp_sim::queries::balance::made_per_day(&resident_arg(r)?, kind, good, tick))
        }
        // What a realm's known topics multiply by (`docs/context/research.md`, T135.5): the
        // client passes its realm's levels.
        "researchFactors" => {
            let (known,): (std::collections::HashMap<csp_shared::world::Topic, u32>,) =
                args(name, json)?;
            let levels = |t| known.get(&t).copied().unwrap_or(0);
            json!(csp_sim::research::effects::research_factors(&levels))
        }
        "topicGain" => {
            let (topic, level): (csp_shared::world::Topic, u32) = args(name, json)?;
            json!(csp_sim::research::effects::topic_gain(topic, level))
        }
        "subjectValue" => {
            let (r, subject, tick): (Value, TrainingSubject, f64) = args(name, json)?;
            json!(csp_sim::queries::balance::subject_value(&resident_arg(r)?, subject, tick))
        }
        "trainingCeiling" => {
            let (trainee, teacher, subject, tick): (Value, Value, TrainingSubject, f64) =
                args(name, json)?;
            let (trainee, teacher) = (resident_arg(trainee)?, resident_arg(teacher)?);
            json!(csp_sim::queries::balance::training_ceiling(&trainee, &teacher, subject, tick))
        }
        "unitsThatFit" => {
            let (r, good, tick): (Value, Good, f64) = args(name, json)?;
            json!(csp_sim::queries::goods::units_that_fit(&resident_arg(r)?, good, tick))
        }
        "horseBuyerProblem" => {
            let (r, price, tick): (Value, f64, f64) = args(name, json)?;
            json!(csp_sim::queries::trade_quotes::horse_buyer_problem(
                &resident_arg(r)?,
                price,
                tick
            ))
        }
        "horseSellerProblem" => {
            let (r, price, tick): (Value, f64, f64) = args(name, json)?;
            json!(csp_sim::queries::trade_quotes::horse_seller_problem(
                &resident_arg(r)?,
                price,
                tick
            ))
        }
        "horseAgeInYears" => {
            let (h, tick): (Value, f64) = args(name, json)?;
            json!(residents::horse_age_in_years(&horse_arg(h)?, tick))
        }
        "feedProblem" => {
            let (feeder, target, tick, size): (Value, Option<Value>, f64, i32) = args(name, json)?;
            let feeder = resident_arg(feeder)?;
            let target = target.map(resident_arg).transpose()?;
            json!(csp_sim::reviving::feed_problem(&feeder, target.as_ref(), tick, size))
        }
        // Rules on one contract, realm, directive or carriage (T122.5b): the client passes it.
        "workPace" => {
            let (b, workers, tick, under): (Value, Vec<Value>, f64, Option<u8>) = args(name, json)?;
            let b = building_arg(b)?;
            let workers =
                workers.into_iter().map(resident_arg).collect::<Result<Vec<_>, String>>()?;
            let refs: Vec<&csp_shared::world::Resident> = workers.iter().collect();
            json!(building::work_pace(&b, &refs, tick, under))
        }
        "goalMet" => {
            let (d, goal): (Directive, DirectiveGoal) = args(name, json)?;
            json!(csp_sim::directive::goal_met(&d, &goal))
        }
        "carriedFeesOver" => {
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Way {
                sender_tiles: f64,
                other_tiles: f64,
            }
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Goods {
                gives: Good,
                gives_units: f64,
                wants: Good,
                wants_units: f64,
                times: f64,
            }
            let (way, fee_by, g): (Way, CarriedFeeBy, Goods) = args(name, json)?;
            let way = direct_offer::CarriedWay {
                sender_tiles: way.sender_tiles,
                other_tiles: way.other_tiles,
            };
            let goods = direct_offer::OfferGoods {
                gives: g.gives,
                gives_units: g.gives_units,
                wants: g.wants,
                wants_units: g.wants_units,
                times: g.times,
            };
            let (sender, other) = direct_offer::carried_fees_over(&way, fee_by, goods);
            json!({ "senderFee": sender, "otherFee": other })
        }
        "boarderProblem" => {
            let (r, k): (Value, Value) = args(name, json)?;
            let (r, k) = (resident_arg(r)?, carriage_arg(k)?);
            json!(csp_sim::queries::driving::boarder_problem(&r, &k))
        }
        "unhitchProblem" => {
            let (r, k, tick): (Value, Option<Value>, f64) = args(name, json)?;
            let r = resident_arg(r)?;
            let k = k.map(carriage_arg).transpose()?;
            json!(csp_sim::queries::driving::unhitch_problem(&r, k.as_ref(), tick))
        }
        // The last rules on one thing (T122.5b): who works on a site, trade holders and quotes,
        // a city's, and a queue step's.
        "workingOn" => {
            let (b, residents, tearing_down, size): (Value, Vec<Value>, bool, i32) =
                args(name, json)?;
            let b = building_arg(b)?;
            let residents =
                residents.into_iter().map(resident_arg).collect::<Result<Vec<_>, String>>()?;
            let on = building::working_on(&b, &residents, tearing_down, size);
            json!(on.iter().map(|r| r.id.as_str()).collect::<Vec<_>>())
        }
        "handsOf" => {
            let (r, tick): (Value, f64) = args(name, json)?;
            let r = resident_arg(r)?;
            let h = warehouse_trade::hands_of(&r, tick);
            json!({ "stock": h.stock, "room": h.room })
        }
        "loadOf" => {
            let (k, capacity): (Value, f64) = args(name, json)?;
            let k = carriage_arg(k)?;
            let h = warehouse_trade::load_of(&k, capacity);
            json!({ "stock": h.stock, "room": h.room })
        }
        "quoteAtPrices" => {
            let (stock, floor, coin_stock, holder, side, good, wanted, owed, their_room): (
                f64,
                f64,
                f64,
                Holder,
                TradeSide,
                Good,
                f64,
                f64,
                Option<f64>,
            ) = args(name, json)?;
            let q = warehouse_trade::quote_at_prices(
                stock,
                floor,
                coin_stock,
                holder.as_holder(),
                side,
                good,
                wanted,
                owed,
                their_room.unwrap_or(f64::INFINITY),
                &[],
            );
            trade_quote(q)
        }
        "quoteTraderTrade" => {
            let (escorts, load, capacity, holder, side, good, wanted): (
                usize,
                Stock,
                f64,
                Holder,
                TradeSide,
                Good,
                f64,
            ) = args(name, json)?;
            let q = csp_sim::queries::trade_quotes::quote_trader_trade(
                escorts,
                &load,
                capacity,
                holder.as_holder(),
                side,
                good,
                wanted,
                &[],
            );
            trade_quote(q)
        }
        "quoteOffer" => {
            let (offer, holder, wanted, available): (Offer, Holder, f64, Option<f64>) =
                args(name, json)?;
            let q = csp_sim::queries::offers::quote_offer(
                &offer,
                &holder.as_holder(),
                wanted,
                available.unwrap_or(f64::INFINITY),
            );
            let mut out = json!({ "times": q.times, "gives": q.gives, "wants": q.wants });
            if let Some(limit) = q.limit {
                out["limit"] = json!(limit_name(limit));
            }
            out
        }
        "neverEnds" => {
            let (order,): (OrderRequest,) = args(name, json)?;
            json!(csp_sim::queue::never_ends(&order))
        }
        "feedsOnce" => {
            let (order,): (OrderRequest,) = args(name, json)?;
            json!(csp_sim::queue::feeds_once(&order))
        }
        "stepLine" => {
            let (order,): (OrderRequest,) = args(name, json)?;
            json!(csp_sim::queue::step_line(&order))
        }
        // Swaps, traders and stables (T122.5b).
        "cutSwap" => {
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Terms {
                give: Good,
                want: Good,
                wanted: f64,
                holder: Holder,
                /// None for no end, as JSON has no Infinity.
                spare: Option<f64>,
                takes: Option<f64>,
                place_coins: Option<f64>,
                /// The price of the 1st, 2nd, ... unit of `want`, as far as the swap can go.
                want_prices: Vec<f64>,
                /// What is paid for the 1st, 2nd, ... unit of `give`, as far as it can go.
                give_prices: Vec<f64>,
            }
            let (t,): (Terms,) = args(name, json)?;
            let nth = |prices: &[f64], n: f64| prices.get(n as usize - 1).copied().unwrap_or(0.0);
            let q = csp_sim::queries::trade_quotes::cut_swap(
                csp_sim::queries::trade_quotes::SwapTerms {
                    give: t.give,
                    want: t.want,
                    wanted: t.wanted,
                    holder: t.holder.as_holder(),
                    spare: t.spare.unwrap_or(f64::INFINITY),
                    takes: t.takes.unwrap_or(f64::INFINITY),
                    place_coins: t.place_coins.unwrap_or(f64::INFINITY),
                    want_price: |n| nth(&t.want_prices, n),
                    give_price: |n| nth(&t.give_prices, n),
                },
            );
            let mut out = json!({
                "units": q.units,
                "gives": q.gives,
                "coins": q.coins,
                "bought": q.bought,
                "sold": q.sold,
            });
            if let Some(limit) = q.limit {
                out["limit"] = json!(limit_name(limit));
            }
            out
        }
        "horsesIn" => {
            let (horses, stable): (Vec<Value>, Value) = args(name, json)?;
            let horses = horses.into_iter().map(horse_arg).collect::<Result<Vec<_>, String>>()?;
            let stable = building_arg(stable)?;
            let inside = csp_sim::queries::horses::horses_in(&horses, &stable);
            json!(inside.iter().map(|h| h.id.as_str()).collect::<Vec<_>>())
        }
        "keptBreeding" => {
            let (stable, horse_ids): (Value, Vec<String>) = args(name, json)?;
            let stable = building_arg(stable)?;
            json!(csp_sim::queries::breeding::kept_breeding(&stable, &horse_ids))
        }
        _ => return Err(format!("no rule {name}")),
    };
    Ok(serde_json::to_string(&out).expect("serialisable"))
}
