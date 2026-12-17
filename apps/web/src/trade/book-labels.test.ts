import type { SeenOffer, Stock } from '@csp/shared-types'
import { describe, expect, it } from 'vitest'
import { offerStands, offerTerms } from './offers-view.js'
import { carriedShort, goodsShort } from '../residents/residents-view.js'
import { GOOD_LABELS, goodsIn } from '../ui/goods-grid.js'

const offer = (terms: Partial<SeenOffer>): SeenOffer => ({
  id: 'o1',
  realmId: 'r1',
  storageId: 's1',
  x: 6,
  y: 6,
  gives: 'wood',
  givesUnits: 10,
  wants: 'stone',
  wantsUnits: 5,
  times: 2,
  rate: 0.5,
  ...terms,
})

describe('Books named by the good names every view is given (T135.8)', () => {
  it('names a Book an offer gives or wants', () => {
    const gives = offer({ gives: 'book:mining:1', givesUnits: 1, wantsUnits: 300, wants: 'coins' })
    expect(offerTerms(gives, GOOD_LABELS)).toBe('Gives 1 book of mining, wants 300 coins')
    expect(offerStands(gives, GOOD_LABELS)).toContain('for 1 book of mining')
    const wants = offer({ wants: 'book:forestry:2', wantsUnits: 1 })
    expect(offerTerms(wants, GOOD_LABELS)).toBe('Gives 10 wood, wants 1 book of forestry level 2')
    expect(offerStands(wants, GOOD_LABELS)).toContain('book of forestry level 2 for 1 wood')
  })

  it('names a Book somebody carries', () => {
    const carried: Stock = { 'book:mining:1': 1, wood: 3 }
    expect(carriedShort(carried, GOOD_LABELS)).toContain('1 Book of Mining')
    expect(goodsShort(carried, GOOD_LABELS, Infinity)).toContain('1 Book of Mining')
    expect(carriedShort(carried, GOOD_LABELS)).not.toContain('undefined')
  })

  it('lists the Books of a stock after its plain goods, by title', () => {
    const stock: Stock = { 'book:smelting:1': 1, wood: 2, 'book:mining:1': 1, stone: 0 }
    expect(goodsIn(stock)).toEqual(['wood', 'book:mining:1', 'book:smelting:1'])
  })

  it('keeps only the plain goods as its keys', () => {
    expect(Object.keys(GOOD_LABELS)).not.toContain('book:mining:1')
    expect(Object.keys(GOOD_LABELS)).toContain('wood')
  })
})
