// What the Player's realm knows (`docs/context/research.md`: Knowing a topic), as the last
// `welcome` or tick said it, for the estimates and cards that show numbers with an improvement in
// (Workplace amounts, how long a site takes, what a carriage holds). `useWorld` keeps it, as it
// feeds the world mirror; the factors are the rules module's (`researchFactors`).

import { researchFactors, type ResearchFactors } from '@csp/lang-wasm'
import type { ResearchCard } from '@csp/shared-types'
import { bookOf } from '../world/world.js'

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

let own: { realmId: string | null; factors: ResearchFactors; known: ResearchCard['known'] } = {
  realmId: null,
  factors: NO_FACTORS,
  known: {},
}

/** Keeps what the realm `realmId` knows, from its research card. */
export function setOwnResearch(realmId: string | null, card: ResearchCard | undefined): void {
  if (!card) return
  own = { realmId, factors: researchFactors(card.known), known: card.known }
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
