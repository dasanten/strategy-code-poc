// The tile card's lines about a building: what it makes, its vein, rally, gear, strangers, a town
// hall, a drifter, trade, repair and tearing down, and whom to Feed (part of `selection-view.ts`).

import { ralliesAt, rallyProblem } from '../../realm/zeal.js'
import { RECIPES, WORKPLACE_SKILL, HOUSING_ROOM } from '../../world/narrowed.js'
import { MAX_WORKERS, recipeGood } from '../../building/building.js'
import { NODE_GOOD, NODE_WORKPLACE } from '@csp/shared-types'
import { hasChoice, recipeFor, teardownWork, madePerDay } from '@csp/lang-wasm'
import { GOODS, isDown } from '../../world/world.js'
import {
  FAR_FROM_STORAGE_GAME_HOURS,
  FOOD_PER_DAY,
  hungerFactor,
  RALLY_PACE,
  TICKS_PER_GAME_HOUR,
} from '@csp/balance'
import { bestWeapon, wornProtection, isArmed, type Geared } from '../../residents/stats.js'
import { richnessFactor } from '../../building/richness.js'
import { factorsOf, outputFactor } from '../../research/own-research.js'
import type {
  Building,
  KnownNode,
  Resident,
  SeenResident,
  Good,
  SeenBuilding,
  DrifterLine,
  VeinWord,
  Stock,
} from '@csp/shared-types'
import { covers, footprintTiles } from '../../building/footprint.js'
import { isRuin } from '../../building/decay.js'
import { aboutTime } from '../../residents/estimates.js'
import { faresKnown } from '../../residents/seen.js'
import { type CardList, type TileCard, type TileThings, tenths } from './tile-card.js'
import { relocatingTo } from '../../residents/relocate.js'

/**
 * What a workplace makes (`CONTEXT.md`: Workplace); at a smithy, what its workers in sight are
 * making (`CONTEXT.md`: Smithy). Its pile shows as a goods grid of its own. With `amounts` on the
 * card (`amountsList`) only what they leave out: what other realms' workers make at a smithy.
 */
export function makesLine(
  b: Building,
  t: TileThings,
  labels: Record<string, string>,
  amounts: boolean,
): string | undefined {
  if (MAX_WORKERS[b.kind] === undefined || !WORKPLACE_SKILL[b.kind]) return undefined
  const label = (g: Good) => labels[g]!.toLowerCase()
  if (hasChoice(b.kind)) {
    const making = new Map<Good, number>()
    for (const r of t.residents ?? []) {
      const o = r.order
      if (o?.kind !== 'workAt' || o.buildingId !== b.id) continue
      // Who the amounts already say what they make for needn't be said again.
      if (amounts && r.owner === t.viewer.realmId) continue
      const recipe = recipeFor(b.kind, o.makes)
      if (recipe) making.set(recipeGood(recipe), (making.get(recipeGood(recipe)) ?? 0) + 1)
    }
    if (making.size === 0) {
      if (amounts) return undefined
      if (b.kind === 'smithy') return 'Makes weapons and armour, nobody at it'
      const goods = (RECIPES[b.kind] ?? []).map((r) => label(recipeGood(r)))
      return `Makes ${goods.join(' or ')}, nobody at it`
    }
    const list = [...making].map(([g, n]) => `${label(g)} (${n})`).join(', ')
    return `${amounts ? 'Others make' : 'Its workers make'} ${list}`
  }
  const good = amounts ? undefined : goodMadeAt(b, t)
  return good && `Makes ${label(good)}`
}

/** How a vein stands, in words (`CONTEXT.md`: Running dry). */
const VEIN_WORDS: Record<VeinWord, string> = {
  plenty: 'plenty',
  thinning: 'thinning',
  nearlyGone: 'nearly gone',
  endless: 'never runs dry',
}

/**
 * A workplace's line for how the vein under it stands (`CONTEXT.md`: Running dry), for whoever
 * works it: "Vein: thinning". Never a number.
 */
export function veinLine(vein: VeinWord): string {
  return `Vein: ${VEIN_WORDS[vein]}`
}

/**
 * The good a workplace makes, as far as the Player knows (`workplaceGood`): on a resource node
 * what the known node under its footprint yields; at a smithy what `makes` names.
 */
function goodMadeAt(b: Building, t: TileThings, makes?: Good): Good | undefined {
  if (b.kind === 'farm') return 'food'
  if (RECIPES[b.kind]) {
    const recipe = recipeFor(b.kind, makes)
    return recipe && recipeGood(recipe)
  }
  const node = nodeUnder(b, t)
  return node && NODE_GOOD[node.kind]
}

/**
 * The Player's Leader at a workplace or site the Player sees (`CONTEXT.md`: Rallying the crew):
 * whether they rally its crew, else why they can't, if they can't. Undefined when the Leader isn't
 * there or it is nowhere to rally.
 */
export function rallyAt(b: Building, t: TileThings): TileCard['rally'] {
  if (!t.rally || !ralliesAt(b)) return undefined
  const leader = t.residents?.find((r) => r.id === t.rally!.leaderId)
  if (!leader || isDown(leader) || !covers(b, leader.x, leader.y)) return undefined
  const rallying = leader.order?.kind === 'rally' && leader.order.buildingId === b.id
  const problem = rallying ? undefined : rallyProblem(b, t.rally.zeal, leader.order)
  return { leaderId: leader.id, rallying, ...(problem ? { problem } : {}) }
}

/** The known node a node's workplace stands on, if the Player knows one under it. */
function nodeUnder(b: Building, t: TileThings): KnownNode | undefined {
  if (!NODE_WORKPLACE_KINDS.has(b.kind) || !t.nodeAt) return undefined
  return footprintTiles(b)
    .map(([x, y]) => t.nodeAt!(x, y))
    .find((n) => n && NODE_WORKPLACE[n.kind] === b.kind)
}

/**
 * How much is being made at a workplace (`CONTEXT.md`: Workplace amounts): a row for each worker of
 * the Player's realm working there, with what they make and how much a game day at their Strength
 * and skill, then a row for the total of each good. Undefined with none of them there. It is the
 * pace while they have what they need; other realms' workers aren't counted, as their stats aren't
 * known. While the realm's Leader rallies the crew there it is the rallied pace (`CONTEXT.md`:
 * Rallying the crew).
 */
export function amountsList(
  b: Building,
  t: TileThings,
  labels: Record<string, string>,
): CardList | undefined {
  if (MAX_WORKERS[b.kind] === undefined || !WORKPLACE_SKILL[b.kind]) return undefined
  const rallied = (t.residents ?? []).some(
    (r) => r.owner === t.viewer.realmId && r.order?.kind === 'rally' && r.order.buildingId === b.id,
  )
  const made = (t.residents ?? []).flatMap((r) => {
    const o = r.order
    if (r.owner !== t.viewer.realmId || o?.kind !== 'workAt' || o.buildingId !== b.id) return []
    const good = goodMadeAt(b, t, o.makes)
    if (!good) return []
    // What the realm knows makes its workers' output more (`docs/context/research.md`).
    const known = outputFactor(factorsOf(t.viewer.realmId), b.kind)
    const factor = richnessFactor(nodeUnder(b, t)?.richness) * known * (rallied ? RALLY_PACE : 1)
    return [{ r, good, perDay: madePerDay(r as Resident, b.kind, good, t.tick ?? 0) * factor }]
  })
  if (made.length === 0) return undefined
  return {
    title: 'Made a game day',
    count: 'with what they need',
    meters: [],
    rows: [
      ...made.map(({ r, good, perDay }) => ({
        id: r.id,
        name: r.name,
        detail: labels[good]!,
        amount: { good, text: tenths(perDay) },
        opens: 'resident' as const,
      })),
      ...GOODS.filter((good) => made.some((m) => m.good === good)).map((good) => ({
        id: `total-${good}`,
        name: 'Total',
        detail: labels[good]!,
        amount: {
          good,
          text: tenths(made.reduce((n, m) => (m.good === good ? n + m.perDay : n), 0)),
        },
      })),
    ],
  }
}

/** The kinds of workplace built on a resource node. */
const NODE_WORKPLACE_KINDS = new Set<string>(Object.values(NODE_WORKPLACE))

/**
 * What a resident has equipped (`CONTEXT.md`: Equipment, Seeing it), in words: what anyone who
 * sees them sees, never the spare gear in their pack.
 */
export function gearText(r: Geared, labels: Record<string, string>): string | undefined {
  const weapon = bestWeapon(r)
  const gear = [...(weapon ? [weapon] : []), ...wornProtection(r)].map((g) =>
    labels[g]!.toLowerCase(),
  )
  if (gear.length === 0) return undefined
  return weapon ? `armed: ${gear.join(', ')}` : `unarmed, with ${gear.join(', ')}`
}

/** The army a resident's order is for, if it is one (`CONTEXT.md`: Army). */
function orderArmy(r: SeenResident): string | undefined {
  return (r.order as { army?: string } | null)?.army
}

/**
 * Several strangers on a tile: each army among them as "Army · 12 soldiers" (`CONTEXT.md`:
 * Soldier, Army), then the rest and how many of them are armed.
 */
export function strangersLines(strangers: SeenResident[]): string[] {
  const armies = new Map<string, SeenResident[]>()
  const rest: SeenResident[] = []
  for (const r of strangers) {
    const a = orderArmy(r)
    if (a) armies.set(a, [...(armies.get(a) ?? []), r])
    else rest.push(r)
  }
  const armed = (rs: SeenResident[]) => rs.filter((r) => isArmed(r)).length
  const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`
  const lines = [...armies.values()].map((rs) => {
    const soldiers = armed(rs)
    const unarmed = rs.length - soldiers
    return `Army · ${plural(soldiers, 'soldier', 'soldiers')}${unarmed > 0 ? ` · ${unarmed} unarmed` : ''}`
  })
  if (rest.length > 0) {
    const n = armed(rest)
    // Anyone in sight sees who is Down (`CONTEXT.md`: Down).
    const down = rest.filter((r) => isDown(r)).length
    lines.push(
      `${plural(rest.length, 'resident', 'residents')} of other realms${n > 0 ? ` · ${n} armed` : ''}${down > 0 ? ` · ${down} Down` : ''}`,
    )
  }
  return lines
}

/**
 * An own or allied city's town hall: its residents, free housing (`CONTEXT.md`: House) and how
 * many game days the Food in its storages lasts them, from what the Player sees of it.
 */
/**
 * A city's residents in sight and its free housing (`CONTEXT.md`: House), as far as in sight, less
 * everyone on their way to live there, as drifters count it (`CONTEXT.md`: Drifter): the children
 * its residents carry and the residents relocating to it. The children are named, as they are
 * not to be seen yet.
 */
export function housingLine(cityId: string, t: TileThings): string {
  const all = t.residents ?? []
  const residents = all.filter((r) => r.cityId === cityId)
  const room = t.buildings
    .filter((b) => b.cityId === cityId && !b.site)
    .reduce((n, b) => n + (HOUSING_ROOM[b.kind] ?? 0), 0)
  const children = residents.filter((r) => r.carrying).length
  const coming = relocatingTo({ residents: all }, { id: cityId }).length
  const free = room - residents.length - children - coming
  const line = `${residents.length} residents · ${free} free housing`
  if (children === 0) return line
  return `${line} · ${children === 1 ? '1 child' : `${children} children`} on the way take${children === 1 ? 's' : ''} a place`
}

export function townHallLines(cityId: string, t: TileThings): string[] {
  const lines = [housingLine(cityId, t)]
  const days = foodDays(cityId, t)
  if (days !== undefined) lines.push(foodDaysLine(days))
  return lines
}

/**
 * The town hall's Food outlook (`CONTEXT.md`: Food outlook): how many whole game days the Food in
 * a city's storages lasts its residents, from what the Player sees of it. Undefined while none
 * of them is seen to eat.
 */
export function foodDays(
  cityId: string,
  t: Pick<TileThings, 'residents' | 'buildings' | 'tick'>,
): number | undefined {
  const residents = (t.residents ?? []).filter((r) => r.cityId === cityId)
  const food = t.buildings
    .filter((b) => b.cityId === cityId && !b.site && b.kind === 'storage')
    .reduce((n, b) => n + (b.stock?.food ?? 0), 0)
  const perDay = residents
    .filter(faresKnown)
    .reduce((n, r) => n + FOOD_PER_DAY * hungerFactor(r, t.tick ?? 0), 0)
  return perDay > 0 ? Math.floor(food / perDay) : undefined
}

/** The Food outlook's words: "Food for 8 game days". */
export function foodDaysLine(days: number): string {
  return days < 1
    ? 'Food for less than a game day'
    : `Food for ${days} game ${days === 1 ? 'day' : 'days'}`
}

/**
 * Whether drifters come to the city the Leader lives in (`CONTEXT.md`: Drifter, Drifters on the
 * city card): one on the way, about how long until the next (Estimates), or why none comes.
 */
export function drifterLine(line: DrifterLine, tick: number): string {
  switch (line.state) {
    case 'onTheWay':
      return 'A drifter is on the way'
    case 'coming':
      return `Next drifter in ${aboutTime(Math.max(0, line.at - tick))}`
    case 'none':
      return `No drifters come: ${DRIFTER_WHY[line.why]}`
  }
}

const DRIFTER_WHY: Record<Extract<DrifterLine, { state: 'none' }>['why'], string> = {
  noFreeHousing: 'no free housing',
  noFoodSurplus: 'no food surplus',
  realmTooBig: 'the realm is too big',
}

/**
 * Whether the building is where the Player trades with a Trade Org warehouse or an NPC city
 * (`CONTEXT.md`: Warehouse prices, Trading with an NPC city, Trade section), with prices they are
 * shown: a warehouse but one inside the HQ's inner ring, or a storage of an NPC city that doesn't refuse them (`npcCityRefuses`). Or
 * its stable with horses it lists, or of the Player's standing in it (`CONTEXT.md`: Horse market).
 */
export function tradesHere(
  b: Pick<SeenBuilding, 'kind' | 'prices' | 'innerRing'> & { id?: string },
  city: TileThings['cities'][number],
): boolean {
  if (b.kind === 'warehouse') return (b.prices?.length ?? 0) > 0 && !b.innerRing
  if (b.kind === 'stable') {
    const here = (h: { stableId: string }) => h.stableId === b.id
    return !city.refuses && ((city.horses ?? []).some(here) || (city.horsesToSell ?? []).some(here))
  }
  return (
    b.kind === 'storage' &&
    city.realmId === null &&
    !city.tradeOrg &&
    !city.refuses &&
    (city.trade?.length ?? 0) > 0
  )
}

/** What an NPC city's stable that trades (`tradesHere`) does for the Player, for its tile's card. */
export function horseTradeLine(b: { id: string }, city: TileThings['cities'][number]): string {
  const here = (h: { stableId: string }) => h.stableId === b.id
  const sells = (city.horses ?? []).some(here)
  const buys = (city.horsesToSell ?? []).some(here)
  return sells && buys
    ? 'Buys and sells horses here'
    : buys
      ? 'Buys horses here'
      : 'Sells horses here'
}

/** A ruin's repair rebuilds it (`CONTEXT.md`: Ruin): the card's button says so. */
export function rebuildOf(b: Building): { rebuild?: true } {
  return isRuin(b) ? { rebuild: true } : {}
}

/** How far tearing a building or site down has come (`CONTEXT.md`: Tearing down). */
export function teardownLine(b: Building): string {
  const work = teardownWork(b)
  const done = work > 0 ? Math.min(100, Math.floor(((b.teardown ?? 0) / work) * 100)) : 100
  return `Being torn down · ${done}% done`
}

/** Whom a resident can Feed on a tile, from its card: anyone Down but them, then the horses. */
export function feedTargets(
  card: Pick<TileCard, 'downHere' | 'horsesToFeed'>,
  actor: Pick<Resident, 'id'>,
): { id: string; name: string; x: number; y: number; horse?: true; down?: true }[] {
  const down = card.downHere?.filter((r) => r.id !== actor.id) ?? []
  const horses = card.horsesToFeed?.map((h) => ({ ...h, horse: true as const })) ?? []
  return [...down, ...horses]
}

/** How the Feed block names whom to Feed: a horse says so, and says when it is Down. */
export function feedTargetLabel(t: { name: string; horse?: true; down?: true }): string {
  if (!t.horse) return t.name
  return t.down ? `${t.name} (horse, Down)` : `${t.name} (horse)`
}

/**
 * Who works a workplace, as the first line of its card (`CONTEXT.md`: Holding a workplace): a
 * workplace has no owner, so the card names the realms whose residents work it, "Worked by
 * Ashford", or "Nobody works it". Its crew are those in sight working it and the Player's own whose
 * script works it while they are away (`crewList`).
 */
export function workedByLine(b: Building, t: TileThings): string {
  const owners: string[] = []
  for (const r of t.residents ?? []) {
    const works =
      (r.order?.kind === 'workAt' && r.order.buildingId === b.id) ||
      (r.order?.kind === 'research' && r.order.buildingId === b.id) ||
      r.script?.params?.workplace === b.id
    if (works && r.owner && !owners.includes(r.owner)) owners.push(r.owner)
  }
  if (owners.length === 0) return 'Nobody works it'
  const name = (realmId: string) =>
    realmId === t.viewer.realmId
      ? (t.realmName ?? 'your realm')
      : (t.realms?.find((x) => x.realmId === realmId)?.realm ?? 'another realm')
  const names = [...new Set(owners.map(name))]
  const listed =
    names.length === 1 ? names[0]! : `${names.slice(0, -1).join(', ')} and ${names.at(-1)!}`
  return `Worked by ${listed}`
}

/**
 * How far a workplace or site lies from the realm's nearest storage (`CONTEXT.md`: Storage): the
 * trip there on foot, "Trip to the nearest storage: about 3 min (12 game hours)", and beyond
 * `FAR_FROM_STORAGE_GAME_HOURS` a storage beside it suggested. None without a storage of the realm.
 */
export function tripHomeLines(ticks: number | undefined): string[] {
  if (ticks === undefined) return []
  const trip = `Trip to the nearest storage: ${aboutTime(ticks)}`
  if (ticks <= FAR_FROM_STORAGE_GAME_HOURS * TICKS_PER_GAME_HOUR) return [trip]
  return [trip, 'Far from a storage: a storage built beside it saves the walks home']
}

/**
 * Under a workplace's pile, what its Food is when it makes none (`CONTEXT.md`: Crew food): the
 * crew's meals, brought by the carrier from the storage. Undefined elsewhere and with no Food.
 */
export function pileNote(b: Building | undefined, goods: Stock, t: TileThings): string | undefined {
  if (!b || MAX_WORKERS[b.kind] === undefined || !WORKPLACE_SKILL[b.kind]) return undefined
  if (!((goods.food ?? 0) > 0) || goodMadeAt(b, t) === 'food') return undefined
  return 'Its Food is the crew’s: their meals, brought from the storage.'
}
