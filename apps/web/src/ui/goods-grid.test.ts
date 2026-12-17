import { describe, expect, it } from 'vitest'
import { bookGood, bookOf, GOODS, isBook } from '../world/world.js'
import { OWN_FOOD } from '@csp/balance'
import {
  goodArt,
  GOOD_FILES,
  goodLabel,
  carriedItems,
  goodsAmount,
  goodsItems,
} from './goods-grid.js'

describe('goods icons', () => {
  it('has an SVG icon and a name for every good kind', () => {
    for (const good of GOODS) {
      expect(GOOD_FILES[goodArt(good)]?.trimStart().startsWith('<svg'), good).toBe(true)
      expect(goodLabel(good), good).toBeTruthy()
    }
  })

  it('draws each good with its own icon', () => {
    expect(new Set(GOODS.map((g) => goodArt(g))).size).toBe(GOODS.length)
  })
})

describe('goodsItems', () => {
  it('lists a load in the usual order of goods, zero amounts left out', () => {
    expect(goodsItems({ iron: 2, wood: 12, stone: 0, food: 3 })).toEqual([
      { good: 'food', amount: 3 },
      { good: 'wood', amount: 12 },
      { good: 'iron', amount: 2 },
    ])
  })

  it('is empty for nothing at all', () => {
    expect(goodsItems(undefined)).toEqual([])
    expect(goodsItems({ coins: 0 })).toEqual([])
  })
})

describe('goodsAmount', () => {
  it('shows whole units rounded down, and a last bit below one to a tenth', () => {
    expect(goodsAmount(12)).toBe('12')
    expect(goodsAmount(4.7)).toBe('4')
    expect(goodsAmount(0.56)).toBe('0.5')
    expect(goodsAmount(0.04)).toBe('0')
  })
})

describe('carriedItems', () => {
  it('shows own food apart and only Food beyond it as a cell', () => {
    expect(carriedItems({ food: OWN_FOOD + 3, wood: 5 })).toEqual({
      items: [
        { good: 'food', amount: 3 },
        { good: 'wood', amount: 5 },
      ],
      ownFood: OWN_FOOD,
    })
  })

  it('keeps all Food as own food while there is no more than that', () => {
    expect(carriedItems({ food: OWN_FOOD - 1, coins: 0 })).toEqual({
      items: [],
      ownFood: OWN_FOOD - 1,
    })
  })

  it('has own food 0 for a resident carrying none', () => {
    expect(carriedItems({ stone: 2 })).toEqual({
      items: [{ good: 'stone', amount: 2 }],
      ownFood: 0,
    })
    expect(carriedItems(undefined)).toEqual({ items: [], ownFood: 0 })
  })
})

describe('Books (`docs/context/research.md`: Book)', () => {
  it('names a Book by its topic and level, and draws every Book alike', () => {
    expect(goodLabel('book:mining:1')).toBe('Book of Mining')
    expect(goodLabel('book:forestry:2')).toBe('Book of Forestry level 2')
    expect(GOOD_FILES[goodArt('book:ships:1')]?.trimStart().startsWith('<svg')).toBe(true)
  })

  it('reads a Book from its name, and nothing else as one', () => {
    expect(bookOf('book:deepMining:12')).toEqual({ topic: 'deepMining', level: 12 })
    for (const bad of [
      'book:mining:0',
      'book:mining:01',
      'book:mining',
      'book:nonsense:1',
      'wood',
    ]) {
      expect(bookOf(bad), bad).toBeNull()
    }
    expect(bookGood('steel', 1)).toBe('book:steel:1')
    expect(isBook('book:steel:1')).toBe(true)
    expect(isBook('steel')).toBe(false)
  })

  it('shows a stock’s Books after its plain goods, each title in a cell of its own', () => {
    const items = goodsItems({ 'book:mining:1': 2, wood: 3, 'book:arms:1': 1 })
    expect(items.map((i) => i.good)).toEqual(['wood', 'book:arms:1', 'book:mining:1'])
    expect(items[2]?.amount).toBe(2)
  })
})
