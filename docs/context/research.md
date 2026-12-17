# Research

Settled with Daniel on 2026-12-16 (Epic 135). Research gives a realm targets to work towards, takes
people off the farms and uses up what they make too much of. It ships with a reset of the world.

- **Topic:** one thing a realm can research. Finished, it lets the realm build or make something it
  couldn't before, or makes something it does better. What a topic needs and gives is the same for
  everyone.
- **Starting set:** what every realm can build and do without research: town hall, house, storage,
  farm, lumber camp, quarry, wooden wall and gate, road, stable, carriage, gathering by hand and the
  Academy. Everything else needs its topic first: mines and smelting, the smithy and its
  gear, Steel, the mint, stone walls, towers, bows, siege machines, training grounds, havens, boats
  and ships.
- **Academy:** a building where scholars research. Like a workplace it has no owner.
- **Scholar:** a grown resident researching at an Academy. They make no goods meanwhile.
- **Cost of a topic:** scholars' time and goods, used up as a smelter uses ore: they have to be
  carried to the Academy. Every topic takes Food, as scholars eat better than others, and
  goods that fit it (Wood and Stone for Towers, Iron and Coal for Steel).
- **Knowing a topic:** a finished topic is known by the whole realm, in each of its cities, for good.
  Nothing that happens to a building, a city or a Book takes it away. An heir keeps it; a realm new
  after a Leader death with no heir has the starting set only.
- **Book:** a good the scholars write when they finish a topic, about that topic. It lies in a
  storage or a pile and is carried, traded and stolen like any good. A realm that brings a Book of a
  topic it doesn't know to its Academy learns the topic for a fraction of its cost.
- **Unlocking topic:** a topic that lets a realm build or make something new. Researched once. More
  Food per farmer is a topic or two of this kind too, never endless, as it feeds the surplus research
  is there to use up.
- **Improvement topic:** a topic with **levels** that never run out (stronger walls, faster building,
  better mines). Each level costs clearly more than the one before and gives a smaller gain.
  A Book of one is about the level it was written for.
- **Topic tree:** a topic can need other topics known first (Steel needs smelting).
- **Whose knowledge counts** (T135.5): that of the realm whose residents do the work (a farmer's
  Food, a builder's work, what a resident learns) or that holds the thing (a wall, gate or tower; a
  carriage). An NPC city counts as a realm of its own. Crop rotation and Iron ploughs are one step
  each, the improvements' levels add up; the cards and estimates show the numbers with it in.
- **NPC cities research** (Daniel, 2026-12-16) by the same rules as a Player's realm: each is a realm
  of its own here, builds an Academy, puts scholars in it, pays in carried goods, writes
  Books and learns from Books it gets. It only builds and makes what it knows. Its planner picks the
  topic: first what it needs for a good it is short of, then what suits its temperament and stance,
  then improvement levels. Scholars come from its spare hands, after Food and what is short.
  While its Food is above its reserve and it has a topic (Daniel, 2026-12-17), it keeps one scholar
  per five grown residents, up to the room in its Academy: past its spare hands, from its farmers
  beyond those that feed it, fewer when its farms can spare no more. They stop at once when
  its Food falls below its reserve.
  How (T135.9, `npc-cities.md`: NPC research): its Academy doesn't wait for its founding party's
  Wood and Stone while research is the way to a short good it can't make, and then one worker
  still researches when no spare hand is free (both confirmed by Daniel, 2026-12-17).
- **A daughter city** an NPC city founds knows what its mother city knew at the founding.
- **Starting from zero** (Daniel, 2026-12-16): in a new world every NPC city, whatever its size, knows
  the starting set only, as a new Player's realm does. So that they aren't
  defenceless until they know the smithy, each of its soldiers starts with an iron Spear equipped, as
  a starting city's residents do.
- **The Trade Organization** is the one exception: it knows every unlocking topic from the start, does
  no research and has no improvement levels. It sells Books of unlocking topics at high prices.
- **Use, not build** (Daniel, 2026-12-16): knowledge is needed to begin a building or to make a good,
  not to use what stands. A realm that gets a building it couldn't build (a city that joins it however
  it does, a workplace it takes over) works it, repairs it and makes there what it made before; it
  can't begin another until it knows the topic. A city that joins brings its Books, never its knowledge.
  Goods themselves need none: anyone may carry, trade, equip and use Steel or a bow they got.
  How (T135.10): a realm may begin a building of a kind it couldn't have begun only by joining a
  site begun already. "What it made before" is kept nowhere, so a workplace it took over makes what
  its own kind is built for (a smithy taken over without Smithing: Spears and Tools, not Swords), and
  any good whose topic the realm knows (confirmed by Daniel, 2026-12-17). Joining a site needs no topic; laying
  out a new one does. Its soldiers' Spears are given at world generation, to as many of its grown
  residents as its soldier target.
- **One topic per Academy** (Daniel, 2026-12-16): an Academy works on one topic at a time, with a
  most number of scholars (a balance number). A realm researches as many topics at once as it has
  Academies at work, but never one topic in two of them.
- **Progress** on a topic is the realm's and is kept: an Academy can switch to another topic and come
  back. Goods used up stay used up. Scholars at home are part of their city's home routine: a
  resting city's measured day counts their progress, and a level is finished in full play, about
  when it would have been (T135.4).
- **Scholarship:** the skill scholars use and learn, also taught at a training ground. With Intellect
  it sets the pace of research.
- **Fetching for an Academy:** when it lacks a good its topic uses, the research stops and one of its
  scholars fetches a load, as at a smelter (Fetching inputs).
- **Research tab:** a tab of the sidebar (Realm; Sidebar in `screen.md`): the whole topic tree, each
  topic known, being researched (where, how far), open or not open yet, and a topic's card: what it
  gives and needs, what its next level takes and how much of that the realm's storages hold, its
  level and next gain. From the card the Player sends scholars to one of the realm's Academies, on
  through the who-list (a realm order), which for Research puts the highest Intellect first (Who-list
  in `screen.md`); with no Academy it offers to build one. Only the Player's own research shows.
  The first-hour card leads a new Player to an Academy and a first topic, and the Research prompt
  reminds them of idle residents and an Academy without a topic (`screen.md`).

## Topics

What each costs is a balance number (`crates/csp-shared/src/balance/`); every topic takes Food.

| Unlocking topic | Needs                   | Gives                              | Takes besides Food |
| --------------- | ----------------------- | ---------------------------------- | ------------------ |
| Mining          |                         | mines (iron ore, gold ore, coal)   | Wood, Stone        |
| Smelting        | Mining                  | smelter, Iron                      | Stone, Iron ore    |
| Smithing        | Smelting                | smithy, Spear, Tools               | Wood, Iron         |
| Arms            | Smithing                | iron Sword, Shield, Armour         | Iron               |
| Steel           | Arms                    | Steel, steel Sword, Shield, Armour | Iron, Coal         |
| Minting         | Smelting                | mint, Coins                        | Gold ore           |
| Archery         | Smithing                | Bow, Arrows                        | Wood, Iron         |
| Crossbows       | Archery, Arms           | Crossbow                           | Wood, Iron         |
| Drill           |                         | training ground                    | Wood               |
| Masonry         |                         | stone walls and gates              | Stone              |
| Towers          | Masonry                 | towers, of wood or stone           | Wood, Stone        |
| Siege           | Smithing                | ram                                | Wood, Iron         |
| Catapults       | Siege, Masonry          | catapult                           | Wood, Stone, Iron  |
| Boats           |                         | haven, boat                        | Wood               |
| Ships           | Boats, Smithing         | ship                               | Wood, Iron         |
| Crop rotation   |                         | more Food per farmer               | Wood               |
| Iron ploughs    | Crop rotation, Smithing | more Food per farmer again         | Iron, Tools        |

| Improvement topic | Needs              | Each level gives                                | Takes besides Food |
| ----------------- | ------------------ | ----------------------------------------------- | ------------------ |
| Forestry          | Smithing *         | more Wood from a lumber camp                    | Wood, Tools        |
| Deep mining       | Mining, Smelting * | more from quarries and mines                    | Stone, Iron        |
| Building methods  |                    | faster building, tearing down and repairing     | Wood, Stone        |
| Fortification     | Masonry, Steel *   | stronger walls, gates and towers                | Stone, Steel       |
| Wagon making      | Smelting *         | carriages carry more                            | Wood, Iron         |
| Teaching          | Drill              | skills learned faster, by doing and by training | Coins              |

\* Confirmed by Daniel, 2026-12-17 (T135.2): the topic that makes a good it takes, so that no topic takes a good
only a later topic lets a realm make. Food, Wood, Stone and Coins every realm has without research.
