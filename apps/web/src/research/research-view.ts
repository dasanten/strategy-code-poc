// What the client shows of Research (`docs/context/research.md`): the topic table from
// `@csp/balance`, the realm's research card from the server, and an Academy's lines on its card.

import { ACADEMY_MAX_SCHOLARS, TOPIC_SPECS } from '@csp/balance'
import { topicGain } from '@csp/lang-wasm'
import type { Good, ResearchCard, Topic } from '@csp/shared-types'

/** One topic as the balance table gives it (`docs/context/research.md`: Cost of a topic). */
export interface TopicInfo {
  label: string
  /** What knowing it gives, in words. */
  gives: string
  /** The topics a realm must know first. */
  needs: readonly Topic[]
  /** The goods its first level uses up. */
  goods: Partial<Record<Good, number>>
  /** The scholar-ticks of work its first level takes, at the average pace. */
  work: number
  /** The goods knowing an unlocking topic lets a realm make. */
  makes: readonly Good[]
  /** What an improvement topic's first level gives, as a share more; 0 for an unlocking topic. */
  gain: number
}

/** Every topic, in the table's order. */
export const TOPICS = TOPIC_SPECS as unknown as Record<Topic, TopicInfo>

/** Every topic's name, in the table's order. */
export const TOPIC_NAMES = Object.keys(TOPICS) as Topic[]

/** A topic as the UI names it: "Mining". */
export const topicLabel = (t: Topic): string => TOPICS[t].label

/** Whether a topic has levels without end (`docs/context/research.md`: Improvement topic). */
export const isImprovement = (t: Topic): boolean => TOPICS[t].gain > 0

/** A level of a topic as the UI names it: "Mining", or "Forestry level 2" for an improvement. */
export const levelLabel = (t: Topic, level: number): string =>
  isImprovement(t) ? `${topicLabel(t)} level ${level}` : topicLabel(t)

/**
 * The topics the realm can take up now at the Academy `academyId`: those whose `needs` it knows,
 * but no unlocking topic it knows already and none another of its Academies works on
 * (`docs/context/research.md`: Topic tree, One topic per Academy).
 */
export function openTopics(
  card: Pick<ResearchCard, 'known' | 'academies'> | null | undefined,
  academyId?: string,
): Topic[] {
  const known = card?.known ?? {}
  const elsewhere = Object.entries(card?.academies ?? {})
    .filter(([id]) => id !== academyId)
    .map(([, a]) => a.topic)
  return TOPIC_NAMES.filter(
    (t) =>
      (isImprovement(t) || known[t] === undefined) &&
      TOPICS[t].needs.every((n) => known[n] !== undefined) &&
      !elsewhere.includes(t),
  )
}

/**
 * The lines an Academy of the Player's realm shows on its card (`docs/context/research.md`:
 * Academy): its topic and how far along, its scholars, about how long, and what it lacks.
 */
export function academyLines(
  card: ResearchCard | null | undefined,
  academyId: string,
  goodLabels: Record<string, string>,
): string[] {
  const academy = card?.academies[academyId]
  if (!card || !academy) return []
  const topic = academy.topic
  if (!topic) return ['No topic yet: a scholar picks one when they start researching here']
  const share = card.progress[topic] ?? 0
  const level = (card.known[topic] ?? 0) + 1
  const lines = [`Researching ${levelLabel(topic, level)}: ${Math.floor(share * 100)}%`]
  const gains = gainLine(topic, level - 1)
  if (gains) lines.push(gains)
  const scholars = academy.scholars
  lines.push(
    scholars === 0
      ? `No scholars yet, room for ${ACADEMY_MAX_SCHOLARS}`
      : `${scholars} ${scholars === 1 ? 'scholar' : 'scholars'}`,
  )
  if (academy.daysLeft !== null && academy.lacking.length === 0)
    lines.push(`About ${daysText(academy.daysLeft)} left`)
  if (academy.lacking.length > 0) {
    const names = academy.lacking.map((g) => (goodLabels[g] ?? g).toLowerCase())
    lines.push(`Stands still: no ${names.join(', ')} here`)
  }
  return lines
}

/**
 * What an improvement topic known at `level` gives now and what its next level adds
 * (`docs/context/research.md`: Improvement topic): "Now 18% more, level 3 adds 6% more". Undefined
 * for an unlocking topic.
 */
export function gainLine(topic: Topic, level: number): string | undefined {
  if (!isImprovement(topic)) return undefined
  const now = topicGain(topic, level)
  const next = topicGain(topic, level + 1) - now
  return `Now ${percent(now)} more, level ${level + 1} adds ${percent(next)} more`
}

const percent = (share: number) => `${Math.round(share * 1000) / 10}%`

function daysText(days: number): string {
  if (days < 1) return 'less than a game day'
  const n = Math.round(days)
  return `${n} game ${n === 1 ? 'day' : 'days'}`
}
