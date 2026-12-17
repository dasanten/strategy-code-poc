import { describe, expect, it } from 'vitest'
import type { ResearchCard } from '@csp/shared-types'
import { bookNote, setOwnResearch } from './own-research.js'

const card = (known: ResearchCard['known']): ResearchCard => ({
  known,
  progress: {},
  academies: {},
  books: {},
})

describe('whether the realm knows what a Book is about, on the trade form (T135.8)', () => {
  it('says known for a level it knows and new for one it does not', () => {
    setOwnResearch('r1', card({ mining: 1, forestry: 1 }))
    expect(bookNote('book:mining:1')).toBe('known')
    expect(bookNote('book:smelting:1')).toBe('new to your realm')
    expect(bookNote('book:forestry:2')).toBe('new to your realm')
  })

  it('says nothing of any other good', () => {
    expect(bookNote('wood')).toBeUndefined()
  })
})
