//! Books (`docs/context/research.md`: Book, ADR 0050: Consequences): the good the scholars write
//! when they finish a topic or a level of one. A Book is `Good::Book`, its topic and level part of
//! the good itself, so it lies in piles and storages, is carried, loaded, looted and stolen as any
//! good, by its title.
//!
//! A Book is only written here, and the world counts each one written (`books_written`): the
//! `books-only-written` invariant checks the world never holds more of a title than were written,
//! so no Book appears another way or changes its topic or level.

use csp_shared::balance::MAP_SIZE;
use csp_shared::world::{BookOf, Good, Stock, Topic, WorldState};
use indexmap::IndexMap;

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
