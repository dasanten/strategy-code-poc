import { describe, expect, it } from 'vitest'
import { ACADEMY_MAX_SCHOLARS } from '@csp/balance'
import type { AcademyCard, ResearchCard } from '@csp/shared-types'
import { scholarsPromptLine, topicPromptLine } from './research-prompts.js'

const card = (academies: Record<string, Partial<AcademyCard>> = {}): ResearchCard => ({
  known: {},
  progress: {},
  books: {},
  academies: Object.fromEntries(
    Object.entries(academies).map(([id, a]) => [
      id,
      {
        topic: null,
        scholars: 0,
        daysLeft: null,
        lacking: [],
        book: null,
        waitingBook: null,
        ...a,
      },
    ]),
  ),
})
const place = (id: string, name = 'Academy in Ashford') => ({ id, name, x: 4, y: 5 })

describe('the scholars prompt', () => {
  it('asks for an Academy while residents are idle and there is none', () => {
    expect(scholarsPromptLine(card(), [], 2)).toBe(
      '2 residents are idle and you have no Academy: build one and they can research.',
    )
  })

  it('names an Academy with room for scholars', () => {
    const c = card({ a1: { topic: 'mining', scholars: 2 } })
    expect(scholarsPromptLine(c, [place('a1')], 1)).toBe(
      `1 resident is idle and the Academy in Ashford has room for ${ACADEMY_MAX_SCHOLARS - 2}: send them to research.`,
    )
  })

  it('is quiet with nobody idle or every Academy full', () => {
    expect(scholarsPromptLine(card(), [], 0)).toBeUndefined()
    const full = card({ a1: { topic: 'mining', scholars: ACADEMY_MAX_SCHOLARS } })
    expect(scholarsPromptLine(full, [place('a1')], 3)).toBeUndefined()
  })
})

describe('the topic prompt', () => {
  it('names an Academy with no topic, held or free', () => {
    expect(topicPromptLine(card({ a1: {} }), [place('a1')], [])).toBe(
      'The Academy in Ashford has no topic: pick one on the Research tab.',
    )
    expect(topicPromptLine(card(), [place('a2', 'Academy at (9, 5)')], [{ id: 'a2' }])).toBe(
      'The Academy at (9, 5) has no topic: pick one on the Research tab.',
    )
  })

  it('is quiet once each Academy has one, a free one keeping the topic it was left with', () => {
    const c = card({ a1: { topic: 'mining' } })
    const free = [{ id: 'a2', topic: 'drill' as const }]
    expect(topicPromptLine(c, [place('a1'), place('a2')], free)).toBeUndefined()
    expect(topicPromptLine(card(), [], [])).toBeUndefined()
  })
})
