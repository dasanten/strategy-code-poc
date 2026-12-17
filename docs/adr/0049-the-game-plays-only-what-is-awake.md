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

### T132.1: the clock runs on fewer ticks a game day (2026-12-09)

**Picked: 360 ticks a game day, a tick still one real second.** It costs what today costs; the
other way (1,440 ticks, four a second) costs four times as much for everything a tick does, and the
two end the same.

Measured on an AMD Ryzen 9 7900X (release build) while other sessions built, so a time is good to
about a third. `villages` is 60 villages with 360 residents on a 432 map; `save` a fresh full-size
world (seed 1: 19 NPC cities, 15 posts, the HQ, 15 caravans; 389 residents). Both over one game
day. The throwaway switch changed `TICKS_PER_GAME_DAY`, `WALK_TICKS_PER_TILE`, `NPC_PLAN_TICKS` and
`TRADER_STOP_TICKS`, and let the walking take up to four steps a tick.

| ms a tick (mean)                 | `villages`, 1,440 a day | `villages`, 360 a day | `save`, 1,440 a day | `save`, 360 a day |
| -------------------------------- | ----------------------: | --------------------: | ------------------: | ----------------: |
| npc (planning and scripts)       |                    33.3 |                  23.9 |                17.1 |              15.9 |
| walking                          |                     1.3 |                   1.9 |                 1.7 |               5.4 |
| rest                             |                     4.7 |                   4.9 |                 2.7 |               2.7 |
| the whole tick                   |                    39.6 |                  30.8 |                21.6 |              24.1 |
| broadcast, 1 client              |                     3.7 |                   3.0 |                 0.9 |               1.1 |
| broadcast, 5 clients             |                    16.3 |                  19.0 |                 3.6 |               3.9 |
| sent to 1 client                 |                 13.1 KB |               13.1 KB |             11.4 KB |           11.3 KB |
| wasm mirror's update             |                    0.13 |                  0.12 |                0.12 |              0.13 |
| **the simulation a real second** |       **158 (4 ticks)** |       **31 (1 tick)** |    **86 (4 ticks)** |   **24 (1 tick)** |

The villages plan four times as many a tick at 360, and the tick is no dearer for it: most of `npc`
is the residents' scripts, which run once a tick either way.

**The game comes out the same.** The `village` scene and a 768 map with six NPC cities, a post and
the HQ, played for 10 and 30 game days both ways: the same residents, hunger and health; on the map
food 1,508 against 1,578, wood 782 against 721, farming learned 313 against 300, buildings 1,517
against 1,518. One village alone had 138 food and 125 wood against 90 and 204: the same work, spread
otherwise. A script deciding four times less often a game day does not slow a city by itself.

**What moves more than a tile a tick** at 360 ticks a day (a Plains tile 1.875 ticks), in tiles a
tick, for an average mover and at every limit of stats, skill and horse:

| Mover                                |     Average |     At most |
| ------------------------------------ | ----------: | ----------: |
| Walking on Plains / a road           | 0.53 / 0.69 | 0.69 / 0.90 |
| Riding or driving on Plains / a road | 1.07 / 1.39 | 2.40 / 3.12 |
| Rowing                               |        0.64 |        1.25 |
| Sailing                              |        0.85 |        1.28 |
| Pushing a siege machine on a road    |        0.35 |        0.35 |

Walking, driving, riding, rowing and sailing all go through `walking.rs`, which takes at most one
step a tick: a faster mover's progress piles up unused. So moving needs more than one step a tick,
with everything that looks at where somebody is looking at each of them.

**How T132.2 builds it: fine steps.** A tick moves and fights in as many fine steps as the clock
runs faster (four): in each, movers gain a quarter of the tick's progress and take at most one step
(3.12 / 4 is under a tile), and blows, shots, rams, catapults and climbing gain a quarter of theirs.
Walls, gates, corners, towers, contact and reach are so checked at every tile on the way, as finely
as before, by the code that does it now. Paths are planned, orders given, and scripts run once a
tick. Sight reaches 48 tiles, so whoever a mover passes sees them from the tile they end the tick
on; only the rim of explored terrain needs the tiles between.

**For scripts:** the step budget stays 2,000 a tick, so 720,000 a game day instead of 2,880,000;
`tick` counts real seconds as before; `wait()` waits for the order's end, so it needs nothing;
`walkTime` is in ticks and gets a quarter as large. A script that counts ticks to measure game time
has to count to 360 a day.

### T132.2: the clock runs four times faster (2026-12-09)

One number, `GAME_CLOCK_SPEED` (4), and from it `TICKS_PER_GAME_DAY` (360) and `FINE_STEPS` (4).
Numbers in game days follow it by themselves, numbers in ticks go through `at_normal_speed`, and the
social and political ones through `real_days`, which keeps their real length.

- **Fine steps** (`fine_steps.rs`) play moving and fighting as T132.1 said. Haulers who load by hand
  take their handfuls as often, or loading a carriage took four times the game time; so do caravans and
  wandering traders (`convoy_loading.rs`, #1824: posts got their Food later, one below its floor).
- **Follows the game clock:** walking, work, hunger, healing, spoilage, wear, decay of goods, aging,
  pairing, veins, zeal, training, equipping, fighting, climbing, occupying, the NPC cities' hourly
  plan and where traders stop.
- **Keeps its real length:** the memory of crimes, fading standing, persuading, contracts, demands
  and what a refusal costs, debts, the Trade Organization's punishments, shelter of a new realm,
  leaving an alliance, lying Down, and the decay and collapse of buildings.
- **The rim of explored terrain** needed nothing: at a Sight of 48 tiles what is missed between two
  tick ends is three hundredths of a tile.
- **The same game, held by a test:** `tests/game_clock.rs` plays a town for two game days and
  compares it with a record written at the normal speed. The TypeScript worlds stepped tick by tick
  (`npc_stepped`, `residents_stepped` and the differential weeks) are gone: no tick of theirs is a
  tick of today's.
- **An invariant,** `nobody-skips-a-tile`: across a tick nobody is further on than a tile for each
  fine step.

### T132.3: what was tuned to ticks (2026-12-09)

Kept, since a tick is still a real second: Last seen (each realm every 5 ticks), territory,
invariant sampling, saves (every 30 ticks), the script step budget and the path budget a tick.
Kept once a game hour: the NPC cities' planning (ADR 0016). Kept once a game day, so four times as
often: stances, spoilage, decay, new patches. Changed: the NPC figures in monitoring go out once a
real minute instead of with the planning. `wait()` takes no length, and of the default scripts only
Defend counts ticks (its calm, 8 now).

| ms a tick (mean), one game day | `villages`, before | `villages`, now | `save`, before | `save`, now |
| ------------------------------ | -----------------: | --------------: | -------------: | ----------: |
| npc                            |               25.2 |            22.8 |           23.3 |        15.7 |
| walking                        |                1.2 |             2.1 |            1.9 |         4.5 |
| rest                           |                3.7 |             4.5 |            3.8 |         3.0 |
| the whole tick                 |               30.2 |            29.5 |           29.3 |        23.3 |

Other sessions built meanwhile, so a time is good to about a third: a tick costs what it did.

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

### T134.4: a city rests (2026-12-09)

- **One way in, one way out.** A city goes to rest in `resting::rest` and wakes in
  `resting::wake(world, scratch, city, why)`. `Why` says whether its measured day is still true.
- **The tick a day holds until is worked out once**, when the city goes to rest, and no resting city
  is asked anything before it but whether a day is over. What comes at a tick of its own (a birth, a
  child grown, a death of age) is read off. What an NPC city's plan would decide is found by adding
  the days to come and asking its own planning rules again (`resting::asks`), so no second set of
  them is kept. At most `REST_DAYS_MAX` days: what one day leaves out adds up.
- **A day whose hands were being shared out anew does not count** (`REST_HANDS_MOVED`), nor one in
  which a repair was finished or somebody starved: the next would not go like it.
- **What a day adds is put right for a city that goes on**: goods in hand, under way, half made and
  on a pile a crew still gathers a load on count for the building they were bound for, so that nothing hangs in the air for days; decay and
  spoilage are left out, as their own steps go on for what rests.
- **About as in full, not tick for tick.** Two full plays a few Food apart differ too: one more hand
  on a farm for good, a load home before or after a birth, and with it a stable begun or not. So a
  rested city is held to the range of eight full plays a few Food apart
  (`resting/shortcut_tests.rs`), not to one. All but the first also set each of the city's people at
  home elsewhere on their meal round, up to a meal on (`other_meals`; Daniel, 2026-12-12, #1884): at
  rest their meters stand still, so the city wakes with them eating at other hours, and in a village
  of the game year a builder so gathered 15 Wood that none of the full plays gathered.
- **One city's rest at a time.** In a sample only the city looked at rests (`RestScratch::only`);
  every other one is played in full in the rested play as in the full plays, so what they do to it
  is the same in both (#1900). A town woken a day on from its rest sent a trader with 26 IronOre to a
  trading post that it never sent played in full, its reserve swinging otherwise; its own rest fared
  as in full, and nothing was made: the trader carried them. Each city's own rest is its own sample.
- **No storage fills up**, as none has a limit in this game; what fills is what an NPC city's spare
  hands work for (`NPC_SURPLUS_CAP`), and the city wakes before that.
- **Whoever is out is steered while their city rests.** An NPC city leads its scouts, traders,
  founders and road crews tick by tick, so that goes on for those of them who are out; only its
  planning pass waits for it to wake. Without it a road builder whose stretch was done stood in the
  land until they starved. Soldiers out to fight keep their city awake, and one of its people Down
  out there wakes it.
- **A growing town hardly rests**: its jobs and sites change by the day. Of 30 days a village rested
  12 to 15, a Player's city 22 and a town building on 6.

### T134.5: a change wakes a city (2026-12-10)

- **What an order changes decides, not whom it speaks of.** `resting::changes::changes_of` says for
  every order kind which of its fields name what it changes the moment it is applied; those cities
  wake. Someone sent to another city changes nothing there until they come, and their coming wakes it.
  So a trader on the way wakes a city once, as they arrive, and not also as they are sent.
- **The city wakes before the order is applied**, in the tick's order phase, so the order finds the
  goods of the days gone by and the rest of the tick plays the city: it takes effect in the same tick
  as in a city awake.
- **What somebody does by their own script or queue is part of their city's day.** It wakes the other
  cities it changes and their own only if that rests.
- **One table, not a field of each `OrderMeta`**: what wakes is read and compared in one place. A
  kind missing from it fails `every_order_kind_says_what_it_changes`, and the random orders try each
  kind on a world at rest (`random_orders/waking_tests.rs`).
- **`resting-city-untouched`**, an invariant across a tick: of a city that rests on, nobody's
  orders, script, queue or place changed and no setting, gate or stock but by its days. It finds the
  rule that changes a city from afar and forgot to wake it. The random orders also play a generated
  world whose cities are put to rest anew before every tick, which looks for such a rule in hundreds
  of city-ticks. None was found but a list of outsiders that went stale where two cities' areas
  overlap; a resting city's list is now kept true.
- **Whoever is picked to go away wakes their city** (a caravan's crew, the Trade Org's army, the
  hired out, an army under way), whichever rule picked them: `home::sent_away` looks once a tick.
- **Refused changes may wake too** (a creative action that can't be done). It costs a measured day
  and is not worth asking twice.
- **A default script that changed while the server was down** wakes the cities it runs in at start.

### T134.6: travellers and resting cities (2026-12-10)

- **A traveller wakes a city from `REST_WAKE_MARGIN` tiles beyond its reach**, as far as a resident
  sees. So nobody close sees a city that stands still, and nothing is shot or thrown into one at
  rest: a catapult reaches 20 tiles, an archer on a tower 15. Its own people out in the land wake it
  only once they are in its reach, and people at home in a city next to it never do.
- **They wake it in the fine step they come**, before anyone strikes. Only those who took a step are
  looked up. Somebody struck at rest beyond the margin, on the way to a workplace, wakes with their
  city before the blow falls.
- **Whether a visit changed anything is read off the visitors**, not the city: the city's own work
  changes its stocks all the while. If what the visitors hold together changed, but for what they
  ate of their own, the city is measured anew; so it is after a blow, a death, a birth, somebody
  come to stay or gone. An alarm alone changes nothing.
- **Back at rest the day holds until the tick it was to hold until before**, as the days its plan is
  asked about are whole ones; stocks and births are asked anew. An NPC city that shared its hands
  out otherwise during the visit is measured anew too.
- **Someone passing near keeps no city from being measured**, only from going to rest.

### T134.7: watching wakes a city (2026-12-10)

- **A tick wakes what was watched when it began** (`Scratch::watched`), at its end, so the next one
  plays the city. A socket that closes stops watching with it: offline, all of a Player's cities may
  rest.
- **Units are counted by the world's days, not the rest's.** A day that brings half a unit gives one
  every other day however often the Player looks in; counted from each rest's own start, many short
  rests lost such goods or made too many.
- **The client is not told which cities rest, so the Doing line can't ask.** It says what someone
  does in their day for everyone at home in a city the Player is not in, resting or awake
  (`apps/web/src/residents/in-their-day.ts`).
- A day's goods reach the Player a tick after they are added: the days are added last in a tick.

### T134.9: resting under random orders and over a year (2026-12-10)

- **Any run can ask whether a city fares at rest as it would in full.** `resting::shortcut::sample`
  plays one city of any world on from its save, at rest and three times in full (eight if they come
  out too far apart), with the tolerance
  of T134.4 unchanged, and says how far it is past the full plays as a share of that tolerance. The
  nightly random run does it after each seed and fails over 1; the year run does it every 30 days and
  fails at its end.
- **What the runs found, each fixed with a test:** one of a city's people Down far off left their
  city at rest; horses bred at a resting city came no further, and the foal as many days late as it
  rested; a week of mercenaries paid from afar into a resting city did not wake it; and a city whose
  day had no load of Food come in rested on a plan that the next load changes.
- **The measured day keeps how high its Food rose** (`MeasuredDay::food_peak`). Food comes in by the
  load, and an NPC city shares its hands out anew each hour by what is in store: the plan has to be
  the same at the peak of the next day as at that of the measured one, not only at the turn of the
  day. A city whose measured day had a load come in already has its effect in the day's result.
- **NPC towns almost never rest**: over a year villages 12 % of their days, towns 3 %, big towns none,
  against 41 % of the HQ, 51 % of trading posts and 51 % of Players’ cities over a season. What keeps
  them awake is mostly their own people: somebody Down far out, and a trader, scout or worker for a
  place far out while still on the way, as the land between a city and its workplaces counts as at
  home. The measurements of T134.8 begin with every city at rest and last a day, so they show less of
  it. Left as the rule says; the proposal is #1826.

### T134.10: whoever is sent out is no longer at home (2026-12-10, #1826)

- **Decided by Daniel:** one of a city's people sent out beyond its reach keeps it awake only while
  still in the reach itself; on the land between the city and its workplaces they travel already, and
  the city is measured without them. One of its people Down out of its reach keeps it awake only while
  somebody is on the way to them.
- **At home on the land between** is whoever crosses it to or from their work (`home::AtHome`). Not
  who has an order that leads out of the reach, whom the plan has out, or who comes home to a city that
  rests without them. The horse they ride and the carriage they drive travel with them.
- **Going Down out there ends the day** of their city, as it did: it then has one in full, in which it
  sends somebody if it will. What was dropped is only that it stayed awake as long as they lay there.
- **What the year runs found, each fixed with a test:** a daughter city with no storage yet rested, and
  as the day's Food is taken from a storage its founders ate nothing; a city in which somebody began
  to starve during a visit went back to rest; a pair of which one was out in the land had a child on the
  way, carried by the one at rest, without the city waking; a village rested on past the Stone it would
  have laid a road with; and horses bred at rest came on by part of a tick.
- **The comparison** takes the hunger of those at home and those away each by itself, with the same
  tolerance: at rest the meters at home stand still at the turn of the day, the travellers' run on, and
  one average of both was at no hour of a full day what it was at rest.
- **What it brought**, over a game year with goods fetched from piles too (#1814): the HQ rests 56 % of
  its days (41 % before), NPC villages 15 % (12 %), towns 8 % (3 %), big towns 1 % (0 %); trading posts
  49 % (51 %), as more travellers came by. A big town nearly always has somebody setting out or coming
  back at the turn of the day; the proposal for that is #1832.

### #1795: more cities on the land (2026-12-10)

- **Three times as many NPC cities at the start, six once the land is full.** A frontier region gets 2
  towns and 5 villages (1 and 1 before), a heartland 2 villages (1): up to 69, of which 61 found room
  in the world of seed 1 (19 before). NPC cities keep 240 tiles from every city (480), 7.5 real
  minutes' walk, as near as starting sites lie to each other. Starting sites stay where they are and
  islands stay without NPC cities.
- **Why these numbers.** The start takes about half the room, so full cities still find land for
  daughters; with every free spot taken the land holds about 120 NPC cities (30 at 480 tiles, 157 at
  200, 219 at 160). 240 tiles is also what the year runs have always had on their map of half the
  game's side, so NPC cities are known to grow, feed and found at that distance.
- **Daughters keep the same distance on every map.** The scaling of T100.8 for smaller maps is gone,
  as the full-size map now has what it gave the half-size one. Daniel confirmed 2026-12-12.
- **The size is chosen from cities awake, not resting:** in the week played below only 7 to 15 of 82
  cities rested at the turn of a day.

### T134.11: whoever is sent out leaves the routine at once (2026-12-10, #1832)

- **Decided by Daniel:** one of a city's people sent out beyond its reach is no part of its home
  routine from the moment they are sent. The measured day begins and goes on without them; the city
  waits only with going to rest until they have left its reach. Setting out and coming home end no
  measured day, what they take from the city or bring to it does.
- **The day goes on because the leaver is taken out of it** (`resting/goings.rs`): what they did and
  ate so far stays in the day, what they carry goes with them, and who comes home counts from then
  on. Their own gear and up to `OWN_FOOD` Food are theirs; more than that, or any other good, counts
  as taken or brought. Somebody home with empty hands lets the city rest on with them in it.
- **What the runs found, each fixed with a test:** a city rested on though it now had the goods for a
  first batch of something it lacks; and a day in which a wooden wall was built up in stone counted as
  measured, as no more buildings stood than before, and the town came out with more than in full.
- **A resting city wakes when one of its people is lost out in the land** (#1842): dead, or another
  city's now. `Goings::lost` looks once a tick, whichever rule did it, as those out there are no part
  of what rest looks after.
- **The month test of a town compares each rest by itself,** one and five days after it began, against
  full plays from that moment. The tolerance is unchanged. Compared over the whole month it failed by
  chance: without any rest, full plays with everyone a point hungrier end up to 8 times the tolerance
  apart by day 30.
- **What it brought: little.** Over a game year the HQ rests 58 % of its days (56 % before), NPC
  villages 15 % (15 %), towns 5 % (8 %), big towns 2 % (1 %), trading posts 50 % (49 %). The reason
  moved: people setting out no longer keep a big town awake, the goods they take along do, on 940 of
  1,458 days. Nearly half of those days have nothing but the Food of workers, farmers and builders in
  it; the proposal for that is #1849.

### Found by the review of Epic 134 (2026-12-11, #1785)

- **A measured day is over `REST_DAYS_MAX` days after it was measured,** however often its city woke for
  a visit since. It was counted from each return to rest, so a city on a trade road could rest on one
  day for good.
- **What an NPC city plans by now goes before what it planned before a visit.** Of the tick its day was
  to hold until before, only the part of a day beyond the whole days asked anew is kept, and nothing
  once the next load of Food changes its plan already.
- **An edited script wakes the cities whose people come to it in their queue,** by a step that runs it or
  one that gives the task it is the Player's default for. The defence and Alarm scripts somebody picked
  wake nobody: they are read as a blow or an alarm starts them, and that wakes the city.
- **Whoever an admin puts down in or near a resting city wakes it first,** and its day is over: no
  visitor walked up to it.
- **A blow at somebody out in the land leaves their city at rest.** They are none of its routine; their
  going Down or dying there wakes it, as before.

### Review of the epic: what is kept beside a world (2026-12-11, #1785)

- **A lookup knows its world.** Each world created, loaded or cloned has a number of its own
  (`WorldState::which`, never saved), and every stamp holds it. Two worlds on one thread that look
  alike, or lie where the other lay, are told apart, and no restore has to clear anything.
- **A region is searched twice for a city of one size before it counts as full.** Of 3,000 random tiles
  none may hit the room an oddly shaped region has. The second search draws its own numbers, so on
  seed 1 the 61 NPC cities of #1795 stand where they did and two villages join them (63).
- **No clear slowdown, measured on a busy machine.** At 1,000 cities, in turns with the commit before and
  twice each: 288 and 471 ms a tick against 323 and 284 with most at rest, 492 and 867 against 510 and
  652 with all awake. The spread is the load's; a small difference would not show. The two villages more
  shift the traders of `resting-1000`: about 540 of its cities rest after the day instead of 655.

### The Food for their way is their own (2026-12-11, #1849)

- **Food in the hands of somebody on their way out or home ends no measured day** (Daniel). What they
  take along stays in the day's count of the city's Food as if they had never drawn it, and what they
  have on them when they come home is theirs until they put it in a storage. Other goods end the day as
  before, and so does Food that one on their way loads on a carriage from the storage: that is cargo.
- **What it brings**, over a game year on the old land from the same day 30, with and without it on
  otherwise the same code (share of city-days at rest):

  |               | #1827 | #1838 | #1832 | without #1849 | with #1849 |
  | ------------- | ----- | ----- | ----- | ------------- | ---------- |
  | Player's HQ   | 41 %  | 56 %  | 58 %  | 59 %          | 60 %       |
  | trading posts | 51 %  | 49 %  | 50 %  | 46 %          | 49 %       |
  | NPC villages  | 12 %  | 15 %  | 15 %  | 13 %          | 18 %       |
  | NPC towns     | 3 %   | 8 %   | 5 %   | 4 %           | 9 %        |
  | big NPC towns | 0 %   | 1 %   | 2 %   | 2 %           | 2 %        |
  | all           | 19 %  | 21 %  | 21 %  | 20 %          | 23 %       |

  Two runs of a year part early and grow other cities, so a few points between two columns are chance.

- **Big towns still don't rest.** Goods taken or brought end 436 of their 1,516 days instead of 817 of
  1,423, but most of the days won end for another reason: somebody Down 193, a building finished or
  fallen 164, plans otherwise 140, a stock, node or site that runs out 129, somebody born, dead or
  joined 99, hands shared out anew 90. No one rule would change that.
- **Rest still goes as full play does.** All 53 cities at rest at the year's 13 checkpoints, played five
  days on both ways, are within the tolerance; the worst is at 0.74 of it.
- **A day that grows old costs trading posts little.** The last two columns have the limit of
  `REST_DAYS_MAX` days since the day was measured, the first three don't: 46 and 49 % against 49 to 51 %.
  What keeps posts awake is visitors.

### A load comes home when it would (2026-12-11, #1837)

- **What a crew gathers at its workplace stays on the pile there while the city rests,** and a full load
  comes home as one. The day's average had put it in the storage unit by unit: a town woke with 10 Wood
  more in store than played in full, where they lay at the camp, began its workshop a day early and
  turned its woodcutters to other work a load early. The total was right, its place was not.
- **The measured day knows each such workplace** (`MeasuredDay::loads`): the good, how much a day puts on
  its pile and what makes a full load. Of a mine or quarry its vein says how much, also when the pile was
  just carried off; elsewhere the pile does, and if it shrank, a load went.
- **Whoever had such a load in their hands as the city went to rest is home with it** once they had the
  time to walk there. A village's miners stood at rest for two days with the Coal it lacked, and it dug
  on for Coal after it woke: 27 against 16 and 17 played in full. Of Food this is not done: a load of it
  and a meal look the same.
- **A day ends once the next spare hand would work for another good.** Short of nearly everything, that
  village was short of the same goods with the Coal home, the shortest the same, so its plan seemed
  unchanged. But the next hand free went to the lumber camp. It is the plan's own ranking that is asked
  (`npc_plan::next_for`).
- Nothing is made or lost by any of this. The tolerance is what it was.

## Measurements

### T134.1: a large world, before anything rests (2026-12-09)

What every later ticket of this epic compares with. `large-300`, `large-1000` and `large-3000` are
today's generated world (seed 1, 5,760 tiles across) with cities added on its free land until it has
that many: of those added one in ten is a trading post with a caravan on the road, of the others one
in three a town and the rest villages. Every city is awake, with the index of T134.2 in the code and T134.3
not yet. Open Plains hold about 1,800 cities of this mix; for 3,000 the
Forest and Hills under the added cities are levelled.

Release build, AMD Ryzen 9 7900X, the clock of T132.2. Other sessions built now and then, and the
same run gave 7.0 and 9.4 s a tick at 1,000 cities: a time is good to about a third. Where a run was
repeated the quicker one stands here.

| The world                        |           300 |          1,000 |          3,000 |
| -------------------------------- | ------------: | -------------: | -------------: |
| Cities                           |           300 |          1,000 |          3,000 |
| Residents                        |         2,810 |          8,830 |         19,155 |
| Buildings                        |        41,262 |        134,239 |        353,261 |
| Horses                           |           562 |          1,892 |          5,697 |
| Caravans / traders               |        42 / 6 |        112 / 6 |        307 / 6 |
| Built in                         |           9 s |           12 s |           16 s |
| Memory of the world              |        31 MiB |         94 MiB |        229 MiB |
| Memory of the whole process      |       478 MiB |        538 MiB |        678 MiB |
| Snapshot: JSON, on the tick      |         15 ms |          45 ms |         100 ms |
| Snapshot: gzip, off the tick     |        111 ms |         252 ms |         489 ms |
| Snapshot: size as JSON / gzipped | 6.4 / 0.7 MiB | 18.1 / 1.6 MiB | 39.8 / 3.1 MiB |

| ms a tick, mean (p95)      |           300 |              1,000 |               3,000 |
| -------------------------- | ------------: | -----------------: | ------------------: |
| npc (planning and scripts) |     403 (476) |     6,515 (11,851) |     83,962 (94,085) |
| walking                    |       62 (64) |          103 (115) |           310 (321) |
| rest                       |       34 (43) |          377 (524) |       4,519 (5,307) |
| lastSeen (no Player)       |     0.2 (0.3) |          0.8 (0.9) |           1.9 (1.9) |
| **the whole tick**         | **500 (577)** | **6,999 (12,408)** | **88,796 (98,370)** |

The first two count 60 and 15 ticks after a game hour, so whole planning passes of every NPC city;
3,000 counts 5 ticks after 1, a third of a pass.

**One Player holding 20 cities** and remembering every building (`bench-broadcast`, 60, 15 and 5
ticks):

| ms a tick, mean (p95)               |       300 |     1,000 |       3,000 |
| ----------------------------------- | --------: | --------: | ----------: |
| lastSeen                            |  3.3 (16) |   13 (67) |    68 (332) |
| sight                               | 0.2 (0.5) | 1.0 (1.5) |   3.0 (4.3) |
| broadcast                           |  36 (183) |  98 (569) | 647 (1,217) |
| territory, each time (once an hour) |       800 |     2,700 |      14,000 |
| sent a tick                         |     96 KB |     87 KB |       90 KB |

**What grows worse than in step with the world.** From 300 to 3,000 the world has 10 times the
cities, 6.8 times the residents and 8.6 times the buildings. `npc` takes 208 times as long, `rest`
133, `lastSeen` with a Player 21, broadcasting 18, territory 17 and sight 13. Walking takes 5 times as
long, saving 7 and memory 7. The steps behind it, timed with throwaway timers that are not in the code:

| ms a tick (mean)                      | 300 | 1,000 |  3,000 | 300 to 3,000 |
| ------------------------------------- | --: | ----: | -----: | -----------: |
| `step_npc_cities` (the planning)      | 271 | 4,930 | 61,849 |        × 228 |
| `step_npc_defence`                    |  55 | 1,063 | 17,256 |        × 314 |
| `run_npc_scripts`                     |  71 |   478 |  4,569 |         × 64 |
| `step_outweighed`                     |  11 |   250 |  2,271 |        × 203 |
| `step_threat`                         | 5.3 |    49 |    642 |        × 120 |
| `step_caravans`                       | 3.7 |    33 |    255 |         × 69 |
| `step_captures`                       | 3.2 |    32 |    210 |         × 66 |
| `step_wall_walk`                      | 3.2 |    13 |     45 |         × 14 |
| `step_outsiders`                      | 4.1 |    16 |     45 |         × 11 |
| `step_moves_and_fights` (the walking) |  63 |   105 |    315 |          × 5 |

`step_stances` runs in the first game hour of a day only, so just the 3,000 run caught it: 1.3 s a tick.

A tick is one real second, so today's code keeps up at 300 cities and falls behind well before 1,000.
Planning and defence alone are nine tenths of the tick at 3,000.

### T134.8: a large world with most cities at rest (2026-12-10)

**The budget.** A tick is one real second. On this machine, with nothing else running, a tick of the
largest world has to take **under 500 ms on average and never over 1,000 ms**, over a whole day of
400 ticks that begins with the cities at rest. The live checks of invariants and the snapshot come on
top and must still fit.

`resting-300`, `resting-1000` and `resting-3000` are the worlds of T134.1 with every city left alone
sent to rest at once; from there cities wake and go back to rest by the rules, those of T134.5 to
T134.7 included. Same machine, release build.

| ms a tick, mean (p95), slowest |             300 |              1,000 |              3,000 |
| ------------------------------ | --------------: | -----------------: | -----------------: |
| npc (planning and scripts)     |    7.9 (11), 13 |       47 (68), 140 |     178 (270), 293 |
| walking                        |     29 (52), 56 |        56 (67), 70 |       66 (69), 181 |
| rest                           |   2.7 (4.2), 12 |        17 (45), 71 |      96 (199), 285 |
| **the whole tick**             | **42 (67), 75** | **132 (174), 227** | **412 (628), 757** |
| before (T134.1), all awake     |       500 (577) |     6,999 (12,408) |    88,796 (98,370) |
| Cities not at rest after a day |              35 |                261 |              1,519 |
| Woken in the day               |              33 |                261 |              1,505 |

The day at 3,000 cities was run many times while this was written. With the machine to itself the
slowest tick took 757 to 810 ms. **Beside other work the budget does not hold at 3,000 cities**: with
the processor about 60% busy a tick took 570 to 650 ms on average and 1,095 to 1,143 at most, other
runs had single ticks of 1,250 to 1,367, and one run took 817 on average with a tick of 4,455. So 3,000 cities
leave little to spare; 1,000 take a third of it.

**Half of the 3,000 cities are awake after a day, all for a traveller.** Nobody passes out of reach of
every city where they stand this close: one wakes a city from 48 tiles beyond its reach. That is the
rule at work (T134.6), not a city that fails to go back to rest. So what counts is what a city
**awake** costs.

With **every city awake** (`large-*`, as in T134.1, 30 ticks) the whole tick now takes 133 (147), 263
(299) and 612 (684) ms: even 3,000 cities awake at once keep up, where T134.1 took 89 s.

**One Player holding 20 cities** and remembering every building, 60 ticks (`bench-broadcast`), with
their cities all awake and with them at rest too:

| ms a tick, mean (p95) |         300 |      1,000 |     3,000 | at rest: 300 |      1,000 |     3,000 |
| --------------------- | ----------: | ---------: | --------: | -----------: | ---------: | --------: |
| lastSeen              |   1.8 (8.8) |   3.6 (18) |  8.3 (47) |    2.1 (9.8) |   3.6 (18) |  8.4 (48) |
| territory             | 0.09 (0.60) | 0.37 (2.0) | 1.8 (8.3) |  0.10 (0.42) | 0.35 (2.0) | 1.9 (8.5) |
| sight                 | 0.06 (0.06) | 0.15 (0.5) | 1.1 (2.1) |  0.01 (0.02) | 0.11 (0.5) | 1.2 (2.2) |
| broadcast             |   5.5 (6.2) |   9.9 (11) |   22 (31) |     6.7 (11) |    10 (11) |   23 (32) |
| **the whole tick**    |     65 (71) |   98 (110) | 258 (331) |      67 (81) |   98 (111) | 265 (330) |
| sent a tick           |       96 KB |      87 KB |     84 KB |       0.1 KB |     3.4 KB |    7.6 KB |

**The steps T134.1 names**, over the same day (throwaway timers):

| ms a tick (mean)                      |  300 | 1,000 | 3,000 | T134.1 at 3,000 |
| ------------------------------------- | ---: | ----: | ----: | --------------: |
| `step_npc_cities` (the planning)      |  1.5 |    12 |    69 |          61,849 |
| `step_npc_defence`                    |  0.4 |   2.8 |    18 |          17,256 |
| `run_npc_scripts`                     |  4.2 |    23 |   123 |           4,569 |
| `step_outweighed`                     |  0.1 |   1.4 |    12 |           2,271 |
| `step_threat`                         | 0.02 |   0.1 |   1.0 |             642 |
| `step_caravans`                       |  0.1 |   0.4 |   2.1 |             255 |
| `step_captures`                       | 0.06 |   0.2 |   1.2 |             210 |
| `step_wall_walk`                      |  0.1 |   0.5 |   2.7 |              45 |
| `step_outsiders`                      |  0.2 |   2.6 |    27 |              45 |
| `step_resting`                        |  1.1 |   8.8 |    75 |               – |
| `step_moves_and_fights` (the walking) |   28 |    55 |    77 |             315 |

None of them looks at the whole world for one city any more. What is left goes by the cities and
residents awake, which are 43 times as many at 3,000 as at 300. The scripts are now mostly the
interpreter itself, about 25 µs a run.

**How.** Whatever asked the whole world for a few things now asks a lookup that is kept between
ticks and follows what came and went (`docs/architecture/sim.md`: What is kept between ticks): by id,
by city, by tile and by kind, which cities are awake, the City areas, the reaches, the walls,
territory and the Region map. Who stands near a city is noted once by square for the steps in which
nobody moves (`crowd`). One building finished changes the reaches only around it. A debug build
compares every answer with the scan it stands for.

**Saving.** The JSON takes 114 ms of one tick in 30 at 3,000 cities (57 MiB), 53 at 1,000 and 22 at
300; gzip takes 553, 252 and 92 ms off the tick. It stalls nothing, so what is saved and how often stay as
they are (ADR 0006). A resting city is written as it is kept.

**Memory.** The world is 30, 97 and 235 MiB, so about 80 to 100 KiB a city with its buildings and
people, resting or not; the whole server process stays near 1 GiB at 3,000. Nothing is cut.

**Invariants.** The live game checks a tenth of them each tick. Before this ticket the slowest tenth
took 2.2 s already at 1,000 cities. Now it is 92, 145 and 232 ms. In a large world `territory-sound`
goes through 20 sources of control and `cities-from-buildings` through a part of the cities (300 at
most) each time, the next part ten ticks later, so all of it is still checked, in turn.

### T134.8 again: is a tick still what it was? (2026-12-11)

The commit of T134.8 and `dev` with the whole epic, every city awake (`large-*`, 30 ticks), in turns on
the same saved worlds (those of T134.8), the machine nearly idle. To compare with are the 263 and 612 ms
of "every city awake" above; the 132 ms in the table there is the world at rest.

| ms a tick, mean (p95), mean of the runs |    T134.8 |     `dev` | with the fix |
| --------------------------------------- | --------: | --------: | -----------: |
| 1,000 cities, the whole tick (4 runs)   | 264 (317) | 280 (330) |    265 (304) |
| 1,000 cities, npc                       | 179 (209) | 193 (230) |    180 (211) |
| 3,000 cities, the whole tick (3 runs)   | 627 (732) | 728 (795) |    649 (751) |
| 3,000 cities, npc                       | 443 (529) | 546 (608) |    465 (573) |

**One thing had become slower**: at each planning pass a city asked of every pile in the world what
building it lies on, before asking how far off it is (#1836). That was 14 ms a tick at 1,000 cities and
105 at 3,000; asked the other way round it is 4 and 24. With that a tick takes what it took, but for about
20 ms at 3,000 cities, most of it the rest of that look at the piles. The scene hardly counts: the code of
T134.8 takes 256 ms on its own `large-1000` and on the one of `dev`.

**The machine counts for more than any of this**: earlier the same day, beside other sessions' builds, the
same program on the same world took 365 to 400 ms, not 264. So compare only runs taken in turns.

### #1795: the generated land, played for a game week (2026-12-10)

The epic's last measurement: no bench scene but the world a new game starts with (seed 1, 5,760 tiles
across), played by the server's own tick for 2,520 ticks, with orders, scripts, sight, messages, a save
every 30 ticks and the invariants at the live rate, and five Players each watching their starting
city. `cargo run --release -p csp-server --bin bench-land` runs it. Release build, AMD Ryzen 9 7900X,
the machine nearly idle.

| The generated world                  |  numbers before |     numbers now |
| ------------------------------------ | --------------: | --------------: |
| NPC cities / all cities              |         19 / 40 |         61 / 82 |
| Residents after the week             |             439 |             781 |
| Made in                              |           7.3 s |           7.4 s |
| ms a tick, mean of a day             |        19 to 33 |        29 to 48 |
| ms a tick, p95 of a day              |        64 to 75 |        70 to 90 |
| ms a tick, slowest (first day)       |       136 (520) |       179 (638) |
| Cities at rest at the turn of a day  |        10 to 16 |         7 to 15 |
| Memory of the world / the process    |   4.7 / 655 MiB |  10.1 / 690 MiB |
| Snapshot: JSON on the tick, its size | 5.7 ms, 2.1 MiB | 8.9 ms, 3.2 MiB |
| Snapshot: gzip off the tick, size    |  43 ms, 0.3 MiB |  60 ms, 0.4 MiB |

**A tenth of the budget.** Against T134.1's "before", 500 ms a tick at 300 cities all awake, the land
with twice today's cities takes 48 ms on its busiest day. The slowest tick of all is the first one,
in which every city plans at once. Beside a full compile and test run the first two days took 44 and
56 ms a tick (p95 101 and 118), the slowest tick 937 ms, again the first.

**The land once it is full.** With every free spot at 240 tiles taken at the start (106 NPC cities, 127
in all, 1,541 residents) a tick takes 58 ms (p95 112) and the world 18 MiB. A grown city costs more:
the year run's world of day 420 (21 NPC cities, 870 residents) takes 33 to 36 ms, so a full land of grown
cities, about 5,000 residents, should come to about 200 ms. That last figure is worked out, not played.

**Making a full world takes 6 to 8 s** in a release build for the seeds 1 to 16, not the half hour of the
TypeScript server and of debug builds, and hardly depends on the number of NPC cities (0.1 s of it before,
0.2 s now), since a region without room is searched once. Seed 5 makes no world with either
set of numbers (#1840).

**What would allow more.** The tick has room; what runs out first is the 50 ms a tick for finding ways.
One village that can't reach the node it picked across the water asks for the same way each tick and
takes 40 of them (#1839): with one such city, in a full land of 118 NPC cities, a tick took 106 ms instead of 58, and
290 ways a day were waited for instead of about ten. With that fixed, 200 or 160 tiles between cities would be the
next step, and big towns that rest (#1832) the one after.

### The world at rest after the review, and a year on the generated land (2026-12-12)

**At rest.** The 132 ms of T134.8 was measured before the review's fixes. Measured again with `resting-*`
(400 ticks after the warm-up) on two saved worlds of 1,000 cities and one of 3,000, in turns with the merge of T134.8 (#1828),
it had become slower: since #1838 a city kept awake on its measured day saw its day ended by what a
traveller of another city took, brought or lost to spoilage near it. Far fewer cities went back to rest,
and a tick of 3,000 cities doubled (#1877). #1891 fixed that. Counts after 415 ticks do not depend on the
machine; the times below were taken beside other sessions' builds (load 12 to 100 %), so compare them only
within a row.

| `resting-*`, 400 ticks                    |            T134.8 (#1828) |            `dev` before #1891 |          `dev` with #1891 |
| ----------------------------------------- | ------------------------: | ----------------------------: | ------------------------: |
| 1,000 cities: resting / measuring / awake |            741 / 27 / 232 |               643 / 154 / 203 |            750 / 47 / 203 |
| 1,000 cities: ms a tick, mean (p95)       |   132 to 174 (178 to 270) |       182 to 218 (254 to 337) |   165 to 199 (228 to 308) |
| 3,000 cities: resting / measuring / awake |       1,460 / 150 / 1,390 |           975 / 1,000 / 1,025 |       1,515 / 309 / 1,176 |
| 3,000 cities: ms a tick, mean (p95)       | 491 to 712 (691 to 1,180) | 989 to 1,014 (1,851 to 1,857) | 568 to 679 (890 to 1,215) |

So a world at rest takes again what it took at T134.8: under the 500 ms of the budget at 1,000 cities, about
it at 3,000, where the slowest ticks (1.2 to 1.8 s) pass the 1,000 ms on a loaded machine as before.

**A year on the generated land.** `bench-land 420 5 1` on `dev` af4ae412 (before #1891): the land of seed 1
with 63 NPC cities, five Players watching their starting cities and giving no orders, 151,200 ticks, release
build at high priority; other sessions worked on the machine at times. Each game day once, after its last
tick, every invariant was checked, and whoever died of hunger was counted.

| game days | NPC cities at the end | residents at the end | ms a tick, mean | worst p95 of a day |
| --------- | --------------------: | -------------------: | --------------: | -----------------: |
| 1–60      |                    63 |                1,002 |              44 |                130 |
| 61–120    |                    67 |                1,246 |              68 |                173 |
| 121–180   |                    69 |                1,584 |              86 |                185 |
| 181–240   |                    77 |                2,085 |             113 |                214 |
| 241–300   |                    80 |                2,726 |             164 |                349 |
| 301–360   |                    81 |                3,542 |             226 |                442 |
| 361–420   |                    83 |                4,547 |             263 |                538 |

- Over the year a tick took 138 ms on average; half the days had a p95 under 182 ms, the worst 538. One
  tick took 1,361 ms (day 307); every other stayed under 1,000 (961 at most).
- The land grows from 63 NPC cities to 83 (all with residents; 104 cities in all) and from 783 residents to
  4,547. Only 0 to 35 cities are at rest at the turn of a day, 10 to 20 over the last 60 days.
- **At the grown size, 4,500 residents, a tick takes 228 to 355 ms (mean of a day, the last 20 days), not the 200 ms worked out
  above for 5,000**: more than the estimate, still under the budget of 500. The world phase (113 ms on
  average over the year, p95 250) and the NPCs (71, p95 158) take most of it.
- 11 residents starved in 4 cities, `npc-soldiers-stand-down` failed on 3 of the 420 days, and 8 towns
  were for a while without anybody holding or going to their town hall (#1892).

### A year-old world, with fewer scans (2026-12-17)

The live world, two days after the release, had 6,900 residents and a median tick of 774 ms. Six questions still went through
every resident, building or node of the world each time they were asked: who works a workplace, its
node, who threatens a caravan, whose gear to mend, the storage at home, whose reach a tile is in. They now
go by what is kept between ticks (`docs/architecture/sim.md`). Two saved worlds of game day 420,
`bench-sim save` (600 ticks, invariants off), two runs each in turns with `dev` d27e3b8a:

| ms a tick, mean of the runs' means | `dev` | fewer scans |
| ---------------------------------- | ----: | ----------: |
| 4,671 residents, the whole tick    |   176 |         131 |
| 4,671 residents, npc               |   110 |          80 |
| 4,671 residents, rest              |    32 |          18 |
| 4,606 residents, the whole tick    |   168 |         121 |
| 4,606 residents, npc               |   102 |          71 |
| 4,606 residents, rest              |    30 |          16 |

Played on for 20 game days, the cities fare as before: 5,006 residents against 5,005 and 4,970 against 4,962, 9 and 0
starved both ways, and about as many cities at rest.

### NPC scripts decide every 4th tick (2026-12-17)

A resident of an NPC city whose order is under way runs their script every `NPC_DECIDE_TICKS` (4)
ticks instead of every tick (`docs/context/npc-cities.md`, Deciding). On the two worlds above
a tick goes from 140 to 113 ms and from 136 to 100 ms (the means of two or three runs each, in turns).

- **A city decides on one tick together,** the cities staggered by their id. A crew's scripts each
  pick the same one of them at random to fetch; staggered by resident, nobody went.
- **At once** decides who has no order, has just been given a task, was struck, defends or answers an alarm.
- **No city rests less for it.** 64 villages and 64 towns founded with different seeds, each alone
  for 120 days, every tick against every 4th: villages rested 52.0 days both ways (the difference
  0.0 ± 0.6), towns 2.5 against 2.3 (−0.2 ± 0.4), with as many residents and buildings.
- **How much one city rests says nothing about a rule.** A first try looked as if villages rested half
  as much: one test's village lost a day, and with it 22 tests that began with its rest. Of 30 villages
  it was the only one whose first rest moved. The tests now begin with one that rests early
  either way (`village_that_rests`), and `villages_rest_a_share_of_their_month` asks many.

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
