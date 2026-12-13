import { describe, expect, it } from 'vitest'
import { phoneGoods } from './phone-goods.js'

const totals = { food: 100, wood: 40, stone: 20, coal: 0, steel: 0, coins: 50 }

describe('phoneGoods', () => {
  it('shows Food and the two goods the realm is shortest of', () => {
    expect(phoneGoods(totals)).toEqual(['food', 'stone', 'wood'])
    expect(phoneGoods({ ...totals, coins: 3 })).toEqual(['food', 'coins', 'stone'])
  })

  it('leaves out Coal and Steel until the realm holds some', () => {
    expect(phoneGoods({ ...totals, steel: 2 })).toEqual(['food', 'steel', 'stone'])
  })

  it('keeps the bar’s order on a tie', () => {
    expect(phoneGoods({ ...totals, wood: 20, stone: 20, coins: 20 })).toEqual([
      'food',
      'wood',
      'stone',
    ])
  })
})
