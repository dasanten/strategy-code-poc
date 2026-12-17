// The locks as the client shows them (`docs/context/research.md`: Starting set, Use, not build):
// what the Player's realm can't begin or make yet, and the topic it needs, as the server's game
// API refuses it (`crates/csp-sim/src/research/locks.rs`). The topic table is `@csp/balance`'s.

import type { BuildingKind, Good, ResearchCard, Topic, WallMaterial } from '@csp/shared-types'
import { ownKnown } from './own-research.js'
import { TOPICS, TOPIC_NAMES, topicLabel } from './research-view.js'

type Known = ResearchCard['known']

/** The topic a realm must know to begin `kind` of `material`; none for the starting set. */
export function topicToBuild(kind: BuildingKind, material?: WallMaterial): Topic | undefined {
  if ((kind === 'wall' || kind === 'gate') && material !== 'stone') return undefined
  return TOPIC_NAMES.find((t) => TOPICS[t].builds.includes(kind))
}

/** The topic a realm must know to make `good`; none for a good of the starting set. */
export const topicToMake = (good: Good): Topic | undefined =>
  TOPIC_NAMES.find((t) => TOPICS[t].makes.includes(good))

/** What the Build menu and a recipe say of a locked one: the topic, and where to research it. */
const lockText = (t: Topic) => `needs ${topicLabel(t)}: research it on the Research tab`

/** Why the realm can't begin `kind` of `material` yet, or undefined if it may. */
export function buildLock(
  kind: BuildingKind,
  material?: WallMaterial,
  known: Known = ownKnown(),
): string | undefined {
  const t = topicToBuild(kind, material)
  return t && known[t] === undefined ? lockText(t) : undefined
}

/**
 * Why the realm can't make `good` at a workplace of `at` yet, or undefined if it may: it knows the
 * good's topic, or the workplace is one it couldn't have begun (it took it over) and the good is
 * one that workplace's own topic makes.
 */
export function makeLock(
  good: Good,
  at: BuildingKind,
  known: Known = ownKnown(),
): string | undefined {
  const t = topicToMake(good)
  if (!t || known[t] !== undefined) return undefined
  const own = topicToBuild(at)
  const takenOver = own !== undefined && known[own] === undefined
  return takenOver && TOPICS[own].makes.includes(good) ? undefined : lockText(t)
}
