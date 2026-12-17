# Play test 2026-12-17: the first hours of research, played by a script

On `epic/135-research` b7cc188e with T135.12's numbers (#1954). **Not in the browser:** this play
test was run headless, as the coordinator asked (no browser pane, no full fresh world). A Player
script sends the orders the game's UI sends (tasks started directly, `walkTo` first where a task is
bound to its building's tile, as a realm order does) to a starting city founded on a generated
world of 1024 tiles (seed 2), stepped with the Players' queues and default scripts as the server
steps them. It is `npc_slow::food_use::player::where_a_researching_players_food_goes_in_a_season`
(`--nocapture`; `FOOD_USE_TRACE=1` prints the city every two game days, `FOOD_USE_DAYS` shortens
it). The first two real hours are game days 1 to 20.

What the script does, as a Player bent on research would:

- At once: four residents after the Leader lay out an Academy next to the town hall and build it
  from the storage's Wood and Stone. The rest farm.
- Once it stands: two of the four gather Wood and Stone by hand; every other grown resident with
  nothing to do becomes a scholar, up to the Academy's room. Once a game day, with more than 30
  days of eating in its storages a farmer becomes a scholar, with less than 15 a scholar goes back
  to the farm.
- Topics: Mining, Crop rotation, Masonry, Drill, Boats, then Building methods level after level
  (the ones a starting city pays for with Wood, Stone and Food).

## The first two hours

| Game day (real time) | What happened                                                              |
| -------------------- | -------------------------------------------------------------------------- |
| 0 (0:00)             | Academy laid out beside the town hall, four builders on it                 |
| 2 (0:12)             | Academy finished; its scholars start on Mining                             |
| 4 (0:24)             | **Mining known** (the first topic)                                         |
| 11 (1:06)            | Crop rotation known                                                        |
| 2 to 20              | a traveller comes into the area about every 3 game days; the Alarm default |

On the way there, Mining came on day 20 (2 real hours) with the old numbers and a slower version of
the script (one builder), and on day 14 with four builders and an Academy of 40 Wood and 20 Stone.
Each time the scholars waited for Wood and Stone gathered by hand: the old Academy (50 Wood, 30
Stone) cost more than a starting city holds (40, 20), and Mining's goods came on top of it.

Over the season (105 game days) the city made 901 Food, ate 558 and researched 446: research used
up all of its surplus and more, and its Food went from 146 to 23 by the end, with the script
sending scholars back to the farm as it fell. It knew Masonry on day 35, Drill 41, Boats 48 and
Building methods on day 63.

## Seen

- **Fine:** a realm order's walk first: a task to research is refused to someone not on the
  Academy ("stand on an Academy to research there"), and the client's realm order walks them
  there first. The script had to do the same.
- **Fine:** an Academy outside the city's area belongs to no city; the Research tab still offers
  it ("Academy at (x, y)"), as `academyPlaces` counts one of no city.
- **Rough, a script artefact:** late in the season about half the grown residents stood idle: the
  script sends the extra ones to the farm, whose places were full, and builds no second farm.
- **Not confirmed, not filed:** once, early on (before the script walked residents first), two
  residents given a Build task stood with no task after an outsider alarm ended. `control.md`
  (Alarm script) says what they were doing goes on. It didn't happen again in the later runs; a
  small staging would tell.

No bugs filed.
