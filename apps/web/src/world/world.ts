// The client's lists of goods, skills and stats, and who is Down. Its rules with a Rust original
// are twins of it, held to it by `client-twins.test.ts` (T122.8, docs/wasm-rules.md): the client
// asks them per frame or per row.

import { BOOK_WEIGHT, GOOD_KINDS, GOOD_SPECS, GOOD_WEIGHT, TOPIC_SPECS } from '@csp/balance'
import type { Good, SkillName, Topic, Weapon } from '@csp/shared-types'
import { SKILL_NAMES as ALL_SKILL_NAMES } from '@csp/shared-types'

/** Every skill the client lists, in the order the UI lists them: Rust's `SkillName`, Seafaring too. */
export const SKILL_NAMES: readonly SkillName[] = ALL_SKILL_NAMES

/**
 * Whether a resident or horse is Down (`CONTEXT.md`: Down), lying unconscious and doing nothing:
 * from the world, or as a Player sees them (`SeenResident.down`, `SeenHorse.down`).
 */
export function isDown(r: { downUntil?: number; down?: true }): boolean {
  return r.downUntil !== undefined || r.down === true
}

/**
 * PoC goods (`CONTEXT.md`: Good, Weapons and armour), in the order of their specs. Amounts are
 * counted in units; `GOOD_WEIGHT` weighs them.
 */
export const GOODS = GOOD_KINDS

/** A plain good: every good but a Book, each with a block of its own in the specs. */
export type PlainGood = (typeof GOOD_KINDS)[number]

/** A Book as a good (`docs/context/research.md`: Book): `book:<topic>:<level>`. */
export type BookGood = Exclude<Good, PlainGood>

/** What a Book is about: its topic and the level it was written for, 1 for an unlocking topic. */
export interface BookOf {
  topic: Topic
  level: number
}

/** Whether a good is a Book. */
export const isBook = (g: Good): g is BookGood => g.startsWith('book:')

/** What a Book is about, from its name; null for another good or a name that is no Book. */
export function bookOf(g: string): BookOf | null {
  const [book, topic, level, ...rest] = g.split(':')
  const n = Number(level)
  if (book !== 'book' || rest.length > 0 || !topic || !Object.hasOwn(TOPIC_SPECS, topic)) {
    return null
  }
  return Number.isInteger(n) && n >= 1 && String(n) === level
    ? { topic: topic as Topic, level: n }
    : null
}

/** The Book of `topic` at `level`, as a good. */
export const bookGood = (topic: Topic, level: number): BookGood => `book:${topic}:${level}`

/** What a unit of a good weighs, in kg: a Book `BOOK_WEIGHT`, whatever its topic. */
export const goodWeight = (g: Good): number => (isBook(g) ? BOOK_WEIGHT : GOOD_WEIGHT[g])

/** Goods that make a resident armed (`CONTEXT.md`: Soldier, Weapons and armour). */
// The Rust specs check that these are the goods of `Weapon`.
export const WEAPONS = GOODS.filter((g) => GOOD_SPECS[g].weapon !== null) as readonly Weapon[]

/** Goods that take off damage (`CONTEXT.md`: Weapons and armour): shields and armour, of iron or steel. */
export const PROTECTION: readonly Good[] = GOODS.filter((g) => GOOD_SPECS[g].protection !== null)

/**
 * The kinds of protection (`CONTEXT.md`: Weapons and armour): a shield and armour, each of iron or
 * steel. Only the best of each kind a resident carries counts.
 */
export const PROTECTION_KINDS: readonly (readonly Good[])[] = (['shield', 'armour'] as const).map(
  (kind) => GOODS.filter((g) => GOOD_SPECS[g].protection === kind),
)
