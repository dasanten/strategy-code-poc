// The research rules (`docs/context/research.md`; T135.3), answered by `csp-sim`'s own functions in
// the module through the value rules' one entry (`crates/csp-lang-wasm/src/value_rules.rs`).

import type { Stock, Topic } from '@csp/shared-types'
import * as wasm from '../generated/csp_lang_wasm.js'

/** What one level of a topic costs and gives (`docs/context/research.md`: Cost of a topic). */
export interface TopicLevel {
  /** The scholars' work it takes: one scholar of average Intellect puts in 1 a tick. */
  work: number
  /** The goods it uses up, in whole units. */
  goods: Stock
  /** What an improvement topic's level gives, as a share more; 0 for an unlocking topic. */
  gain: number
}

/** What level `level` of `topic` costs and gives: an improvement topic's dearer and smaller. */
export function topicLevel(topic: Topic, level: number): TopicLevel {
  return JSON.parse(wasm.rule('topicLevel', JSON.stringify([topic, level]))) as TopicLevel
}
