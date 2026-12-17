/**
 * The realm log's lines about research (`docs/context/research.md`): a topic, or a level of one,
 * finished at an Academy.
 */
import type { RealmEvent } from '@csp/shared-types'
import type { EventLine } from './realm-log.js'
import { TOPICS, topicLabel } from '../research/research-view.js'

/** "Your realm now knows Mining: mines: iron ore, gold ore and coal." */
export function researchLine(e: Extract<RealmEvent, { kind: 'topicLearned' }>): EventLine {
  return {
    text: `Your realm now knows ${topicLabel(e.topic)}: ${TOPICS[e.topic].gives}.`,
    tone: 'info',
    places: [{ name: 'the Academy', x: e.x, y: e.y }],
  }
}
