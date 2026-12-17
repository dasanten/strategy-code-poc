// The research prompts after the first day (`CONTEXT.md`: Research prompt; T135.11): idle
// residents while an Academy has room for scholars or the realm has none yet, and an Academy with
// no topic. Each leads to the Research tab. Only the UI.

import { ACADEMY_MAX_SCHOLARS } from '@csp/balance'
import type { Building, ResearchCard } from '@csp/shared-types'
import type { AcademyPlace } from './research-screen.js'

/** What a prompt reads of an Academy in sight: the topic a free one was left with. */
type AcademyTopicOf = Pick<Building, 'id' | 'topic'>

const people = (n: number) => (n === 1 ? '1 resident is' : `${n} residents are`)

/**
 * What the scholars prompt says, if it shows: `idle` grown residents of the realm stand idle while
 * it has no Academy yet, or one of its Academies has room for more scholars.
 */
export function scholarsPromptLine(
  card: ResearchCard,
  places: readonly AcademyPlace[],
  idle: number,
): string | undefined {
  if (idle === 0) return undefined
  if (places.length === 0) {
    return `${people(idle)} idle and you have no Academy: build one and they can research.`
  }
  for (const p of places) {
    const room = ACADEMY_MAX_SCHOLARS - (card.academies[p.id]?.scholars ?? 0)
    if (room > 0) {
      return `${people(idle)} idle and the ${p.name} has room for ${room}: send them to research.`
    }
  }
  return undefined
}

/** What the topic prompt says, if it shows: one of the realm's Academies has no topic. */
export function topicPromptLine(
  card: ResearchCard,
  places: readonly AcademyPlace[],
  buildings: readonly AcademyTopicOf[],
): string | undefined {
  const topicOf = (p: AcademyPlace) => {
    const held = card.academies[p.id]
    return held ? held.topic : buildings.find((b) => b.id === p.id)?.topic
  }
  const bare = places.find((p) => !topicOf(p))
  return bare && `The ${bare.name} has no topic: pick one on the Research tab.`
}
