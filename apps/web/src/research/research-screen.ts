// The Research screen (`docs/context/research.md`; T135.3): the whole topic tree as the Player's
// realm stands on it, and a topic's card. Only the realm's own research: the server sends no other.

import { nearCityAreaAll, topicGain, topicLevel } from '@csp/lang-wasm'
import { BOOK_COST_SHARE, MAP_SIZE } from '@csp/balance'
import type { Building, City, Good, ResearchCard, Stock, Topic } from '@csp/shared-types'
import { buildingRealm } from '../city/city.js'
import { isRuin } from '../building/decay.js'
import {
  TOPICS,
  TOPIC_NAMES,
  isImprovement,
  levelLabel,
  openTopics,
  topicLabel,
} from './research-view.js'

/**
 * Where a topic stands for the realm (`docs/context/research.md`: Topic tree): known (an unlocking
 * topic, for good), being researched at an Academy, open to take up, or not open yet, its needs
 * unknown. A known improvement topic is open (or researched) for its next level.
 */
type TopicState = 'known' | 'researching' | 'open' | 'locked'

/** An Academy of the realm as the screen names it. */
export interface AcademyPlace {
  id: string
  /** "Academy in Ashford", or with its tile where a city has more than one. */
  name: string
  x: number
  y: number
}

/** One topic's row in the tree. */
export interface TopicRow {
  topic: Topic
  label: string
  state: TopicState
  /** The level the realm knows: 1 for a known unlocking topic, 0 for one it doesn't know. */
  level: number
  /** How far along its next level, 0 to 1; undefined while it hasn't begun it. */
  share?: number
  /** The Academy researching it. */
  at?: AcademyPlace
  /** What it needs that the realm doesn't know yet. */
  missing: Topic[]
}

/** A step of the tree: the topics whose needs are all in earlier steps. */
export interface TreeStep {
  step: number
  rows: TopicRow[]
}

/** How deep a topic sits: 0 with no needs, else one more than its deepest need. */
function depth(t: Topic): number {
  const needs = TOPICS[t].needs
  return needs.length === 0 ? 0 : 1 + Math.max(...needs.map(depth))
}

/**
 * The realm's Academies, named: those its scholars hold (its research card, in sight or last
 * seen), and those in sight that nobody of it holds yet, finished and standing, in one of its
 * cities or of no city (like a workplace an Academy has no owner; its card offers Research too).
 * One in the area of somebody else's city is theirs to use (an NPC city finds its own there), so it
 * is neither offered nor counted until the realm's scholars hold it.
 */
export function academyPlaces(
  card: ResearchCard,
  seen: { buildings: readonly Building[]; lastSeen: readonly Building[] },
  cities: readonly Pick<City, 'id' | 'name' | 'realmId'>[],
  realmId: string,
): AcademyPlace[] {
  const inOthersArea = (b: Building) =>
    cities.some(
      (c) =>
        c.realmId !== realmId &&
        nearCityAreaAll([...seen.buildings, ...seen.lastSeen], c.id, [[b.x, b.y]], 0, MAP_SIZE)[0],
    )
  const free = (b: Building) =>
    b.kind === 'academy' &&
    !b.site &&
    !isRuin(b) &&
    (b.cityId === null ? !inOthersArea(b) : buildingRealm({ cities }, b) === realmId)
  const inSight = new Set(seen.buildings.map((b) => b.id))
  const known = [
    ...seen.buildings.filter((b) => card.academies[b.id] !== undefined || free(b)),
    ...seen.lastSeen.filter((b) => !inSight.has(b.id) && card.academies[b.id] !== undefined),
  ]
  return known.map((b) => {
    const city = cities.find((c) => c.id === b.cityId)?.name
    const twins = known.filter((o) => o.cityId === b.cityId).length > 1
    const tile = `(${b.x}, ${b.y})`
    const name = city ? `Academy in ${city}${twins ? ` ${tile}` : ''}` : `Academy at ${tile}`
    return { id: b.id, name, x: b.x, y: b.y }
  })
}

/** A topic's row: where it stands, how far along, and where it is researched. */
export function topicRow(card: ResearchCard, places: readonly AcademyPlace[], t: Topic): TopicRow {
  const level = card.known[t] ?? 0
  const atId = Object.entries(card.academies).find(([, a]) => a.topic === t)?.[0]
  const at = atId ? places.find((p) => p.id === atId) : undefined
  const missing = TOPICS[t].needs.filter((n) => card.known[n] === undefined)
  const state: TopicState =
    level > 0 && !isImprovement(t)
      ? 'known'
      : atId
        ? 'researching'
        : missing.length > 0
          ? 'locked'
          : 'open'
  const share = card.progress[t]
  return {
    topic: t,
    label: topicLabel(t),
    state,
    level,
    ...(share !== undefined ? { share } : {}),
    ...(at ? { at } : {}),
    missing,
  }
}

/** The whole tree, step by step, each step in the table's order. */
export function topicTree(card: ResearchCard, places: readonly AcademyPlace[]): TreeStep[] {
  const steps: TreeStep[] = []
  for (const t of TOPIC_NAMES) {
    const d = depth(t)
    steps[d] ??= { step: d + 1, rows: [] }
    steps[d].rows.push(topicRow(card, places, t))
  }
  return steps.filter(Boolean)
}

/** The short line a row shows beside its name. */
export function rowStatus(row: TopicRow): string {
  switch (row.state) {
    case 'known':
      return 'Known'
    case 'researching': {
      const pct = `${Math.floor((row.share ?? 0) * 100)}%`
      const what = isImprovement(row.topic) ? `level ${row.level + 1}, ${pct}` : pct
      return row.at ? `Researching ${what} at ${row.at.name}` : `Researching ${what}`
    }
    case 'open':
      if (isImprovement(row.topic) && row.level > 0) return `Level ${row.level} known`
      return row.share !== undefined ? `Open, ${Math.floor(row.share * 100)}% done` : 'Open'
    case 'locked':
      return `Needs ${row.missing.map(topicLabel).join(' and ')}`
  }
}

/** What the chip on a row says of its state. */
export const STATE_WORDS = {
  known: 'Known',
  researching: 'Researching',
  open: 'Open',
  locked: 'Not open',
} as const satisfies Record<TopicState, string>

/** The row's second line: its status, unless it only says what the chip says. */
export function rowDetail(row: TopicRow): string | undefined {
  const status = rowStatus(row)
  return status === STATE_WORDS[row.state] ? undefined : status
}

/** A good a topic's next level takes, and how much of it the realm's storages hold. */
interface TakesLine {
  good: Good
  /** What the whole level takes. */
  takes: number
  /** What is still to be used up of it, after the progress made. */
  left: number
  /** What the realm's storages hold of it now. */
  held: number
}

/** A topic's card (`docs/context/research.md`: Topic, Cost of a topic, Improvement topic). */
export interface TopicCard {
  row: TopicRow
  gives: string
  needs: { topic: Topic; known: boolean }[]
  /** The level researched next; none for a known unlocking topic. */
  nextLevel?: number
  /** Its name: "Mining", "Forestry level 3". */
  nextLabel?: string
  takes: TakesLine[]
  /** What the next level of an improvement topic gives, as a share more. */
  nextGain?: number
  /** What all levels the realm knows of an improvement topic give together. */
  gainNow?: number
  /** The scholar-days the next level takes for one scholar of average Intellect. */
  scholarDays?: number
  /**
   * A Book of its next level the realm holds (`docs/context/research.md`: Book): what it saves at
   * an Academy, or what the realm must know first.
   */
  book?: string
}

/** The card of `t` for the realm, `held` what its storages hold. */
export function topicCard(
  card: ResearchCard,
  places: readonly AcademyPlace[],
  t: Topic,
  held: Partial<Stock>,
  ticksPerDay: number,
): TopicCard {
  const row = topicRow(card, places, t)
  const needs = TOPICS[t].needs.map((n) => ({ topic: n, known: card.known[n] !== undefined }))
  const base = { row, gives: TOPICS[t].gives, needs }
  if (row.state === 'known') return { ...base, takes: [] }
  const next = row.level + 1
  const cost = topicLevel(t, next)
  const done = row.share ?? 0
  // With a Book at the Academy on it the level costs less, and its progress is of that cost, as
  // the server counts it (`book_cost` in `crates/csp-sim/src/research/books.rs`).
  const helped = Object.values(card.academies).some((a) => a.topic === t && a.book)
  const part = helped ? BOOK_COST_SHARE : 1
  const goods = (Object.entries(cost.goods) as [Good, number][]).map(
    ([good, n]) => [good, helped ? Math.ceil(n * part - 1e-9) : n] as const,
  )
  const takes = goods.map(([good, n]) => ({
    good,
    takes: n,
    left: Math.max(0, Math.ceil(n * (1 - done) - 1e-9)),
    held: Math.floor(held[good] ?? 0),
  }))
  const gainNow = topicGain(t, row.level)
  return {
    ...base,
    nextLevel: next,
    nextLabel: levelLabel(t, next),
    takes,
    scholarDays: (cost.work * part) / ticksPerDay,
    ...bookLine(card, row, next),
    ...(isImprovement(t) ? { nextGain: topicGain(t, next) - gainNow, gainNow } : {}),
  }
}

/** The card's Book line, when the realm holds a Book of the level researched next. */
function bookLine(card: ResearchCard, row: TopicRow, next: number): { book?: string } {
  if ((card.books[row.topic] ?? 0) < next) return {}
  const has = 'Your realm has a Book of it:'
  if (row.missing.length > 0)
    return {
      book: `${has} it helps once your realm knows ${row.missing.map(topicLabel).join(' and ')}`,
    }
  const share = `${Math.round(BOOK_COST_SHARE * 100)}%`
  return { book: `${has} at an Academy it costs ${share} of its work and goods` }
}

/** A share more as the card says it: "+8%". */
export function gainText(share: number): string {
  return `+${Math.round(share * 1000) / 10}%`
}

/** Scholar-days as the card says them: "6 scholar-days". */
export function scholarDaysText(days: number): string {
  const n = days < 10 ? Math.round(days * 10) / 10 : Math.round(days)
  return `${n} scholar-${n === 1 ? 'day' : 'days'}`
}

/**
 * Why the realm can't send scholars to research `t` at the Academy `academyId`, if it can't: a
 * known unlocking topic, one whose needs it doesn't know, or one another Academy researches.
 */
export function sendProblem(
  card: ResearchCard,
  places: readonly AcademyPlace[],
  t: Topic,
  academyId: string | undefined,
): string | undefined {
  if (!academyId) return 'Build an Academy first'
  if (openTopics(card, academyId).includes(t)) return undefined
  const row = topicRow(card, places, t)
  if (row.state === 'known') return `Your realm knows ${row.label}`
  if (row.state === 'locked') return rowStatus(row)
  return row.at ? `${row.at.name} researches it` : 'Another Academy researches it'
}

/**
 * The Academy to offer first for `t`: the one researching it, else one with no topic, else the
 * first.
 */
export function academyFor(card: ResearchCard, places: readonly AcademyPlace[], t: Topic) {
  const on = places.find((p) => card.academies[p.id]?.topic === t)
  return on ?? places.find((p) => !card.academies[p.id]?.topic) ?? places[0]
}

/** An Academy as the picker lists it: its name and what it researches now. */
export function academyOption(card: ResearchCard, p: AcademyPlace): string {
  const a = card.academies[p.id]
  if (!a?.topic) return `${p.name}: free`
  return `${p.name}: ${topicLabel(a.topic)}, ${a.scholars} ${a.scholars === 1 ? 'scholar' : 'scholars'}`
}

/**
 * What the realm's finished storages and warehouses hold of every good: those in sight as they
 * are, those out of sight as last seen (the goods a topic takes are carried from them).
 */
export function realmHolds(
  world: {
    buildings: readonly Building[]
    lastSeen: readonly Building[]
    cities: readonly Pick<City, 'id' | 'realmId'>[]
  },
  realmId: string,
): Partial<Stock> {
  const held: Partial<Stock> = {}
  const inSight = new Set(world.buildings.map((b) => b.id))
  const all = [...world.buildings, ...world.lastSeen.filter((b) => !inSight.has(b.id))]
  for (const b of all) {
    if (b.site || (b.kind !== 'storage' && b.kind !== 'warehouse')) continue
    if (buildingRealm(world, b) !== realmId) continue
    for (const [g, n] of Object.entries(b.stock ?? {}) as [Good, number][])
      held[g] = (held[g] ?? 0) + n
  }
  return held
}

/** The head of the tab: how many topics the realm knows. */
export function knownCount(card: ResearchCard): string {
  const n = Object.keys(card.known).length
  return n === 0 ? 'none known' : `${n} known`
}
