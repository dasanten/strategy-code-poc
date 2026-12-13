import { describe, expect, it } from 'vitest'
import { NO_STORAGE_IN_SIGHT, noTradeNote } from './no-trade-note.js'

describe('the note on a city that shows no trading (play test 2026-12-13)', () => {
  it('says an NPC city with no storage in sight has nothing to trade yet', () => {
    expect(noTradeNote({ realmId: null }, false)).toBe(NO_STORAGE_IN_SIGHT)
  })

  it('says nothing where there is trading, or for a Player’s city or a trading post', () => {
    expect(noTradeNote({ realmId: null }, true)).toBeUndefined()
    expect(noTradeNote({ realmId: 'r1' }, false)).toBeUndefined()
    expect(noTradeNote({ realmId: null, tradeOrg: 'post' }, false)).toBeUndefined()
  })
})
