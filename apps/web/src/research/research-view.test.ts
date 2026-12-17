import { describe, expect, it } from 'vitest'
import type { ResearchCard } from '@csp/shared-types'
import { academyLines, gainLine, levelLabel, openTopics } from './research-view.js'

const card = (c: Partial<ResearchCard>): ResearchCard => ({
  known: {},
  progress: {},
  academies: {},
  books: {},
  ...c,
})

const academy = {
  topic: null,
  scholars: 1,
  daysLeft: null,
  lacking: [],
  book: null,
  waitingBook: null,
}

describe('the topics an Academy can take up (T135.2)', () => {
  it('are those whose needs the realm knows, not an unlocking topic it knows already', () => {
    const open = openTopics(card({ known: { mining: 1 } }))
    expect(open).toContain('smelting')
    expect(open).not.toContain('mining')
    expect(open).not.toContain('smithing')
    expect(open).toContain('drill')
  })

  it('keep a known improvement topic, for its next level', () => {
    const known = { mining: 1, smelting: 1, smithing: 1, forestry: 2 }
    expect(openTopics(card({ known }))).toContain('forestry')
  })

  it('leave out what another of the realm’s Academies works on, not this one’s own', () => {
    const academies = {
      a1: { ...academy, topic: 'mining' as const },
      a2: { ...academy, topic: 'drill' as const },
    }
    const open = openTopics(card({ academies }), 'a1')
    expect(open).toContain('mining')
    expect(open).not.toContain('drill')
  })
})

describe('a level as the card and the log name it', () => {
  it('names an improvement topic’s level, an unlocking topic plainly', () => {
    expect(levelLabel('mining', 1)).toBe('Mining')
    expect(levelLabel('forestry', 3)).toBe('Forestry level 3')
  })

  it('says which level an Academy researches', () => {
    const c = card({
      known: { forestry: 1 },
      progress: { forestry: 0.25 },
      academies: { a1: { ...academy, topic: 'forestry' } },
    })
    expect(academyLines(c, 'a1', {})[0]).toBe('Researching Forestry level 2: 25%')
  })
})

describe('what an improvement gives on the Academy’s card (T135.5)', () => {
  it('says what the known levels give and what the next adds, from the balance data', () => {
    expect(gainLine('forestry', 0)).toBe('Now 0% more, level 1 adds 10% more')
    expect(gainLine('forestry', 1)).toBe('Now 10% more, level 2 adds 8% more')
    expect(gainLine('mining', 1)).toBeUndefined()
  })

  it('is the card’s second line while it researches an improvement', () => {
    const c = card({ known: { forestry: 1 }, academies: { a1: { ...academy, topic: 'forestry' } } })
    expect(academyLines(c, 'a1', {})[1]).toBe('Now 10% more, level 2 adds 8% more')
  })
})

describe('a Book at the Academy on its card (T135.7)', () => {
  it('says the topic costs the share with the Book there', () => {
    const c = card({ academies: { a1: { ...academy, topic: 'mining', book: 'book:mining:1' } } })
    expect(academyLines(c, 'a1', {})).toContain(
      'With the Book of Mining here it costs 25% of its work and goods',
    )
  })

  it('says why a Book of a topic whose needs are not known helps nothing yet', () => {
    const c = card({
      known: { mining: 1 },
      academies: { a1: { ...academy, waitingBook: 'book:steel:1' } },
    })
    expect(academyLines(c, 'a1', {})).toContain(
      'The Book of Steel here helps once your realm knows Arms',
    )
  })
})
