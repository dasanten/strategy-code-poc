//! Books (`docs/context/research.md`: Book, ADR 0050: Consequences): the good the scholars write
//! when they finish a topic or a level of one. A Book is `Good::Book`, its topic and level part of
//! the good itself, so it lies in piles and storages, is carried, loaded, looted and stolen as any
//! good, by its title.
//!
//! A Book is only written here, and the world counts each one written (`books_written`): the
//! `books-only-written` invariant checks the world never holds more of a title than were written,
//! so no Book appears another way or changes its topic or level.

use csp_shared::balance::{BOOK_COST_SHARE, MAP_SIZE};
use csp_shared::world::{BookOf, Building, BuildingKind, Good, Stock, Topic, WorldState};
use indexmap::IndexMap;

use super::{
    academy_holder, is_academy, knower_of_building, knower_of_resident, knows, level_cost,
    next_level, scholars_of,
};
use crate::queries::building::building_pile_index;
use crate::queries::offers::free_stock;
use crate::survival::drop_goods;
use crate::world_index::building_index;

/// The Book of `topic` at `level` (1 for an unlocking topic).
pub fn book(topic: Topic, level: u32) -> Good {
    Good::Book(BookOf { topic, level })
}

/// The scholars at the Academy `academy_id` finished `topic` at `level`: they write one Book of
/// it, left on the Academy's pile for one of them to carry to the storage as other output is. An
/// Academy that is gone by now leaves no Book.
pub fn write_book(world: &mut WorldState, topic: Topic, level: u32, academy_id: &str) {
    let Some(b) = building_index(world, academy_id) else { return };
    let (x, y) = (world.buildings[b].x, world.buildings[b].y);
    let written = book(topic, level);
    if drop_goods(world, x, y, &Stock::from([(written, 1.0)]), MAP_SIZE).is_some() {
        *world.books_written.entry(written).or_insert(0) += 1;
    }
}

/// Every Book the world holds, by title, in the piles, the buildings' stocks and sites, the
/// carriages, the vessels and what residents carry.
pub fn books_held(world: &WorldState) -> IndexMap<Good, f64> {
    let mut out: IndexMap<Good, f64> = IndexMap::new();
    let mut add = |stock: &Stock| {
        for (&g, &n) in stock {
            if g.book().is_some() && n > 0.0 {
                *out.entry(g).or_insert(0.0) += n;
            }
        }
    };
    // all: every place a good is kept.
    for p in &world.piles {
        add(&p.goods);
    }
    for b in &world.buildings {
        if let Some(s) = &b.stock {
            add(s);
        }
        if let Some(site) = &b.site {
            add(&site.delivered);
        }
    }
    for c in &world.carriages {
        add(&c.load);
    }
    for v in &world.vessels {
        add(&v.load);
    }
    // all: a Book in the hands of someone resting is in the world too.
    for r in &world.residents {
        add(&r.carried);
    }
    out
}

/// A Book of every unlocking topic, level 1: those the Trade Organization sells, as it knows them
/// all (`docs/context/research.md`: The Trade Organization), and its warehouses keep.
pub fn unlocking_books() -> impl Iterator<Item = Good> {
    Topic::ALL.iter().filter(|t| !t.spec().improvement()).map(|&t| book(t, 1))
}

/// The Books at an Academy, by title: on its pile and in its scholars' hands, as the goods it uses
/// are (`held_at`).
pub fn books_at(world: &WorldState, academy: &Building) -> Vec<Good> {
    let mut out: Vec<Good> = Vec::new();
    let mut add = |stock: &Stock| {
        out.extend(stock.iter().filter(|(g, n)| g.book().is_some() && **n > 0.0).map(|(g, _)| *g));
    };
    if let Some(p) = building_pile_index(world, academy) {
        add(&world.piles[p].goods);
    }
    for r in scholars_of(world, academy) {
        add(&r.carried);
    }
    out.sort();
    out.dedup();
    out
}

/// Whether a Book helps with `level` of `topic` (`docs/context/research.md`: Book): one of that
/// topic, of that level or a later one, as a Book of an improvement level helps with every level
/// up to its own.
pub fn helps(good: Good, topic: Topic, level: u32) -> bool {
    good.book().is_some_and(|b| b.topic == topic && b.level >= level)
}

/// The Book at the Academy that makes `level` of `topic` cost `BOOK_COST_SHARE` of it, the lowest
/// level of those that do; None without one.
pub fn helping_book(
    world: &WorldState,
    academy: &Building,
    topic: Topic,
    level: u32,
) -> Option<Good> {
    books_at(world, academy).into_iter().find(|&g| helps(g, topic, level))
}

/// What `level` of `topic` costs with a Book of it: `BOOK_COST_SHARE` of its work, and of each good
/// in whole units.
pub fn book_cost(topic: Topic, level: u32) -> (f64, Stock) {
    let (work, goods) = level_cost(topic, level);
    let goods = goods.into_iter().map(|(g, n)| (g, (n * BOOK_COST_SHARE - 1e-9).ceil())).collect();
    (work * BOOK_COST_SHARE, goods)
}

/// What `level` of `topic` costs at the Academy (`docs/context/research.md`: Book): with a Book
/// that helps there [`book_cost`], else [`level_cost`]. Progress already made counts either way.
pub fn cost_at(world: &WorldState, academy: &Building, topic: Topic, level: u32) -> (f64, Stock) {
    if helping_book(world, academy, topic, level).is_some() {
        book_cost(topic, level)
    } else {
        level_cost(topic, level)
    }
}

/// What `knower`'s next level of `topic` costs where it is researched: at the Academy of theirs on
/// it (one at most: One topic per Academy), else in full.
pub fn topic_cost(world: &WorldState, knower: &str, topic: Topic) -> (f64, Stock) {
    let level = next_level(world, knower, topic);
    // all: the realm's Academy on the topic, resting or not.
    let academy = world.buildings.iter().find(|b| {
        is_academy(b)
            && b.topic == Some(topic)
            && academy_holder(world, b).as_deref() == Some(knower)
    });
    match academy {
        Some(a) => cost_at(world, a, topic, level),
        None => level_cost(topic, level),
    }
}

/// A Book at the Academy that helps nothing yet, as the realm doesn't know what its topic needs
/// (`docs/context/research.md`: Topic tree): the first such, by title.
pub fn waiting_book(world: &WorldState, knower: &str, academy: &Building) -> Option<Good> {
    books_at(world, academy).into_iter().find(|g| {
        g.book().is_some_and(|b| {
            b.topic.spec().needs.iter().any(|&n| !knows(world, knower, n))
                && b.level >= next_level(world, knower, b.topic)
        })
    })
}

/// The Book a scholar fetches for their Academy (`docs/context/research.md`: Book): with none there
/// that helps with the level it researches, the lowest that helps of those in `knower`'s storages
/// and not set aside for an offer; None with one there already, or none in a storage.
pub fn book_to_fetch(
    world: &WorldState,
    knower: &str,
    academy: &Building,
    topic: Topic,
    level: u32,
) -> Option<Good> {
    if helping_book(world, academy, topic, level).is_some() {
        return None;
    }
    // all: the realm's storages, resting or not.
    let mut found: Vec<Good> = world
        .buildings
        .iter()
        .filter(|b| b.kind == BuildingKind::Storage && b.site.is_none())
        .filter(|b| b.stock.as_ref().is_some_and(|s| s.keys().any(|&g| helps(g, topic, level))))
        .filter(|b| knower_of_building(world, b).as_deref() == Some(knower))
        .flat_map(|b| free_stock(world, &b.id, b.stock.as_ref()))
        .filter(|&(g, n)| helps(g, topic, level) && n >= 1.0)
        .map(|(g, _)| g)
        .collect();
    found.sort();
    found.into_iter().next()
}

/// Whether any Book is among the goods: asked before whose they are, as the research card goes
/// through every building and resident each tick.
fn has_book(stock: &Stock) -> bool {
    stock.keys().any(|g| g.book().is_some())
}

/// The Books `knower` holds, by topic, the highest level of each: in their storages, on their
/// Academies' piles and in their residents' hands (`ResearchCard::books`).
pub fn books_of(world: &WorldState, knower: &str) -> IndexMap<Topic, u32> {
    let mut out: IndexMap<Topic, u32> = IndexMap::new();
    let mut add = |stock: &Stock| {
        for b in stock.iter().filter(|(_, n)| **n > 0.0).filter_map(|(g, _)| g.book()) {
            let at = out.entry(b.topic).or_insert(0);
            *at = (*at).max(b.level);
        }
    };
    // all: the realm's storages and Academies, resting or not.
    for b in &world.buildings {
        if is_academy(b) {
            let pile = building_pile_index(world, b);
            if let Some(p) = pile.filter(|_| academy_holder(world, b).as_deref() == Some(knower)) {
                add(&world.piles[p].goods);
            }
        } else if let Some(s) = b.stock.as_ref().filter(|s| has_book(s)) {
            if knower_of_building(world, b).as_deref() == Some(knower) {
                add(s);
            }
        }
    }
    // all: the realm's residents, resting or not.
    for r in &world.residents {
        if has_book(&r.carried) && knower_of_resident(r).as_deref() == Some(knower) {
            add(&r.carried);
        }
    }
    out.sort_keys();
    out
}
