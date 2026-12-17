# The simulation: a map of `csp-sim`

Where things are in the simulation crate (`crates/csp-sim`) and the order a tick runs them in. It
points to code; each module's own header says the rest. Terms are `CONTEXT.md`'s. Checked by
`crates/csp-sim/tests/sim_map.rs`: every module of `src/lib.rs` is named here, and the two tick
lists name every step `step_world` and `step_rest` call, in their order.

## The crates

- `csp-shared`: the world's data (`src/world/`), balance numbers (`src/balance/`, ADR 0030),
  terrain helpers and the wire protocol. Plain serialisable data, no rules. `WORLD_FORMAT_VERSION`
  is in `src/world/world_format.rs`.
- `csp-sim` (this map): every rule. Pure over `csp-shared` data, no I/O.
- `csp-server`: the I/O shell. The loop (`server.rs`) calls `run_tick` and does the phases after
  the world's (territory, sight, broadcast, save); HTTP (`app.rs`), WebSocket (`realtime.rs`),
  what each client was sent (`sync.rs`), SQLite (`db/`), saves (`saves.rs`), save migrations
  (`world_format.rs`, ADR 0006), `csp-admin` and the bench binaries (`src/bin/`).
- `csp-lang`: the script language: lexer, parser, checker, interpreter with a step budget.
- `csp-lang-wasm`: the checker and the client's copy of the rules built to WebAssembly for the
  client (`packages/lang-wasm`); what may go in it is `docs/wasm-rules.md`.

## From a request to a change (ADR 0002)

1. A Player's request arrives over the WebSocket (`csp-server/src/realtime.rs`) as an
   `OrderRequest`. `orders.rs` finds its kind (`order_kinds`, built from each kind's `OrderMeta`
   in `order_meta.rs`), checks it (`validate`) and queues it.
2. At the start of the next tick (`TickPhase::Orders`) the queue applies every order: `apply` only
   sets order state, plain data on the resident (`ResidentOrder`, `running.rs`), or on an army or
   realm. Queues (`queues.rs`) and scripts (`script_runner.rs`) run next and give orders the same
   way; a script asks for an order through its `ScriptAction` (`script_actions.rs`).
3. In the world step each rule's `request_*` turns the order state into actions and its
   `resolve_*` carries them out and changes the world (the tick order below).
4. How to add an order kind, a building, a good or a vessel: `docs/adding-content.md`.

Elsewhere: read-only queries the API, sight and the client share are `queries/`; the invariants
(ADR 0004) are `invariants/` (one file per area) and run in `run_tick`; NPC cities act through
orders like Players (`npc_behaviour.rs`, `npc_plan.rs`); saves and migrations are `csp-server`'s.
The frozen TypeScript output the parity tests read is `fixtures/`; never edit it.

## The tick

`tick.rs`'s `run_tick` runs the phases (`TICK_PHASES`): Orders, Queues, Scripts, World,
Invariants; the server then runs Territory, Sight, Broadcast and Save. World is `step_world`
(`world.rs`), timed in four parts: Npc, Walking, Rest and LastSeen. "Needs" says what a step relies
on having run before it, where the code says so; otherwise it is unknown.

### What is awake

`awake` (`src/awake.rs`, ADR 0049) keeps the one index of the residents, horses, buildings, piles and
cities that are awake. A step that goes through all of a kind to do something with each goes through
it: `for r in awake::residents(world)`, or `for i in awake::resident_indices(world)` where it changes
them (`&mut world.residents[i]`); the same for `horses`, `buildings`, `piles` and `cities`. Order and
positions are the world's. Finding one by its id needs nothing: `world_index::resident_by_id` and
`resident_index` (no map of every id built for a tick). What rests is what the resting cities list.

A scan that must see what rests too reads the list itself and says why in a comment `// all: <why>`,
on the scan or right above its function. `tests/awake.rs` fails on any other scan; it also lists, each
with its reason, the directories (`WHOLE`) and files (`QUESTIONS`) that read the world whole, but for
their functions named `step_`, `request_`, `resolve_` or `run_`, which always say it themselves. The
reasons are of a few sorts: who stands near, sees, owns or works something (a resting resident still
does); what is tied to something that is gone (orders on it, empty piles); a city's own storages and
walls while it plans; a change that reaches all it is about (a capture, an heir); world generation.

### What is kept between ticks

A building or resident changes far less often than it is asked about, so what is worked out from the
world's lists is kept in thread-local lookups until it changes (T134.8). They are never saved, and hold
places in the lists, never the world. Each says which world it was read from: `WorldState::which` is
another number for every world created, loaded or cloned, and is in every `list_stamp`, so a lookup is
never told of another world and nothing has to be cleared on a restore. Ask them instead of going through a list:

| Asked for                                                         | Where                                                                                                               |
| ----------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| One resident, building, pile, horse or node by its id             | `world_index::resident_index`, `building_index`, `pile_index`, `horse_index`, `node_index`                          |
| A city's buildings, with its workplaces, or of some kinds         | `world_index::buildings_of_city`, `buildings_and_workplaces`, `buildings_of_kinds`                                  |
| The construction sites                                            | `world_index::sites`                                                                                                |
| A city's or a realm's residents                                   | `world_index::residents_of`                                                                                         |
| What stands on, over or near a tile                               | `world_index::building_indices_on`, `building_indices_covering`, `building_indices_near`, `sight::buildings_around` |
| Whose reach or area a tile is in                                  | `resting::reaches::kept`                                                                                            |
| The nodes that yield a good, or the one on some tiles             | `world_index::nodes_of_good`, `node_on`                                                                             |
| Who stands near a tile or a city, in a step in which nobody moves | `crowd::near`, `in_area`, after `crowd::hold`                                                                       |

One added or removed shows by itself. **A step that changes one in place says so**, by the call in the
table; debug builds compare every kept answer with the list and panic with the name of the call.

| Changed in place                                                            | Call                                   |
| --------------------------------------------------------------------------- | -------------------------------------- |
| A building's city, place or kind                                            | `world_index::forget_building_lookups` |
| What a building is to a reach: finished, ruined, rebuilt, on a city's books | `resting::reaches::places_changed`     |
| A resident's city or realm                                                  | `world_index::residents_moved`         |
| Where somebody stands, by an order given while `crowd::hold` lasts          | `crowd::moved`                         |

What is larger than a lookup is brought up to date around what changed, not worked out again:
the cities' shapes (`cities::update_city_membership`: the buildings chained to the one that came or
went), the walls (`WallMap::bring_to`), the
reaches (`Reaches::follow`), the tiles built on (`placing`), the territory (`territory::TerritoryTracker`), the Region map
(`RegionIndex::bring_to`) and what is awake (`list_follower`, `awake`). Each has a test or a debug check
that it comes to the same as from the start.

### A city's measured day and its rest

`resting` (`src/resting.rs`, ADR 0049) keeps in `WorldState::city_rests` which cities measure a game
day and which have a measured day to rest on; a city in no entry is awake. `resting::home` says who
is at home (`AtHome`) and who travels (`under_way`, `set_to_leave`: whoever was sent out does from that
moment, with the horse and carriage they take along, in the reach or not), which cities are left alone
(`kept_up`, asked at the turn of a day, which says why another is kept awake) and which something
came up in (`stirred`, each tick). One of a city's people going Down out of its reach ends its day, so
that it has one in full to send somebody; after that they keep it awake only while somebody is on the
way to them.

Nobody who sets out or comes home ends the day. `resting::goings` looks at the people, horses and
carriages of the cities whose day is measured or kept at the end of each tick (`look`) and has the day go
on as if whoever left had been gone, or whoever came had been there, since it began (`Goings::step`): the
Food they ate, or would have eaten, is put right, and so is the Food they take along for their way
(#1849). `Goings::ended` finds what does end it: other goods a traveller takes from the city or brings
to it, and somebody born, dead or joined. `Goings::lost` finds the resting cities that lost one of
their people out in the land (dead, or another city's now), and they wake (#1842). A city whose day is over while
one of its own is still on their way out waits for them on it (`visits::visited`).

`resting::measure` counts what a city holds (`CityCount`) at both ends of the day; the difference is
the day's result (`MeasuredDay`). What a crew still gathers on its workplace's pile is counted as come
home, and noted in `MeasuredDay::loads`: as the days are added, `resting::loads` leaves it on the pile
until it is a full load, and brings home what was in somebody's hands, as played in full (#1837). `Scratch::reaches`
keeps the cities' reaches: a step that changes in place what a building is to them (finished, ruined,
rebuilt, on a city's books) calls `resting::reaches::places_changed`. Debug builds check that.
`resting::research` counts the work its Academies' scholars put in (`CityCount::research`), adds it
by the day and ends the rest the day before a level would be finished.

A day that nothing was otherwise in (`measure::otherwise`) sends its city to rest: `rest` is the one way in, and
**`resting::wake(world, scratch, city, why)` the one way out**, whatever the cause (`Why`). A cause
that leaves the measured day true (`Why::keeps_the_day`) keeps it (`CityRest::Measured`), and
`back_to_rest` sends the city to rest on it again once it is left alone; after any other the city is
measured anew. What rests is listed in `Resting` and gone from the awake index; each game day
`resting::days::add` adds the day's result, and on waking the part of a day gone by; what fades at
its planning passes (threats, danger places) fades on waking for the passes it missed
(`asks::fade_while_resting`), and the stance its next first pass of a day would pick is among what
it `asks`.
`resting::until` works out, as a city goes to rest, the tick its day holds until; it looks at the
days ahead with the result added (`days::in_days`) and asks `resting::asks` whether the city would
decide otherwise then. What it asks is what the plan goes by now, so a city with an NPC plan goes to rest only in a step its plan passed in (`plan_behind`): at the turn of the day it waits on its day for the next pass (`waits_for_its_plan`, #1899), and a rest begun otherwise (an older save, `rest_left_alone`) wakes for that pass (`Why::Plans`) and goes back to rest on the same day unless the pass shared out its hands anew. **A new rule that makes an NPC city decide something new, or a resident stop
what they do, belongs in `asks` or `until`; a new counter that goes on by the tick (like a pair's
breeding) belongs in `CityCount`, `days::add` and, if something comes of it, `until::next_event`.** Decay and spoilage go on for what rests in their own
steps. What changes a city from outside goes through
`resting::changes`, which wakes it before the change is made: `changes_of` says it for every order
kind, the server calls `script_edited`, `directive` and `changed` for what it changes between
ticks, `weeks_paid` wakes whom a mercenary contract's week is paid from or into,
`npc_founding::wake_founding_mothers` the city whose founding party leaves it for its daughter,
`npc_founding::wake_for_scouts_home` the one a scout called home for such a party comes back to, and
`child_on_the_way` the city of a pair one of whom starts carrying while the other is out in the land. The invariant `resting-city-untouched` finds a rule that forgot. Whoever
of a resting NPC city is out in the land is awake, and `run_city` goes on steering them tick by
tick; only the planning pass waits. A test that compares tick for tick plays its cities awake:
`scratch.rest.all_awake`.

**Whether a rested city fares as one played in full** is measured by `resting::shortcut` (tests
only): `sample` plays one city of any world from its save at rest and in full, side by side, and
says how far apart they come out as a share of the tolerance (T134.4); over 1 is a finding. The
random runs and the year run use it, and `resting::census`, which counts city-days at rest, wakes
and what keeps cities awake, by kind of city.

**Visitors** are `resting::visits`. Walking notes who takes a step, and after each fine step `met`
wakes the resting cities (`Why::Traveller`) that one of them is in or within `REST_WAKE_MARGIN` of
(`Reaches::cities_near`), so before they strike or touch anything; whoever is on their own city's
land comes to no other city (`Comes::to`). Whoever got there otherwise is
found at the tick's end (`home::stirred`). A visit leaves the measured day true until a visitor's
goods change other than by a meal of their own, in another city's reach or as their Food spoils
at the end of a day (`Visits::touched`), a blow falls (`struck`), or the
city's people do (`goings`); on the way back to rest `measure::still_holds` asks for the same
buildings, people and jobs. **Something new a visitor does that moves no goods of theirs and strikes
no blow has to wake the city with `Why::Changed` itself.**

### `step_world`

1. `equipment::settle_all`: gear picked up or put down outside a tick fills or empties its slot.
2. `new_sight_phase`: what the scripts saw is gone.
3. `step_survival`: hunger, eating, Down, dying.
4. `step_horses`: horses' hunger, health, Down and dying.
5. `step_spoilage`: Food spoils.
6. `step_stock_floor`: the stock floor tops up.
7. `zeal::step_zeal`: every Player's Zeal fills.
8. `step_caravans`, `step_traders`: the Trade Organization's caravans and wandering traders.
9. `npc_founding::wake_founding_mothers`, `npc_founding::wake_for_scouts_home`, `step_npc_defence`:
   a resting city whose founding party becomes its daughter's in this tick wakes, and one a scout
   called home for its party comes back to (before `step_scouts` ends their trip); posts and the HQ send their armed after attackers, NPC
   cities keep their soldiers. Needs: before anyone's soldiers are counted.
10. `npc_hunts::step_npc_hunts`: NPC cities send soldiers after thieves.
11. `npc_take_node::step_npc_take_nodes`: taking a node a city lacks.
12. `resting::changes::weeks_paid`, `npc_acting_first::step_npc_acting_first`: the cities a week
    of mercenaries is paid from or into wake; seeking allies and mercenaries. Needs: before the
    Trade Org army answers offers (step 14).
13. `npc_retaliate::step_npc_retaliate`: turning on those who hurt them.
14. `step_trade_org_army`: the HQ's soldiers.
15. `step_npc_hire`: hiring from an NPC city; the lent gear goes to the scratch.
16. `equipment::settle_all`: gear handed out with lent soldiers is theirs.
17. `step_punishments`: the Trade Organization punishes.
18. `step_npc_cities`: every NPC city's planning pass and orders (`npc_behaviour`).
19. `equipment::settle_all`: so scripts see the slots the cities filled.
20. `run_npc_scripts`: the NPC residents' scripts; one whose order is under way decides every
    `NPC_DECIDE_TICKS` ticks.
21. `keep_down_still`: an order the cities gave someone Down ends.
22. `step_moves_and_fights`: `FINE_STEPS` times (`fine_steps`, ADR 0049), everyone walks at most a
    tile (the Walking part; nobody moves without it) and then fights, the list below.
23. `step_rest`: everything else, the list below.
24. `new_sight_phase`: sight is worked out again, now that everyone moved.
25. `step_last_seen`, `new_veins::reveal_new_veins`: Last seen, then new veins come into sight.
26. `step_riders`, `step_passengers`: riders and passengers who lost their mount or carriage get
    off.
27. `siege::step_siege_machines`: a machine's crew is who is with it now. Needs: everyone moved.
28. `keep_down_still`: an order a fight or army gave someone Down ends.
29. `equipment::settle_all`: last, after everything that moved goods this tick.
30. `wear::settle_wear`: worn pieces stay with the units still kept.
31. `resting::step_resting`: the days that are over are added to the resting cities; those whose day
    holds no longer, something came up in or a Player watches wake; at the turn of a day measured
    days end, their cities go to rest and others begin (above). Last of what a tick does to the world.
32. `settle`: the orders scripts wait on (`scratch.waiting`).

### `fight`

Each of the `FINE_STEPS` fine steps of `step_moves_and_fights` (`fine_steps.rs`), once everyone
walked and woke the resting cities they came to (`resting::visits::met`).

1. `step_relocating`: relocating residents who reached their new city move in.
2. `lent::drop_orders_against_lender`: a lent resident never acts against the city that lent them.
3. `equipment::settle_all`: what the scripts moved is equipped before blows are struck.
4. `request_strikes`, `resting::visits::struck`, `resolve_strikes`: combat. Whoever is struck at
   rest wakes with their city before the blow falls.
5. `siege::resolve_ram_strikes`, `cities::update_city_membership`: rams strike; membership is
   worked out again if something broke.
6. `siege::resolve_catapult_shots`, `cities::update_city_membership`: catapults throw.
7. `wall_walk::fall_from_broken`: whoever was up on a broken tile falls. Needs: steps 4–6.
8. `request_climbing`, `resolve_climbing`: climbing over walls.

### `step_rest`

1. `explore_food::put_back_explore_food` (Food left over from exploring goes back into a storage
   of the resident's own they stand at, so a fetch there has the room), then `request_carrying`,
   `request_storing`, `request_hauling`, `request_water_hauling`, `request_road_materials` (what a
   builder or line builder carries goes into their site), `convoy_loading::loading`,
   `resolve_carrying_on`: every take and put, resolved together; which caravans and traders are at
   it is asked before.
2. `haul_on`: haulers, caravans and traders (`convoy_loading`) load and unload by hand in the
   tick's other fine steps too.
3. `equipment::settle_all`: gear picked up or put down fills its slot at once.
4. `step_feeding`: reviving and feeding horses.
5. `equipping::step_equipping`: gear swapped or taken off. Needs: before anything counts gear.
6. `resolve_payments`: mercenary contract payments.
7. `resolve_purchases`: buying a city.
8. `resolve_trades`: trades with the Trade Organization and NPC cities.
9. `resolve_offers`: offers accepted.
10. `resolve_buy_offs`: buy-offs of admin directives (recorded for the invariant).
11. `resolve_debt_payments`: Trade Org debt paid.
12. `rally::end_rallies`: a rally ends before anyone works if the Leader left. Needs: before work.
13. `request_building`, `resolve_building`: work on construction sites.
14. `request_tearing_down`, `resolve_tearing_down`, `count_wrecked`: tearing down; what the Trade
    Org army wrecked counts against a debt.
15. `repair::request_repairing`, `repair::resolve_repairing`: repairs.
16. `request_work`, `resolve_work`: work at workplaces.
17. `rally::drain_rallies`: the Zeal of each crew rallied this tick drains. Needs: work done.
18. `new_veins::step_new_veins`: a node that ran dry has a new one elsewhere. Needs: work done.
19. `gathering::request_gathering`, `gathering::resolve_gathering`: gathering by hand. Needs:
    after new veins, so no node can come up on a gatherer's tile this tick.
20. `step_teaching`, `step_training`, `research::step_research`: training grounds; scholars at
    Academies (`docs/context/research.md`).
21. `request_breeding`, `resolve_breeding`: breeding horses.
22. `request_births`, `resting::changes::child_on_the_way`, `resolve_births`: pairing and children; the
    city of a pair that starts carrying wakes first.
23. `tick += 1`: the tick turns.
24. `repair::step_decay`, `repair::trade_org_repairs`: decay at the turn of the day.
25. `gathering::step_patches`: patches grown back leave the list.
26. `ruins::step_ruins`, `rally::end_rallies`: a building with no condition left is a ruin; old
    ruins collapse; a rally at a workplace that just fell to ruin ends with the tick.
27. `step_aging`: growing up and dying of old age.
28. `answer_demands`: demands answered.
29. `step_alliances`: one tick of alliances.
30. `step_captures`: occupying town halls, capturing cities.
31. `step_refill`: refilling at outpost storages.
32. `step_directives`: admin directives.
33. `step_crimes`: crimes noted, news spreads.
34. `step_contracts`: mercenary contracts run and end.
35. `step_demands`: demands' deadlines.
36. `step_standing`: standing follows known crimes.
37. `step_debts`: Trade Org debt.
38. `step_persuasion`: persuading a city.
39. `step_armies`: armies.
40. `heir::lapse_heirs`: an heir who no longer qualifies lapses. Needs: cities, contracts and the
    alliance army changed hands this tick (steps 29–39).
41. `drifters::step_drifters`: drifters join or set out. Needs: births, captures and ruins.
42. `step_outsiders`: who came into a City area. Needs: everyone moved, nobody changes sides
    after.
43. `step_workplace_settings`, `npc_founding::end_stale_mother_fetches`: settings of buildings and
    realms that went are dropped; a daughter's builders stop fetching from a mother who no longer
    supplies it. Needs: buildings finished, captures and ruins.
44. `step_offers`: offers follow what this tick took from their storages.
45. `persuasion::step_outweighed`: who outweighs each NPC city. Needs: nothing else changes after
    (ADR 0033).
46. `npc_threat::step_threat`: threat from the armed residents NPC cities see.
47. `npc_stance::step_stances`: stances, at the first pass of each game day.
48. `npc_demands::step_npc_demands`: NPC demands.
49. `wall_walk::step_wall_walk`: who is up on a wall walk. Needs: walls broke and changed hands
    and residents moved this tick.

## The modules, by area

**World and land.** `terrain_gen` (the map from a seed), `land` (mainland and islands), `regions`
(heartlands, frontier; `regions::gaps` opens the ways between them, `regions::joining` keeps the mainland joined or refuses the seed), `region_map` (its invariant), `land_sites` (where the Trade Organization
and NPC cities stand), `starting_sites` and `player_start` (where a new Player starts),
`node_gen` (resource nodes at creation), `placing` (which tiles footprints cover), `random`
(seeded numbers, bit for bit the TypeScript's), `names` (game-given names), `world` (creating
a world, the tick order), `world_index` (lookups kept between ticks: above),
`list_follower` (what came and went in a list), `crowd` (who stands near a place), `awake` (what the tick plays: What is awake, above), `tick` (`run_tick`, phases,
`Scratch`, tick health).

**Resources and goods.** `work` (the work-at order), `gathering`, `veins` (running dry),
`new_veins`, `vein_stands` (how a vein stands, in words), `spoilage`, `stock_floor`,
`goods_made` (goods that came into the world this tick, for the invariant), `holders` (where
goods are kept, by position), `carrying` (take and put), `storing` (store and fetch),
`errands` (a fetch from the card that returns the resident to their work, run at the end of
`apply_waiting`), `goods_on_the_way` (what the top bar shows on workplace piles and carried),
`hauling` and `water_hauling` (haul routes), `loading` (a ship at its haven), `transfers`
(between realms), `deliveries`.

**Building.** `building` (construction sites), `teardown`, `repair` (decay and repairing),
`ruins`, `road_line` (road or wall along a line), `walls` (walls and gates for the path search),
`gates` (the gate order), `city_layout`, `workplace_settings` (ADR 0020).

**Organizations and territory.** `cities`, `starting_city`, `territory` (once a game hour, never
saved), `alliances`, `buying` (buying a city), `capture`, `relocating`, `renaming`, `waypoints`,
`resting` (a city's measured day and its rest), `outsiders` (who is in a City area), `alarms` (ADR 0028),
`events` (realm logs).

**The Trade Organization.** `trade_org` (the HQ's layout), `hq_growth`, `hq_fall`,
`trading_posts`, `caravans` (`caravans::walk_on`: a crew whose horse is Down walks on for Food; `caravans::food`: the Food it takes on board at the ends of its way),
`traders` and `trader_stops` (wandering traders), `trading` (buy,
sell, swap, horse market), `offers` (offers and direct offers), `trade_org_army`,
`trade_org_buying`, `trade_org_punishment`, `trade_org_debt`, `trade_org_wrecks`,
`trade_org_takes`, `supply_wagons`, `directives` (admin directives), `directive` (their queries).

**NPC cities.** `npc_cities` (coming to be), `npc_behaviour` (their tick), `npc_plan` (the
planning pass, ADR 0016), `npc_scores` (what a job is worth), `npc_chain` (what the reserve is
short of), `npc_piles` (goods on the ground it has fetched), `npc_supply`, `npc_coins`,
`npc_growth`, `npc_founding`, `npc_roads`, `npc_scouts`,
`npc_trader`, `npc_escort`, `npc_stable`, `npc_revive`, `npc_repair`, `npc_mending`, `npc_research` (its Academy, scholars and topic),
`npc_inner_wall`, `npc_stone_walls`, `npc_towers`, `npc_training`, `npc_posts`, `npc_patrols`,
`npc_defence`, `npc_hire`, `lent` (lent residents and their lender), `temperament`, `npc_stance`,
`npc_threat`, `npc_acting_first`, `npc_retaliate`, `npc_hunts`, `npc_take_node`, `npc_demands`.

**Military.** `combat`, `defence` (defence scripts, ADR 0015), `equipment` and `equipping`
(ADR 0038), `wear`, `mending`, `armies`, `siege` (rams and catapults, ADR 0037), `climbing`,
`wall_walk` (ADR 0036), `fine_steps` (moving and fighting a tile at a time, ADR 0049), `contracts` (mercenary
contracts).

**Crime and reputation.** `crimes`, `standing`, `persuasion`, `stealing`, `demands` (ADR 0024).

**People and residents.** `leader`, `heir`, `zeal`, `rally` (ADR 0042), `residents`, `aging`,
`survival`, `reviving`, `pairing`, `walk_home` (a carrier or builder left outside the city area
walks back in, #1914), `drifters`, `teaching`, `training`, `research` (Academies, scholars and what a realm knows; `research::effects`, the factors known topics give the rules,
`docs/context/research.md`), `explore_food` (an
explorer's Food, put back once home), `creative` (creative mode's actions, ADR 0043).

**Transport and water.** `horses`, `horse_grant`, `breeding`, `riding`, `driving`, `passengers`,
`rowing`, `sailing`, `walking` (walk, drive and ride along paths), `pathfinding` (an ask that found
no way is answered at once until a road or wall changes), `walk_time`
(rough times and Food for a way).

**Sight.** `sight` (what each side sees), `last_seen`, `explored` and `explored_edge`
(explored terrain), `mirror` (the client's world built from what it was sent, ADR 0045).

**Orders, queues and scripts.** `orders` (kinds, queue, apply), `order_meta` (what a kind says
of itself), `order_sender` (who may order whom), `running` (what a running order answers),
`queue`, `queue_tree` and `queues` (queues, ADR 0032), `conditions` (Wait until, If, Repeat
until), `scripts` (a script that can run), `script_runner` (by subject: `orders` that start a
script, the `task` order, `waiting`, `run` (every script once a tick), `npc` (NPC cities' default
scripts), `invariants`), `script_bindings` (the API bound for a run, by the area of the API it
serves: `values` (answers through their views), `args`, `seen`, `query`, `resident_query`,
`actions`, `globals`, `irregular`), `script_api` (the API's names and step costs), `script_actions`, `script_tables` (what a
script sees, one module per table), `script_views` (ADR 0011), `script_check`, `script_params`,
`script_log`, `script_deps` (stand-ins for rules not ported yet), `default_scripts`.

**Reading the world.** `queries` (read-only queries the API, sight and the client share), `views`
(views the client imports), `admin_map` (the admin map's world), `invariants` (ADR 0004).

**Tests and fixtures.** `fixture_ages` (fixtures aged by today's rules), `goods_deps` (what the
goods rules call in other modules), and, test-only, `test_support`, `test_world`,
`game_test_world`, `movement_test_world`, `realm_test_world`, `npc_test_world`, `npc_slow` (the
slow NPC runs), `random_orders` (the random-order run: a request of every order kind, made in
`generators.rs`, to `world.rs`'s world with what each kind needs, some residents running queues
and default scripts, every invariant after every tick, a failure shrunk to a replay file of its
fewest orders, `replays/` the replays kept as regression tests; ADR 0048),
`poc_tests`, `stone_upgrade_tests`.
