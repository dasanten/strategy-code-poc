//! What a Player is told of their realm's research (`docs/context/research.md`: Academy): what it
//! knows, how far it has come and each Academy's card, for the client (`ResearchCard`).

use csp_shared::protocol::{AcademyCard, ResearchCard};
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::{Building, Good, WorldState};

use super::books::{books_of, cost_at, helping_book, topic_cost, waiting_book};
use super::{
    academy_holder, goods_for, held_at, is_academy, next_level, research_work, scholars_of,
    topic_problem,
};
use crate::world_index::buildings_of_kinds;

/// The research card of `knower` (a realm's id, or an NPC city's).
pub fn research_card(world: &WorldState, knower: &str) -> ResearchCard {
    let mut card = ResearchCard::default();
    if let Some(research) = world.research.get(knower) {
        card.known = research.known.clone();
        for (&topic, p) in &research.progress {
            let (total, _) = topic_cost(world, knower, topic);
            card.progress.insert(topic, round_to((p.work / total).min(1.0), 1000.0));
        }
    }
    card.books = books_of(world, knower);
    for (_, b) in buildings_of_kinds(world, &[csp_shared::world::BuildingKind::Academy]) {
        if is_academy(b) && academy_holder(world, b).as_deref() == Some(knower) {
            card.academies.insert(b.id.clone(), academy_card(world, knower, b));
        }
    }
    card
}

/// An Academy's card (`AcademyCard`).
pub fn academy_card(world: &WorldState, knower: &str, academy: &Building) -> AcademyCard {
    let scholars = scholars_of(world, academy);
    let topic = academy.topic.filter(|&t| topic_problem(world, knower, t).is_none());
    let mut card = AcademyCard {
        topic,
        scholars: scholars.len() as u32,
        days_left: None,
        lacking: Vec::new(),
        book: None,
        waiting_book: waiting_book(world, knower, academy),
    };
    let Some(topic) = topic else { return card };
    let level = next_level(world, knower, topic);
    let progress = world
        .research
        .get(knower)
        .and_then(|r| r.progress.get(&topic))
        .cloned()
        .unwrap_or_default();
    let tick = world.tick as f64;
    let pace: f64 = scholars.iter().map(|r| research_work(r, tick)).sum();
    card.book = helping_book(world, academy, topic, level);
    let (total, _) = cost_at(world, academy, topic, level);
    let work = pace.min(total - progress.work).max(0.0);
    card.lacking = lacking(world, academy, topic, level, &progress, work);
    if pace > 0.0 {
        let days = (total - progress.work).max(0.0) / pace / TICKS_PER_GAME_DAY;
        card.days_left = Some(round_to(days, 10.0));
    }
    card
}

/// The goods the Academy's topic still uses that it lacks for `work` more of it (its scholars'
/// work of a tick), on its pile and in its scholars' hands, or has none of at all: what stops its
/// research (`docs/context/research.md`: Fetching for an Academy).
pub fn lacking(
    world: &WorldState,
    academy: &Building,
    topic: csp_shared::world::Topic,
    level: u32,
    progress: &csp_shared::world::TopicProgress,
    work: f64,
) -> Vec<Good> {
    let cost = cost_at(world, academy, topic, level);
    let need = goods_for(&cost, progress, work);
    let left = goods_for(&cost, progress, cost.0);
    left.keys()
        .copied()
        .filter(|&g| {
            let has = held_at(world, academy, g);
            has <= 1e-9 || has + 1e-9 < need.get(&g).copied().unwrap_or(0.0)
        })
        .collect()
}

fn round_to(x: f64, per: f64) -> f64 {
    (x * per).round() / per
}
