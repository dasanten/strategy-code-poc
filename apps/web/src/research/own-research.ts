// What the Player's realm knows (`docs/context/research.md`: Knowing a topic), as the last
// `welcome` or tick said it, for the estimates and cards that show numbers with an improvement in
// (Workplace amounts, how long a site takes, what a carriage holds). `useWorld` keeps it, as it
// feeds the world mirror; the factors are the rules module's (`researchFactors`).

import { researchFactors, type ResearchFactors } from '@csp/lang-wasm'
import { TOPIC_SPECS } from '@csp/balance'
import type { Good, ResearchCard, Topic } from '@csp/shared-types'
import { goodLabel } from '../ui/goods-grid.js'
import { bookGood, bookOf, GOODS } from '../world/world.js'

/** Every factor at 1: a realm that knows none of the topics. */
const NO_FACTORS: ResearchFactors = {
  farm: 1,
  lumberCamp: 1,
  quarry: 1,
  mine: 1,
  build: 1,
  learn: 1,
  wall: 1,
  carry: 1,
}

let own: {
  realmId: string | null
  factors: ResearchFactors
  known: ResearchCard['known']
  books: ResearchCard['books']
} = {
  realmId: null,
  factors: NO_FACTORS,
  known: {},
  books: {},
}

/** Keeps what the realm `realmId` knows, from its research card. */
export function setOwnResearch(realmId: string | null, card: ResearchCard | undefined): void {
  if (!card) return
  own = { realmId, factors: researchFactors(card.known), known: card.known, books: card.books }
}

/** Keeps what the same realm knows now, from a tick's research card; nothing without one. */
export function updateOwnResearch(card: ResearchCard | undefined): void {
  setOwnResearch(own.realmId, card)
}

/**
 * The factors of the realm `realmId`: the Player's own as last told; 1 each for another realm or
 * an NPC city, whose knowledge the Player isn't told.
 */
export function factorsOf(realmId: string | null | undefined): ResearchFactors {
  return realmId != null && realmId === own.realmId ? own.factors : NO_FACTORS
}

/**
 * Whether the Player's realm knows what a Book is about, as the trade form says it
 * (`docs/context/research.md`: Book): "known" for a level it knows, "new to your realm" for one
 * it doesn't; undefined for any other good.
 */
export function bookNote(good: string): string | undefined {
  const of = bookOf(good)
  if (!of) return undefined
  return (own.known[of.topic] ?? 0) >= of.level ? 'known' : 'new to your realm'
}

/** What a worker's output at a workplace of `kind` is multiplied by, of the factors `f`. */
export function outputFactor(f: ResearchFactors, kind: string): number {
  switch (kind) {
    case 'farm':
      return f.farm
    case 'lumberCamp':
      return f.lumberCamp
    case 'quarry':
      return f.quarry
    case 'mine':
      return f.mine
    default:
      return 1
  }
}

/** The topics the Player's realm knows, with their levels, as last told (`research/locks.ts`). */
export const ownKnown = (): ResearchCard['known'] => own.known

/**
 * A good as the trade and offer forms name it: a Book by its topic and level, and whether the
 * realm knows it, as "Book of Mining (new to your realm)"; any other good by its label.
 */
export function tradeLabel(good: Good): string {
  const note = bookNote(good)
  return note ? `${goodLabel(good)} (${note})` : goodLabel(good)
}

/**
 * The goods an order can name with no one place to read them from (Fetch, Haul, Store): every
 * plain good, and of each topic the realm holds a Book of its highest one (T135.7).
 */
export function orderableGoods(): Good[] {
  const books = (Object.entries(own.books) as [Topic, number][]).map(([t, n]) => bookGood(t, n))
  return [...GOODS, ...books]
}

/**
 * The Books an offer of the realm can want (T135.8): a Book of every unlocking topic, as the Trade
 * Organization sells them, and of every improvement topic the level after the one the realm knows,
 * the one that would help it.
 */
export function wantableBooks(): Good[] {
  return (Object.entries(TOPIC_SPECS) as [Topic, { gain: number }][]).map(([t, s]) =>
    s.gain === 0 ? (`book:${t}:1` as Good) : (`book:${t}:${(own.known[t] ?? 0) + 1}` as Good),
  )
}
