import { describe, expect, it } from 'vitest'
import type { ResearchCard } from '@csp/shared-types'
import { bookNote, setOwnResearch, tradeLabel, wantableBooks } from './own-research.js'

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

describe('the Books an offer can want (T135.8)', () => {
  it('lists every unlocking topic at level 1 and each improvement at the level after the known one', () => {
    setOwnResearch('r1', card({ mining: 1, forestry: 2 }))
    const books = wantableBooks()
    expect(books).toContain('book:mining:1')
    expect(books).toContain('book:smelting:1')
    expect(books).toContain('book:forestry:3')
    expect(books).not.toContain('book:forestry:1')
  })

  it('names them with whether the realm knows them', () => {
    setOwnResearch('r1', card({ mining: 1 }))
    expect(tradeLabel('book:mining:1')).toBe('Book of Mining (known)')
    expect(tradeLabel('book:smelting:1')).toBe('Book of Smelting (new to your realm)')
    expect(tradeLabel('wood')).toBe('Wood')
  })
})
