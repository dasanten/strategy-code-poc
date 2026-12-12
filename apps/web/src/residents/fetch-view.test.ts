import { describe, expect, it } from 'vitest'
import { fetchChoices } from './fetch-view.js'

describe('a single resident’s Fetch panel', () => {
  const near = { id: 'near', x: 12, y: 10, city: 'Ashford', stock: { wood: 4.6, food: 0 } }
  const far = { id: 'far', x: 30, y: 10, stock: { tools: 2, food: 7 } }
  const empty = { id: 'empty', x: 11, y: 10, stock: { wood: 0.4 } }

  it('lists the realm’s storages nearest first, leaving out those holding nothing', () => {
    const choices = fetchChoices(64, { x: 10, y: 10 }, true, [far, empty, near])
    expect(choices.map((c) => c.id)).toEqual(['near', 'far'])
    expect(choices[0]!.label).toBe('Storage at (12, 10) in Ashford, 2 tiles away')
  })

  it('offers only the goods the chosen storage holds, in whole units', () => {
    const [n, f] = fetchChoices(64, { x: 10, y: 10 }, true, [near, far])
    expect(n!.goods).toEqual([{ good: 'wood', amount: 4 }])
    expect(f!.goods.map((g) => g.good).sort()).toEqual(['food', 'tools'])
  })

  it('offers a child only Food', () => {
    const choices = fetchChoices(64, { x: 10, y: 10 }, false, [near, far])
    expect(choices.map((c) => c.id)).toEqual(['far'])
    expect(choices[0]!.goods).toEqual([{ good: 'food', amount: 7 }])
  })
})
