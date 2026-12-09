# The game plays only what is awake

Status: decided (2026-12-09, with Daniel). Builds on ADR 0016 (NPC cities plan once a game hour),
ADR 0034 (the map loads by level) and ADR 0035 (the one reset, which this rides). Rules in
`docs/context/resting-cities.md`, `docs/context/world.md` (**Game time**) and
`docs/context/screen.md` (**Overview**, **City view**); built in Epics 132 (A faster clock),
133 (Overview and city view) and 134 (Resting cities).

## Context

Daniel, 2026-12-09: the game should scale a lot bigger without needing a lot of resources, start
well without being boring, and be intense late. His plan: two views (one city with its
surroundings; an overview with cities as name and icon), cities that are worked out once and then
only added up while nothing touches them, and everything happening a lot faster.

On `dev` (896918d7) every resident is played every tick. `step_world` runs 87 steps, most of them
over all residents, cities or buildings; the server has no notion of a watched place. A tick of
the live copy (33 cities, about 340 residents) takes about 9 ms of a 1,000 ms budget on one
thread, NPC cities and walking first (`docs/proposals/rust-rewrite.md`). A script is run again
from the top each tick and reads Sight, positions, `tick` and `random`, so no formula says what a
city makes. The far zoom tier already draws a city as an emblem; the client mirrors what the
Player sees for rule checks and does not step the world (ADR 0045).

## Decisions

- **A resting city is a shortcut, never a rule.** The full simulation stays the truth. A city is
  played in full for a measured day and then adds that day's result each game day until something
  touches it. Scripts, theft, sieges and "everything is physical" need no second version: they
  only ever happen where the world is awake.
- **The land is always real.** Only a city's home routine rests. Travellers are played every tick
  and can be met and robbed as before.
- **One game clock, faster for the whole world,** four times at first (a balance number). Work is
  already counted in game days (`TICKS_PER_GAME_DAY`); social and political timers keep their real
  length.
- **Watching wakes a city; the server alone works out the world.** The city view tells the server
  which city a Player watches. The browser keeps gliding tokens between ticks and simulates
  nothing.
- **One map with cities as emblems, and a city view the Player enters.** Zooming and panning the
  overview wakes nothing.
- **No other new rule.** How many cities stand on the land and how close are balance numbers.
- **It ships with the reset of ADR 0035 and writes no migration.** Each change still bumps
  `WORLD_FORMAT_VERSION`.

## How it is built (for the tickets; a ticket may change it and says so here)

- **The clock** is fewer ticks a game day, with a tick still one real second, if walking can pass
  more than one tile a tick; otherwise more ticks a second. T132.1 measures both and picks.
- **A city's rest is world state:** awake, measuring or resting; the measured day's result as
  plain serialisable data; the tick it holds until, worked out when it goes to rest (the first
  stock to run out or fill, the next birthday, the next finished building), so a resting city
  wakes itself without being looked at each tick.
- **Steps skip what rests through one index** of the residents, buildings and cities that are
  awake, kept by the simulation and used by every step that scans. A test holds that a world of
  resting cities does no work per resident, and that a new step can't forget the index (as
  Epic 127 does for new kinds).
- **A resting city is checked against itself:** the same city played in full and rested for
  several game days must end within a stated tolerance, on generated worlds and under random
  orders (ADR 0048). Tick health counts cities awake, measuring and resting.
- **Travellers wake a city by a cheap lookup** of reaches by tile, done only for travellers that
  moved.
- **Sight, saving and broadcasting cost by what is awake too:** a resting city's Sight is kept
  from when it went to rest, and a save writes a resting city without working it out again.

### T134.3: a city measures a day (2026-12-09)

- **The result is a difference of two counts.** What the city holds is counted at the turn of two
  days, at the very end of a tick; the day's result is the second less the first. How low and how
  full each building was in between is noted each tick, so the tick a stock runs out or a storage
  fills can be worked out from the day.
- **A day holds only if nobody came or went.** Whoever enters the city's reach, leaves it, is born,
  dies or fights ends the measuring. So do a child growing up, a horse gone and a building finished
  or fallen, found at the day's end, and the next day begins at once.
- **Watching** only keeps a day from beginning: a day begun is played in full, watched or not.
- **Set to travel** is told from what someone belongs to (a caravan, a trader, a punishment, a hire,
  a vessel, an army under way, what an NPC city's plan sends out) and from where their order goes. A
  script is not read ahead: whoever it takes away ends the day as they leave.

## Alternatives

- **Rates are the rules** (Travian, OGame): production as a number per building and worker,
  residents in a city as decoration. Far simpler and it scales almost without limit, but default
  scripts for work, hauling in a city and stealing from a working city lose their meaning, and
  most of `csp-sim` would be bypassed. Daniel chose the shortcut.
- **The browser plays the watched city** and the server keeps adding the measured day. Least
  server work, but the screen and the server's stock drift apart, a script log shows runs that
  never happened, and the whole simulation has to ship and stay working in the browser.
- **Only life inside a city is faster.** The land feels huge beside a busy city, but two clocks
  meet at every city edge: an army outside a wall at a tenth of the defenders' pace, and a rule
  for which clock food, aging and spoilage follow.
- **Travellers rest too** (a haul route becomes so much a day). Scales further, but goods move
  without being carried on exactly the routes where that makes conflict.
- **Free zooming wakes whatever is on screen.** No new screen, but panning wakes city after city
  and the server can't tell looking from passing by.
- **Catching up on waking** (play the missed days when a city is touched). Exact, but the cost of
  waking has no bound, and it falls in the tick an attack begins.
- **Release the reset first, then migrate.** Sooner live, at the cost of migrating every timer to
  a new clock for a world that is thrown away.

## Consequences

- A resting city is about right, not tick for tick. Tests that compare a run with a fixture play
  their cities awake.
- A resident of a resting city can't be ambushed between the city and a workplace in its reach.
- A Player no longer sees inside their own city from the overview.
- A city visited more often than once a game day, or changed all the time, never rests: the gain
  depends on most cities being left alone, which `bench-sim` measures on a large world before
  Epic 134 is done.
- The release `dev` → `main` waits for these epics.
