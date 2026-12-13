// The lists and lines a tile's card shows about a building's people and horses: training, crew,
// who is on the way, goods, a stable's food and foals, strangers (part of `selection-view.ts`).

import {
  BUILD_MATERIALS,
  BUILD_WORK,
  WORK_OUTPUT_PER_DAY,
  WORKPLACE_SKILL,
} from '../../world/narrowed.js'
import { MAX_WORKERS, teacherAt, traineesOf } from '../../building/building.js'
import { NODE_GOOD, NODE_WORKPLACE } from '@csp/shared-types'
import {
  keptBreeding,
  horseAgeInYears,
  trainingCeiling,
  subjectValue,
  stockWeight,
} from '@csp/lang-wasm'
import { GOODS, isDown } from '../../world/world.js'
import {
  HORSE_FOOD_PER_DAY,
  HORSE_HUNGRY_SHARE,
  horseFoodFactor,
  MAX_HEALTH,
  MAX_HUNGER,
  STABLE_FEED_DAYS,
  TICKS_PER_GAME_DAY,
} from '@csp/balance'
import { carriageOfResident, horsesToHitch } from '../../transport/carriages.js'
import { STABLE_BREED_TICKS, breedersAt } from '../../transport/horse-rules.js'
import { richnessFactor } from '../../building/richness.js'
import type {
  Richness,
  Building,
  CarriageHorse,
  CarriagePlace,
  KnownNode,
  Resident,
  Stock,
  SeenResident,
  GoodsPlace,
  GoodsWanted,
  Horse,
  SeenHorse,
  Good,
} from '@csp/shared-types'
import { covers } from '../../building/footprint.js'
import { aboutTime } from '../../residents/estimates.js'
import type { Relationship } from '../../ui/theme.js'
import { BUILDING_NAMES } from '../../map/palette.js'
import { horseFaresKnown } from '../../residents/seen.js'
import { FEED_HORSE_HINT, horseDownLine, horseNeed } from '../../transport/horses-view.js'
import {
  type CardList,
  FARES_METERS,
  RELATIONSHIP_NAMES,
  type TileCard,
  type TileThings,
  aOrAn,
  capital,
  faresShares,
  realmRelationship,
  tenths,
} from './tile-card.js'

/**
 * Who teaches and trains at a training ground, among the residents in sight (`teacherAt`,
 * `traineesOf`): "Ann teaches Strength", or "Nobody teaches here yet"; then each trainee with
 * their value in the subject and their ceiling (`trainingCeiling`), "waiting" while they learn
 * nothing (`CONTEXT.md`: Training).
 */
export function trainingLines(ground: Building, t: TileThings): string[] {
  const residents = t.residents ?? []
  const teacher = teacherAt(ground, residents)
  const o = teacher?.order
  const subject = o?.kind === 'teach' ? o.subject : undefined
  const tick = t.tick ?? 0
  const lines = [
    teacher && subject ? `${teacher.name} teaches ${capital(subject)}` : 'Nobody teaches here yet',
  ]
  for (const r of traineesOf(ground, residents)) {
    const waiting = r.order?.kind === 'train' && r.order.learning ? '' : ', waiting'
    if (!teacher || !subject) {
      lines.push(`${r.name} trains${waiting}`)
      continue
    }
    const has = subjectValue(r as Resident, subject, tick)
    const ceiling = trainingCeiling(r as Resident, teacher as Resident, subject, tick)
    lines.push(`${r.name} trains: ${tenths(has)} of ${tenths(ceiling)}${waiting}`)
  }
  return lines
}

/**
 * What an unbuilt resource node's card says (`CONTEXT.md`: Resource node, Workplace): what can be
 * built on it and whether it fits, what that takes, makes and teaches, and what a worker of
 * average Strength and no skill makes there a game day.
 */
export function unbuiltNodeLines(
  node: KnownNode,
  fit: { x: number; y: number } | undefined,
  goodLabels: Record<string, string>,
): string[] {
  const kind = NODE_WORKPLACE[node.kind]
  const name = BUILDING_NAMES[kind].toLowerCase()
  const good = NODE_GOOD[node.kind]
  const goodName = goodLabels[good]!.toLowerCase()
  const materials = BUILD_MATERIALS[kind] ?? {}
  const days = (BUILD_WORK[kind] ?? 0) / TICKS_PER_GAME_DAY
  const skill = WORKPLACE_SKILL[kind]!
  const needs =
    Object.keys(materials).length > 0 ? goodsText(materials, goodLabels) : 'no materials'
  const richness = richnessOf(node)
  return [
    fit ? `${capital(aOrAn(name))} can be built here` : `No room for ${aOrAn(name)} here`,
    `Needs ${needs} and ${days} game day${days === 1 ? '' : 's'} of one resident’s work`,
    `Makes ${goodName} · teaches ${capital(skill)}`,
    `${capital(richness)}: ${richnessFactor(richness)} times what a normal node makes`,
    `Up to ${MAX_WORKERS[kind]} workers · ${richnessYield(node, goodName)}`,
  ]
}

/** A known node's richness, normal where it isn't said (`CONTEXT.md`: Richness). */
export const richnessOf = (node: KnownNode): Richness => node.richness ?? 'normal'

/**
 * What a worker of average Strength and no skill makes a game day on a node, by its richness
 * (`CONTEXT.md`: Richness): "about 1.2 iron ore each a game day at average Strength".
 */
export function richnessYield(node: KnownNode, goodName: string): string {
  const perDay = (WORK_OUTPUT_PER_DAY[NODE_GOOD[node.kind]] ?? 0) * richnessFactor(richnessOf(node))
  return `about ${Math.round(perDay * 10) / 10} ${goodName.toLowerCase()} each a game day at average Strength`
}

/** Goods in words: "4 iron ore, 2 wood". */
function goodsText(stock: Stock | undefined, labels: Record<string, string>): string {
  const parts = GOODS.filter((g) => (stock?.[g] ?? 0) > 0).map(
    (g) => `${stock![g]} ${labels[g]!.toLowerCase()}`,
  )
  return parts.length > 0 ? parts.join(', ') : 'nothing'
}

/** How a horse fares in words: fed, hungry or starving, and healthy or hurt. */
function horseFares(h: Horse): { hunger: 'fed' | 'hungry' | 'starving'; health: string } {
  const hunger =
    h.hunger <= 0 ? 'starving' : h.hunger < HORSE_HUNGRY_SHARE * MAX_HUNGER ? 'hungry' : 'fed'
  return { hunger, health: h.health < MAX_HEALTH ? 'hurt' : 'healthy' }
}

/** A horse's age in words: game days for a foal under a game year, whole game years after. */
export function horseAgeText(h: Pick<SeenHorse, 'bornAt'>, tick: number): string {
  const years = Math.floor(horseAgeInYears(h, tick))
  if (years >= 1) return `${years} ${years === 1 ? 'year' : 'years'} old`
  const days = Math.max(0, Math.floor((tick - h.bornAt) / TICKS_PER_GAME_DAY))
  return `${days} game ${days === 1 ? 'day' : 'days'} old`
}

/**
 * What a resident's card offers to hitch (`CONTEXT.md`: Hitched horse): the carriage of their realm
 * on their tile, the one Drive drives, and the horses that can pull it. Undefined with no such
 * carriage or horse.
 */
export function hitchChoice<H extends CarriageHorse>(
  world: {
    horses: readonly H[]
    carriages: readonly (CarriagePlace & { id: string })[]
    residents: readonly Pick<Resident, 'riding'>[]
  },
  resident: Pick<Resident, 'x' | 'y' | 'owner' | 'cityId'>,
): { carriageId: string; horses: H[] } | undefined {
  const carriage = world.carriages.find(
    (k) => k.x === resident.x && k.y === resident.y && carriageOfResident(k, resident),
  )
  if (!carriage) return undefined
  const horses = horsesToHitch(world, carriage)
  return horses.length > 0 ? { carriageId: carriage.id, horses } : undefined
}

/**
 * A horse's stats and age, and how it fares where the Player knows it (`CONTEXT.md`: Horse stats,
 * Seeing how someone fares): "Speed 12, Strength 8, Endurance 10 · 5 years old · fed, healthy",
 * or for a Down horse that it is Down and how long it has left (`horseDownLine`).
 */
export function horseDetail(h: SeenHorse, tick: number | undefined): string {
  const parts = [horseStatsText(h, tick)]
  if (isDown(h)) parts.push(horseDownLine(h, tick))
  else if (horseFaresKnown(h)) {
    const fares = horseFares(h)
    parts.push(`${fares.hunger}, ${fares.health}`)
    if (fares.hunger !== 'fed') parts.push(FEED_HORSE_HINT)
  }
  return parts.join(' · ')
}

/** A horse's stats and age: "Speed 12, Strength 8, Endurance 10 · 5 years old". */
export function horseStatsText(
  h: Pick<SeenHorse, 'stats' | 'bornAt'>,
  tick: number | undefined,
): string {
  const { speed, strength, endurance } = h.stats
  const stats = `Speed ${speed}, Strength ${strength}, Endurance ${endurance}`
  return tick === undefined ? stats : `${stats} · ${horseAgeText(h, tick)}`
}

/**
 * The line on a rider's card for the horse they ride (`CONTEXT.md`: Riding), as the tile card
 * shows a horse, and that it eats from the rider's spare Food: "Horse: Speed 12, Strength 8,
 * Endurance 10 · 5 years old · fed, healthy · eats from your spare Food". Undefined for someone
 * on foot.
 */
export function riddenHorseLine(
  r: Pick<Resident, 'riding'>,
  horses: readonly SeenHorse[],
  tick: number | undefined,
): string | undefined {
  const horse = r.riding === undefined ? undefined : horses.find((h) => h.id === r.riding)
  return horse && `Horse: ${horse.name} · ${horseDetail(horse, tick)} · eats from your spare Food`
}

/**
 * Lists for horses standing together, one per owner: "Horses (yours)" with "2 · 1 hungry" on the
 * right, then a row for each with its stats and age (`horseStatsText`), led for a Down horse by
 * that it is Down and how long it has left (`horseDownLine`), and its health and hunger
 * meters where the Player knows how it fares (`CONTEXT.md`: Seeing how someone fares). A click on
 * one of the Player's own opens it in the Horses tab.
 */
export function horseLists(
  horses: SeenHorse[],
  rel: (h: SeenHorse) => Relationship | undefined,
  tick: number | undefined,
): CardList[] {
  const groups = new Map<string, SeenHorse[]>()
  for (const h of horses) {
    const key = `${h.realmId}/${h.cityId}`
    groups.set(key, [...(groups.get(key) ?? []), h])
  }
  return [...groups.values()].map((group) => {
    const r = rel(group[0]!)
    const owner = r ? RELATIONSHIP_NAMES[r].toLowerCase() : 'nobody’s'
    const parts = [`${group.length}`]
    const down = group.filter(isDown).length
    const known = group
      .filter(horseFaresKnown)
      .filter((h) => !isDown(h))
      .map(horseFares)
    const hungry = known.filter((f) => f.hunger !== 'fed').length
    const hurt = known.filter((f) => f.health === 'hurt').length
    if (down > 0) parts.push(`${down} Down`)
    if (hungry > 0) parts.push(`${hungry} hungry`)
    if (hurt > 0) parts.push(`${hurt} hurt`)
    return {
      title: `${group.length === 1 ? 'Horse' : 'Horses'} (${owner})`,
      count: parts.join(' · '),
      meters: FARES_METERS,
      rows: group.map((h) => {
        const shares = faresShares(h)
        return {
          id: h.id,
          name: h.name,
          detail: [horseNeed(h, tick), horseStatsText(h, tick)].filter(Boolean).join(' · '),
          ...(shares ? { shares } : {}),
          ...(r === 'own' ? { opens: 'horse' as const } : {}),
        }
      }),
    }
  })
}

/**
 * A workplace's crew in sight (`CONTEXT.md`: Workplace, Goods on cards): "Crew" with "2 / 10" at
 * work on the right and how many are away, then a row for each with what they are doing (working,
 * carrying a load, fetching) and their health and hunger where the Player knows them. The crew
 * are those working it, and the Player's own whose script works it (its `workplace` param) while
 * they are away carrying its output, fetching or on their way. A click on one of the Player's
 * own opens their card.
 */
export function crewList(
  b: Building,
  max: number,
  t: TileThings,
  labels: Record<string, string>,
): CardList {
  const working = (r: SeenResident) => r.order?.kind === 'workAt' && r.order.buildingId === b.id
  const crew = (t.residents ?? []).filter((r) => working(r) || r.script?.params?.workplace === b.id)
  const away = crew.filter((r) => !working(r)).length
  return {
    title: 'Crew',
    count: `${t.workers(b)} / ${max}${away > 0 ? ` · ${away} away` : ''}`,
    empty: 'Nobody works here',
    meters: FARES_METERS,
    rows: crew.map((r) => {
      const stranger = t.strangers.some((s) => s.id === r.id)
      const rel = stranger ? realmRelationship(r.owner, r.cityId, t.cities, t.viewer) : 'own'
      const shares = faresShares(r)
      const whose = stranger ? ` · ${rel ? RELATIONSHIP_NAMES[rel] : 'Nobody’s'}` : ''
      return {
        id: r.id,
        name: r.name,
        detail: `${crewDoing(r, b, labels)}${whose}`,
        ...(shares ? { shares } : {}),
        ...(stranger ? {} : { opens: 'resident' as const }),
      }
    }),
  }
}

/**
 * What one of a workplace's crew is doing, by their order: "Working", "Carrying a load" (storing
 * its output), "Fetching iron ore" (inputs, or Food), "On the way", else "Idle".
 */
function crewDoing(r: SeenResident, b: Building, labels: Record<string, string>): string {
  const o = r.order
  if (o?.kind === 'workAt' && o.buildingId === b.id) return 'Working'
  if (o?.kind === 'store') return 'Carrying a load'
  if (o?.kind === 'fetch') {
    const goods = GOODS.filter((g) => g in o.goods).map((g) => labels[g]!.toLowerCase())
    return goods.length > 0 ? `Fetching ${goods.join(', ')}` : 'Fetching'
  }
  return o ? 'On the way' : 'Idle'
}

/**
 * Who of the Player's own residents is on the way to a storage or stable (`CONTEXT.md`: Goods on
 * cards): walking there to store or fetch, getting food there, or driving a haul route's carriage
 * to it as the next stop; each with what for and about when they arrive, soonest first. Undefined
 * while nobody is.
 */
export function onTheWayList(
  b: Building,
  t: TileThings,
  goodLabels: Record<string, string>,
): CardList | undefined {
  const label = (g: string) => (goodLabels[g] ?? g).toLowerCase()
  const named = (goods: readonly Good[]) => goods.map(label).join(', ')
  // "10 wood, stone": units where the order names them.
  const wanted = (goods: GoodsWanted) =>
    Object.entries(goods)
      .map(([g, n]) => (n == null ? label(g) : `${n} ${label(g)}`))
      .join(', ')
  const coming = (t.residents ?? []).flatMap((r) => {
    if (t.strangers.some((s) => s.id === r.id)) return []
    const o = r.order
    let what: string | undefined
    let path: readonly unknown[] | null = null
    if (o?.kind === 'store' && o.phase === 'walking' && storageIs(o.to, b)) {
      what = `Store · ${wanted(o.goods)}`
      path = o.path
    } else if (o?.kind === 'fetch' && o.phase === 'walking' && storageIs(o.from, b)) {
      // Getting food hands over to Fetch for Food alone (`CONTEXT.md`: Getting food).
      const food = Object.keys(o.goods).every((g) => g === 'food')
      what = food ? 'Getting food' : `Fetch · ${wanted(o.goods)}`
      path = o.path
    } else if (o?.kind === 'haul' && o.phase === 'driving' && covers(b, o[o.stop].x, o[o.stop].y)) {
      // At `to` the hauled goods come off and the return goods go on; at `from` the other way.
      const [brings, takes] = o.stop === 'to' ? [o.goods, o.returnGoods] : [o.returnGoods, o.goods]
      what = [
        'Haul',
        ...(brings.length > 0 ? [`brings ${named(brings)}`] : []),
        ...(takes.length > 0 ? [`takes ${named(takes)}`] : []),
      ].join(' · ')
      path = o.path
    }
    if (!what) return []
    const ticks = path ? t.arrivesIn?.(r) : undefined
    return [{ r, what, ticks, eta: wayLeft(path, ticks) }]
  })
  if (coming.length === 0) return undefined
  coming.sort((x, y) => (x.ticks ?? Infinity) - (y.ticks ?? Infinity))
  return {
    title: 'On the way',
    count: `${coming.length}`,
    meters: [],
    rows: coming.map(({ r, what, eta }) => ({
      id: r.id,
      name: r.name,
      detail: `${what} · ${eta}`,
      opens: 'resident' as const,
    })),
  }
}

/** Whether a store or fetch order's place is the storage or stable `b`. */
function storageIs(place: GoodsPlace, b: Building): boolean {
  return place.kind === 'storage' && place.storageId === b.id
}

/**
 * How much of a way is left (`CONTEXT.md`: Estimates): about when they arrive, else how many
 * tiles there are still to go, or that the way is still being found.
 */
export function wayLeft(path: readonly unknown[] | null, ticks: number | undefined): string {
  if (!path) return 'finding the way'
  return ticks === undefined ? `${path.length} tiles to go` : aboutTime(ticks)
}

/**
 * An inventory on the card as the goods grid (`CONTEXT.md`: Goods on cards): a storage's goods, a
 * pile, a site's materials; by default with what they weigh on the right.
 */
export function goodsList(
  title: string,
  stock: Stock,
  empty: string,
  count = `${Math.round(stockWeight(stock))} kg`,
): CardList {
  return { title, count, empty, meters: [], rows: [], goods: stock }
}

/**
 * How long a stable's Food lasts the horses standing in it (`CONTEXT.md`: Feeding the stable):
 * "about 6 game days for its horses", a meter full at `STABLE_FEED_DAYS`.
 */
export function stableFoodMeter(
  food: number,
  horses: readonly SeenHorse[],
): NonNullable<TileCard['stableFood']> {
  const perDay = horses.reduce((n, h) => n + HORSE_FOOD_PER_DAY * horseFoodFactor(h), 0)
  if (perDay <= 0) return { units: food, share: food > 0 ? 1 : 0, lasts: 'no horses in it to feed' }
  const days = Math.floor(food / perDay + 1e-9)
  const lasts =
    days < 1 ? 'less than a game day' : `about ${days} game ${days === 1 ? 'day' : 'days'}`
  return {
    units: food,
    share: Math.min(1, food / perDay / STABLE_FEED_DAYS),
    lasts: `${lasts} for its horses`,
  }
}

/**
 * Game days until the foal of each resident in sight breeding at a stable (`CONTEXT.md`:
 * Breeding), soonest first.
 */
export function daysToFoals(stable: Building, residents: readonly SeenResident[]): number[] {
  return breedersAt(residents, stable)
    .map((r) => (r.order?.kind === 'breed' ? STABLE_BREED_TICKS - r.order.progress : 0))
    .map((left) => Math.max(1, Math.ceil(left / TICKS_PER_GAME_DAY)))
    .sort((a, b) => a - b)
}

/**
 * Lines for the breedings a stable keeps that nobody in sight is tending (`CONTEXT.md`:
 * Breeding): how far along each is, then its two horses (`horseDetail`).
 */
export function pausedBreedingLines(
  stable: Building,
  residents: readonly SeenResident[],
  horses: readonly SeenHorse[],
  tick: number | undefined,
): string[] {
  const tended = breedersAt(residents, stable).flatMap((r) =>
    r.order?.kind === 'breed' ? [keptBreeding(stable, r.order.horseIds)] : [],
  )
  return (stable.breedings ?? [])
    .filter((k) => !tended.includes(k))
    .flatMap((k) => {
      const pair = k.horseIds.map((id) => horses.find((h) => h.id === id))
      return [
        `Breeding paused: ${Math.floor((k.progress / STABLE_BREED_TICKS) * 100)}% of the way to a foal`,
        ...pair.flatMap((h) => (h ? [`· ${h.name} · ${horseDetail(h, tick)}`] : [])),
      ]
    })
}

/**
 * The strangers a tile card is about: the residents in sight who are not the Player's to command
 * and stand on the tile, or on the footprint of the building the card is about.
 */
export function strangersOnTile(
  residents: SeenResident[],
  own: readonly { id: string }[],
  tile: { x: number; y: number },
  building?: Building,
): SeenResident[] {
  return residents.filter(
    (r) =>
      !own.some((o) => o.id === r.id) &&
      (building ? covers(building, r.x, r.y) : r.x === tile.x && r.y === tile.y),
  )
}
