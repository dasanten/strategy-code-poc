//! A Player's starting city that researches (T135.12): on the game's defaults, with a Player who
//! sends the orders the game's UI sends, as tasks started directly. Two residents gather Wood and
//! one Stone by hand; once the storage holds an Academy's materials those three build it; then
//! every grown resident with nothing to do becomes a scholar (up to the Academy's room), the rest
//! farm. The topics go in the order a Player starting out would take them, each once its goods
//! can come from Wood, Stone and Food, then Building methods level after level.

use std::sync::Arc;

use csp_shared::balance::{ACADEMY_MAX_SCHOLARS, FOOD_PER_DAY};
use csp_shared::terrain::TerrainMap;
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{BuildingKind, Good, Topic, WorldState};
use serde_json::{json, Value};

use super::{days_to_run, held_by, keep_books, Counts};
use crate::npc_slow::game_year::{runner, Players};
use crate::order_sender::OrderSender;
use crate::orders::{OrderQueue, OrderReply};
use crate::queries::building::build_at_problem_of;
use crate::queries::residents::can_work;
use crate::research::knows;
use crate::starting_city::found_starting_city;
use crate::terrain_gen::generate_terrain;
use crate::world::generate_world;

/// The topics the Player takes, in order; then Building methods without end.
const TOPICS: [Topic; 5] =
    [Topic::Mining, Topic::CropRotation, Topic::Masonry, Topic::Drill, Topic::Boats];

/// Game days of eating in its storages above which the Player puts another farmer to research.
const FOOD_HIGH_DAYS: f64 = 30.0;

/// Game days of eating below which the Player sends a scholar back to the farm.
const FOOD_LOW_DAYS: f64 = 15.0;

/// The Player's side: their orders, sent as the UI sends them.
struct Player {
    orders: OrderQueue,
    city: String,
    gatherers: Vec<String>,
    builders: Vec<String>,
    site_at: Option<(i32, i32)>,
    farm: String,
}

impl Player {
    fn send(&mut self, world: &mut WorldState, resident: &str, order: Value) -> bool {
        let mut o = json!({ "residentId": resident });
        o.as_object_mut().unwrap().extend(order.as_object().unwrap().clone());
        let reply =
            self.orders.receive(world, &OrderSender::player(1, "Player 1"), &json!("q"), &o);
        self.orders.apply_all(world);
        if let OrderReply::Rejected { reason, .. } = &reply {
            if std::env::var("FOOD_USE_TRACE").is_ok() {
                eprintln!("refused {resident} {order}: {reason}");
            }
        }
        matches!(reply, OrderReply::Ack { .. })
    }

    /// A task bound to its building's tile, as a realm order sends it: those elsewhere walk there
    /// first, and get the task once they stand on it, at a later look.
    fn go(&mut self, world: &mut WorldState, resident: &str, order: Value) -> bool {
        let target = order.get("academyId").or(order.get("workplaceId")).and_then(Value::as_str);
        let Some(b) = target.and_then(|id| world.buildings.iter().find(|b| b.id == id)) else {
            return false;
        };
        let (x, y) = (b.x, b.y);
        let Some(r) = world.residents.iter().find(|r| r.id == resident) else { return false };
        if r.x.round() == x && r.y.round() == y {
            return self.send(world, resident, order);
        }
        self.send(world, resident, json!({ "kind": "walkTo", "x": x, "y": y }))
    }

    fn academy(&self, world: &WorldState) -> Option<(String, bool)> {
        world
            .buildings
            .iter()
            .find(|b| {
                b.kind == BuildingKind::Academy && Some((b.x as i32, b.y as i32)) == self.site_at
            })
            .map(|b| (b.id.clone(), b.site.is_none()))
    }

    /// The topic to research now: the first of `TOPICS` not known, then Building methods.
    fn topic(world: &WorldState, realm: &str) -> Topic {
        TOPICS.into_iter().find(|&t| !knows(world, realm, t)).unwrap_or(Topic::BuildingMethods)
    }

    /// A game hour of the Player's attention.
    fn look(&mut self, world: &mut WorldState, terrain: &TerrainMap, realm: &str) {
        let adults: Vec<(String, bool, bool)> = world
            .residents
            .iter()
            .filter(|r| r.city_id.as_deref() == Some(&self.city))
            .filter(|r| can_work(r.born_at, world.tick as f64) && r.carrying.is_none())
            .map(|r| {
                let scholar = is_scholar(r);
                (r.id.clone(), r.script.is_none() && r.order.is_none(), scholar)
            })
            .collect();
        let gather =
            |good: &str| json!({ "kind": "task", "task": "gather", "params": { "good": good } });
        if self.gatherers.is_empty() {
            // At once four after the Leader lay out the Academy and build it, from the storage's
            // Wood and Stone; once it stands two of them gather Wood and Stone by hand for the
            // topics, the other two research.
            self.gatherers = adults.iter().skip(1).take(2).map(|a| a.0.clone()).collect();
            self.builders = adults.iter().skip(1).take(4).map(|a| a.0.clone()).collect();
            let farmer = world.residents.iter().find(|r| r.id == adults[0].0);
            let farm = farmer.and_then(|r| r.script.as_ref()?.memory.get("workplaceId")?.as_str());
            self.farm = farm.expect("the farm").to_string();
            let at = self.academy_tile(world, terrain).expect("room for an Academy");
            self.site_at = Some(at);
            for id in self.builders.clone() {
                assert!(self.send(world, &id, build_at(at)), "building an Academy");
            }
            return;
        }
        let idle: Vec<String> = adults.iter().filter(|a| a.1).map(|a| a.0.clone()).collect();
        let academy = self.academy(world);
        let stands = academy.as_ref().is_some_and(|a| a.1);
        // An alarm ends a task: whoever was given one goes back to it.
        for id in &idle {
            let order = match self.gatherers.iter().position(|g| g == id) {
                _ if !stands && self.builders.contains(id) => {
                    build_at(self.site_at.expect("its site"))
                }
                Some(0) => gather("wood"),
                Some(_) => gather("stone"),
                None => continue,
            };
            self.send(world, id, order);
        }
        let Some((academy_id, true)) = academy else { return };
        let topic = Self::topic(world, realm);
        let scholars: Vec<&String> = adults.iter().filter(|a| a.2).map(|a| &a.0).collect();
        let on_topic = world
            .buildings
            .iter()
            .find(|b| b.id == academy_id)
            .is_some_and(|b| b.topic == Some(topic));
        let research = json!({ "kind": "task", "task": "research", "academyId": academy_id, "topic": topic.name() });
        if !on_topic {
            for id in scholars.iter().map(|s| s.to_string()).collect::<Vec<_>>() {
                self.send(world, &id, research.clone());
            }
        }
        // Once a game day the Player weighs Food against research: with more than
        // `FOOD_HIGH_DAYS` of eating in its storages a farmer becomes a scholar, with less than
        // `FOOD_LOW_DAYS` a scholar goes back to the farm.
        if world.tick.is_multiple_of(TICKS_PER_GAME_DAY as u64) {
            let people =
                world.residents.iter().filter(|r| r.city_id.as_deref() == Some(&self.city)).count();
            let days = held_by(world, &self.city, Good::Food) / (people as f64 * FOOD_PER_DAY);
            let farmers: Vec<String> = world
                .residents
                .iter()
                .filter(|r| r.city_id.as_deref() == Some(&self.city))
                .filter(|r| {
                    r.script.as_ref().is_some_and(|s| {
                        s.memory.get("workplaceId").and_then(Value::as_str) == Some(&self.farm)
                    })
                })
                .map(|r| r.id.clone())
                .collect();
            if days > FOOD_HIGH_DAYS
                && scholars.len() < ACADEMY_MAX_SCHOLARS as usize
                && farmers.len() > 2
            {
                self.go(world, &farmers[0], research.clone());
                return;
            }
            if days < FOOD_LOW_DAYS {
                if let Some(id) = scholars.first() {
                    let farm = json!({ "kind": "task", "task": "work", "workplaceId": self.farm });
                    self.go(world, &id.to_string(), farm);
                    return;
                }
            }
        }
        let mut room = ACADEMY_MAX_SCHOLARS as usize - scholars.len().min(6);
        for (id, _, _) in adults.iter().filter(|a| a.1) {
            if self.gatherers[..2].contains(id) {
                continue;
            }
            if room > 0 && self.go(world, id, research.clone()) {
                room -= 1;
                continue;
            }
            // No room left at the Academy: they farm.
            let farm = json!({ "kind": "task", "task": "work", "workplaceId": self.farm });
            self.go(world, id, farm);
        }
    }

    /// A free tile for the Academy, nearest the town hall.
    fn academy_tile(&self, world: &WorldState, terrain: &TerrainMap) -> Option<(i32, i32)> {
        let city = world.cities.iter().find(|c| c.id == self.city)?;
        let hall = world.buildings.iter().find(|b| b.id == city.town_hall_id)?;
        let builder = world.residents.iter().find(|r| r.id == self.gatherers[0])?;
        let (hx, hy) = (hall.x as i32, hall.y as i32);
        (1..20).find_map(|ring: i32| {
            (-ring..=ring)
                .flat_map(|dx| (-ring..=ring).map(move |dy| (dx, dy)))
                .filter(|(dx, dy)| dx.abs().max(dy.abs()) == ring)
                .map(|(dx, dy)| (hx + dx, hy + dy))
                .find(|&at| {
                    build_at_problem_of(
                        world,
                        builder,
                        Some(BuildingKind::Academy),
                        None,
                        at,
                        Some(terrain),
                    )
                    .is_none()
                })
        })
    }
}

/// Whether they research at an Academy: their task, started directly, keeps it in its memory.
fn is_scholar(r: &csp_shared::world::Resident) -> bool {
    r.script.as_ref().is_some_and(|s| s.memory.contains_key("academyId"))
}

/// The order to build an Academy at `at`, or to join its site there.
fn build_at(at: (i32, i32)) -> Value {
    json!({ "kind": "task", "task": "build", "building": "academy", "at": { "x": at.0, "y": at.1 } })
}

/// What the Player's grown residents do: (adults, idle, researching, -1: no mine).
fn player_counts(world: &WorldState, city: &str) -> Counts {
    let adults: Vec<_> = world
        .residents
        .iter()
        .filter(|r| r.city_id.as_deref() == Some(city))
        .filter(|r| can_work(r.born_at, world.tick as f64) && r.carrying.is_none())
        .collect();
    if std::env::var("FOOD_USE_TRACE").is_ok()
        && world.tick.is_multiple_of(2 * csp_shared::time::TICKS_PER_GAME_DAY as u64)
    {
        let tasks: Vec<String> = adults
            .iter()
            .map(|r| {
                let t = r.script.as_ref().map_or("-".to_string(), |s| format!("{:?}", s.task));
                let log = r
                    .script_log
                    .as_ref()
                    .and_then(|l| l.last())
                    .map(|l| format!("{l:?}"))
                    .unwrap_or_default();
                format!(
                    "{t}{}[{}]",
                    if r.order.is_some() { "+o" } else { "" },
                    log.chars().take(80).collect::<String>()
                )
            })
            .collect();
        let academy = world
            .buildings
            .iter()
            .find(|b| b.kind == BuildingKind::Academy && b.city_id.as_deref() == Some(city));
        eprintln!(
            "day {:.0}: Food {:.0} Wood {:.0} Stone {:.0}; academy {:?}; {tasks:?}",
            world.tick as f64 / csp_shared::time::TICKS_PER_GAME_DAY,
            held_by(world, city, Good::Food),
            held_by(world, city, Good::Wood),
            held_by(world, city, Good::Stone),
            academy.map(|a| (a.site.is_some(), a.topic)),
        );
    }
    let idle = adults.iter().filter(|r| r.script.is_none() && r.order.is_none()).count();
    let research = adults.iter().filter(|r| is_scholar(r)).count();
    (adults.len() as f64, idle as f64, research as f64, -1.0)
}

#[test]
#[ignore = "about 3 min alone; T135.12's numbers, --nocapture"]
fn where_a_researching_players_food_goes_in_a_season() {
    let terrain = generate_terrain(2, 1024);
    let mut world = generate_world(&terrain, 2);
    let r = found_starting_city(&mut world, &terrain, 1, None);
    let realm = world.realms[r].id.clone();
    let city = world
        .cities
        .iter()
        .find(|c| c.realm_id.as_deref() == Some(&realm))
        .expect("a city")
        .id
        .clone();
    let mut players = Players::new(&terrain, &[1]);
    let mut player = Player {
        orders: OrderQueue::new(players.scripts.kinds.clone(), Some(Arc::new(terrain.clone()))),
        city: city.clone(),
        gatherers: Vec::new(),
        builders: Vec::new(),
        site_at: None,
        farm: String::new(),
    };
    let mut run = runner(&world, &terrain);
    let mut step = |w: &mut WorldState, t: &TerrainMap| {
        if w.tick.is_multiple_of(15) {
            player.look(w, t, &realm);
        }
        players.step(w, &mut run.scratch);
        run.step(w, t);
    };
    let b = keep_books(
        &mut world,
        &terrain,
        &city,
        &realm.clone(),
        days_to_run(),
        &mut step,
        &player_counts,
    );
    eprint!("{}", b.report("Player's starting city"));
}
