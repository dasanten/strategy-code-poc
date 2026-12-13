//! Watching a city over the socket (`CONTEXT.md`: Watching), and what a Player is sent of one that
//! rests.

use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{
    BuildingCount, CityCount, CityRest, Good, MeasuredDay, Resting, Stock, Tile,
};

use super::*;

/// Puts cities on the map: the Player's "home" and the stranger r2's "near" in sight of a1 (10, 10),
/// and r2's "far" out of it.
async fn with_cities(s: &Server) {
    s.world(|w| {
        for (id, realm, x) in [("home", "r1", 20.0), ("near", "r2", 40.0), ("far", "r2", 74.0)] {
            let hall = format!("{id}-hall");
            w.cities.push(
                serde_json::from_value(json!({
                    "id": id, "name": id, "realmId": realm, "townHallId": hall,
                }))
                .unwrap(),
            );
            w.buildings.push(
                serde_json::from_value(json!({
                    "id": hall, "kind": "townHall", "cityId": id, "x": x, "y": x,
                }))
                .unwrap(),
            );
        }
    })
    .await;
}

async fn watch(c: &mut Client, city_id: Value) -> Value {
    c.send(json!({ "type": "watchCity", "cityId": city_id })).await;
    c.next("watching").await
}

#[tokio::test(flavor = "multi_thread")]
async fn watches_a_city_of_the_players_or_in_their_sight_one_at_a_time_and_refuses_any_other() {
    let s = start(StartOptions::default()).await;
    with_cities(&s).await;
    let mut c = connect(&s).await;
    c.next("welcome").await;
    let watched = || s.realtime.watched_cities().into_iter().collect::<Vec<_>>();
    assert_eq!(watch(&mut c, json!("home")).await, json!({ "type": "watching", "cityId": "home" }));
    assert_eq!(watched(), ["home"]);
    assert_eq!(watch(&mut c, json!("near")).await["cityId"], "near");
    assert_eq!(watched(), ["near"]);
    // A city out of sight, like one there is none of: refused, and the Player watches none.
    for city in ["far", "nowhere"] {
        let refused = watch(&mut c, json!(city)).await;
        assert_eq!((&refused["cityId"], &refused["ended"]), (&Value::Null, &json!(city)));
        assert_eq!(refused["reason"], csp_sim::queries::reach::NOT_IN_SIGHT);
        assert!(watched().is_empty());
    }
    watch(&mut c, json!("home")).await;
    assert_eq!(watch(&mut c, Value::Null).await, json!({ "type": "watching", "cityId": null }));
    assert!(watched().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn watching_ends_when_the_city_leaves_sight_and_stays_on_the_players_own() {
    let s = start(StartOptions::default()).await;
    with_cities(&s).await;
    let mut c = connect(&s).await;
    c.next("welcome").await;
    watch(&mut c, json!("near")).await;
    s.tick().await;
    c.next("tick").await;
    let watched = s.game.run(|g, _| g.scratch.watched.clone()).await.unwrap();
    assert_eq!(watched.into_iter().collect::<Vec<_>>(), ["near"], "the tick knows what is watched");

    let away = |w: &mut WorldState| {
        for r in &mut w.residents {
            (r.x, r.y) = (100.0, 5.0);
        }
    };
    s.world(away).await;
    s.broadcast().await;
    assert_eq!(
        c.next("watching").await,
        json!({
            "type": "watching", "cityId": null, "ended": "near",
            "reason": csp_sim::queries::reach::NOT_IN_SIGHT,
        })
    );
    assert!(s.realtime.watched_cities().is_empty());

    watch(&mut c, json!("home")).await;
    s.broadcast().await;
    assert_eq!(s.realtime.watched_cities().len(), 1, "their own, seen or not");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_player_watches_one_city_whatever_tab_asked_last_and_none_once_gone() {
    let s = start(StartOptions::default()).await;
    with_cities(&s).await;
    let mut a = connect(&s).await;
    a.next("welcome").await;
    let mut b = connect(&s).await;
    b.next("welcome").await;
    watch(&mut a, json!("home")).await;
    watch(&mut b, json!("home")).await;
    assert!(a.quiet().await, "two tabs in the same city");
    watch(&mut b, json!("near")).await;
    let told = a.next("watching").await;
    assert_eq!((&told["cityId"], &told["ended"]), (&Value::Null, &json!("home")));
    assert!(told["reason"].as_str().is_some_and(|r| r.contains("another tab")), "{told}");
    assert_eq!(s.realtime.watched_cities().into_iter().collect::<Vec<_>>(), ["near"]);

    b.socket.close(None).await.unwrap();
    for _ in 0..40 {
        if s.realtime.watched_cities().is_empty() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("still watched after the socket closed");
}

/// The Player is sent what a resting city holds as its days are added; entering it wakes it within
/// a tick, and once they are gone it rests again (`CONTEXT.md`: Watching, Resting city).
#[tokio::test(flavor = "multi_thread")]
async fn a_resting_city_shows_its_days_and_is_awake_while_its_player_watches_it() {
    let s = start(StartOptions::default()).await;
    with_cities(&s).await;
    s.world(|w| {
        for r in &mut w.residents {
            (r.x, r.y) = (84.0, 84.0);
        }
        // The Player's one at home there sees it; the others are too far off to wake it.
        let at_home = w.residents.iter_mut().find(|r| r.owner.as_deref() == Some("r1")).unwrap();
        (at_home.x, at_home.y, at_home.city_id) = (20.0, 20.0, Some("home".into()));
        let stood = [(at_home.id.clone(), Tile { x: 20.0, y: 20.0 })].into_iter().collect();
        // Its first day is over in this tick.
        let since = w.tick;
        w.tick += TICKS_PER_GAME_DAY as u64;
        let mut day = MeasuredDay {
            jobs: Default::default(),
            until: 0,
            from: 0,
            to: 0,
            adds: CityCount::default(),
            least: Default::default(),
            food_peak: 0.0,
            loads: Vec::new(),
            standing: 1,
            sites: 0,
            stood,
        };
        let adds = BuildingCount { stock: Stock::from([(Good::Wood, 6.0)]), ..Default::default() };
        day.adds.buildings.insert("home-hall".into(), adds);
        let rest = Resting {
            since,
            days: 0,
            until: u64::MAX,
            day,
            buildings: vec!["home-hall".into()],
            piles: vec![],
            horses: vec![],
            carriages: vec![],
        };
        w.city_rests.insert("home".into(), CityRest::Resting(rest));
        w.rest_changes += 1;
        let hall = w.buildings.iter_mut().find(|b| b.id == "home-hall").unwrap();
        hall.stock = Some(Stock::from([(Good::Wood, 10.0)]));
    })
    .await;
    let rests = || s.world(|w| matches!(w.city_rests.get("home"), Some(CityRest::Resting(_))));
    let mut c = connect(&s).await;
    let wood = |entities: &Value| {
        let hall = entities.as_array().unwrap().iter().find(|e| e["id"] == "home-hall");
        hall.map(|b| b["stock"]["wood"].clone())
    };
    assert_eq!(wood(&c.next("welcome").await["entities"]), Some(json!(10.0)));
    // The day is added last in a tick, after what is in sight was worked out: the next one says so.
    s.tick().await;
    s.tick().await;
    let said = [c.next("tick").await, c.next("tick").await];
    assert_eq!(said.iter().find_map(|m| wood(&m["changed"])), Some(json!(16.0)));
    assert!(rests().await, "a day added wakes nobody");

    watch(&mut c, json!("home")).await;
    s.tick().await;
    assert!(!rests().await, "awake within a tick");
    s.tick().await;
    assert!(!rests().await, "and while it is watched");

    c.socket.close(None).await.unwrap();
    for _ in 0..40 {
        s.tick().await;
        if rests().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("awake with its Player offline");
}
