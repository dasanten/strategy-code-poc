import { describe, expect, it } from 'vitest'
import type { ResearchCard } from '@csp/shared-types'
import { academyLines, levelLabel, openTopics } from './research-view.js'

const card = (c: Partial<ResearchCard>): ResearchCard => ({
  known: {},
  progress: {},
  academies: {},
  ...c,
})

const academy = { topic: null, scholars: 1, daysLeft: null, lacking: [] }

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
