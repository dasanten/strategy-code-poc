//! Research (`docs/context/research.md`): what realms know and how far they have come, and the
//! Academies' topics.

use csp_shared::terrain::TerrainMap;
use csp_shared::world::{BuildingKind, WorldState};

use super::shared::Out;
use super::{invariant, violation, Invariant};
use crate::queries::names::held;
use crate::research::books::{book_cost, books_held};
use crate::research::{goods_due, level_cost, level_of};

pub(super) const INVARIANTS: &[Invariant] = &[
    invariant("research-progress-sound", research_progress_sound),
    invariant("topics-only-at-academies", topics_only_at_academies),
    invariant("books-only-written", books_only_written),
];

/// Progress never passes the cost of its level; an unlocking topic the realm knows has no progress
/// left over; and the goods used up on a level are, of each, the whole units its share of the work
/// put in has reached (goods used equal progress made). A Book at the Academy makes the level cost
/// less (`book_cost`), and it may come or go, so the goods used lie between what the work has
/// reached at either cost.
pub fn research_progress_sound(world: &WorldState, _: &TerrainMap) -> Out {
    let name = "research-progress-sound";
    let mut out = Vec::new();
    for (knower, research) in &world.research {
        for (&topic, p) in &research.progress {
            let level = level_of(world, knower, topic) + 1;
            let (total, goods) = level_cost(topic, level);
            let mut problems = Vec::new();
            if !(p.work >= 0.0 && p.work < total) {
                problems.push(format!("has {} work of {total}", p.work));
            }
            // An unlocking topic is researched once; an improvement topic's next level goes on.
            if level > 1 && !topic.spec().improvement() {
                problems.push("is known already".to_string());
            }
            let (book_total, book_goods) = book_cost(topic, level);
            for (&g, &n) in &goods {
                let full = goods_due(n, p.work, total);
                let with_book = goods_due(held(&book_goods, g), p.work, book_total);
                let used = held(&p.used, g);
                if used < full.min(with_book) || used > full.max(with_book) {
                    let want = format!("{} to {}", full.min(with_book), full.max(with_book));
                    problems.push(format!("used {used} {g:?}, its work takes {want}"));
                }
            }
            if p.used.keys().any(|g| !goods.contains_key(g)) {
                problems.push("used a good it takes none of".to_string());
            }
            for problem in problems {
                out.push(violation(
                    name,
                    format!("{knower}'s progress on {} {problem}", topic.name()),
                    &[knower],
                ));
            }
        }
    }
    out
}

/// Only an Academy has a topic (`docs/context/research.md`: One topic per Academy).
pub fn topics_only_at_academies(world: &WorldState, _: &TerrainMap) -> Out {
    let name = "topics-only-at-academies";
    // all: every building's topic.
    world
        .buildings
        .iter()
        .filter(|b| b.topic.is_some() && b.kind != BuildingKind::Academy)
        .map(|b| violation(name, format!("the {} {} has a topic", b.kind.name(), b.id), &[&b.id]))
        .collect()
}

/// Books are only made by finishing a topic and never change their topic or level
/// (`docs/context/research.md`: Book): the world never holds more Books of a title than were
/// written (`books_written`), and every title written is a Book.
pub fn books_only_written(world: &WorldState, _: &TerrainMap) -> Out {
    let name = "books-only-written";
    let mut out: Out = world
        .books_written
        .keys()
        .filter(|g| g.book().is_none())
        .map(|g| violation(name, format!("{} is counted as a written Book", g.key()), &[]))
        .collect();
    for (g, n) in books_held(world) {
        let written = world.books_written.get(&g).copied().unwrap_or(0);
        if n > f64::from(written) + 1e-9 {
            out.push(violation(
                name,
                format!("the world holds {n} of {}, of which {written} were written", g.key()),
                &[],
            ));
        }
    }
    out
}
