# Research gates what a realm can build

Status: decided (2026-12-16, with Daniel). Sets ADR 0006 aside once more, as ADR 0035 did. Rules in
`docs/context/research.md`; built in Epic 135 (Research).

## Context

Daniel, 2026-12-16: the game needs more targets, and Food grows without end because the people have
nothing to do. The numbers say the same: a farmer feeds four residents, up to ten with full skill
and Tools, a farm takes no materials and no node, and Food spoils at half a percent a day. Everything
can be built from the first day, so nothing is left to work towards.

## Decisions

- **Research uses up people and goods.** Scholars make nothing meanwhile, and every topic takes Food
  and other goods carried to the Academy. People alone would leave the Food piling up.
- **Everything beyond a small starting set needs its topic.** The world is generated again for it,
  without migration: nobody had really played since the last reset. ADR 0006 holds again afterwards.
- **Improvement topics have levels without end,** each dearer and smaller, so there is always a use
  for a surplus and an old realm doesn't become unbeatable. None gives more Food or better weapons.
- **The realm knows, a Book carries.** Knowledge is never lost; a Book is a good that can be traded
  and stolen and teaches a topic for a fraction of its cost.
- **NPC cities start from zero and research like Players' realms** (Daniel, over the recommendation
  that they know topics by their size). The Trade Organization knows every unlocking topic.
- **Use, not build:** what stands can be used by whoever holds it; beginning a new one needs the topic.
- **One topic per Academy,** so a bigger realm can research more at once.

## Alternatives

- **Only new things need research.** Nothing to gate for running cities, but few targets early on.
- **The Book is the knowledge.** Closest to "everything is physical", but one lost storage would stop
  a realm making Steel.
- **NPC cities know topics by size and never research.** Far less work in the planner, and Books to
  find from the first day.
- **Food that keeps longer** as an improvement: dropped, it makes the Food piles bigger.

## Consequences

- NPC cities have no smithy at first, so each of their soldiers starts with an iron Spear.
- The planner must reach iron by itself: a city short of a good it can't make yet researches the way
  to it first.
- The locks go in after NPC cities can research, or every city on the epic branch would stand still.
- A Book keeps its topic and level in the good itself (T135.6): `Good::Book { topic, level }`,
  named `book:<topic>:<level>` in saves, on the wire and in scripts. Every stock, pile, load, loot
  and theft carries Books by title without a table of its own. `Good::ALL` and the per-good tables
  list the plain goods only, as levels never run out: every Book shares one spec block, and the
  script view of goods lists them under `books`. A side table like the one Wear keeps was
  rejected: Wear may be dropped where goods move by count alone; a Book's title may not.
