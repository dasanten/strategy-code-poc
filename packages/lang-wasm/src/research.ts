// The research rules (`docs/context/research.md`, T135.5): what a realm's known topics give,
// answered by `csp-sim`'s own `research::effects` in the module
// (`crates/csp-lang-wasm/src/value_rules.rs`), as the rules in `rules.ts` are.

import type { Stock, Topic } from '@csp/shared-types'
import * as wasm from '../generated/csp_lang_wasm.js'

/** Calls the value rule `name` with `args` as JSON, as `rules.ts` does. */
function rule<T>(name: string, ...args: unknown[]): T {
  return JSON.parse(wasm.rule(name, JSON.stringify(args))) as T
}

/**
 * What a realm's known topics multiply by (`docs/context/research.md`: Improvement topic): each is 1
 * for a realm that knows none of its topics (`research::effects::ResearchFactors`).
 */
export interface ResearchFactors {
  /** A farmer's Food (Crop rotation, Iron ploughs). */
  farm: number
  /** A lumber camp's Wood (Forestry). */
  lumberCamp: number
  /** A quarry's Stone and a mine's ore (Deep mining). */
  quarry: number
  mine: number
  /** Building, tearing down and repairing work (Building methods). */
  build: number
  /** Skills learned, by doing and by training (Teaching). */
  learn: number
  /** How many times the plain damage a wall, gate or tower takes before it falls (Fortification). */
  wall: number
  /** What a carriage holds (Wagon making). */
  carry: number
}

/** The factors a realm's known topics, with their levels, give. */
export function researchFactors(known: Partial<Record<Topic, number>>): ResearchFactors {
  return rule('researchFactors', known)
}

/**
 * What knowing `topic` at `level` gives, as a share more: all the levels of an improvement topic,
 * the step of a Food topic; 0 for a topic not known or that only unlocks something.
 */
export function topicGain(topic: Topic, level: number): number {
  return rule('topicGain', topic, level)
}

/** What one level of a topic costs (`docs/context/research.md`: Cost of a topic, T135.3). */
export interface TopicLevel {
  /** The scholars' work it takes: one scholar of average Intellect puts in 1 a tick. */
  work: number
  /** The goods it uses up, in whole units. */
  goods: Stock
}

/** What level `level` of `topic` costs: an improvement topic's each level dearer. */
export function topicLevel(topic: Topic, level: number): TopicLevel {
  return rule('topicLevel', topic, level)
}
