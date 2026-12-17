import { TICKS_PER_GAME_YEAR } from '@csp/balance'
import type { ResearchCard, SeenOffer, Stock } from '@csp/shared-types'
import { afterEach, describe, expect, it } from 'vitest'
import { storeAll } from '../queue/queue-view.js'
import { goodText } from '../realm/realm-log-goods.js'
import { describeDelivery } from '../realm/realm-log.js'
import { heldGoods } from '../realm/realm-orders-view.js'
import { fetchChoices } from '../residents/fetch-view.js'
import { groupRequests } from '../residents/group-orders.js'
import { setAsideLine } from '../trade/offers-view.js'
import { GOOD_LABELS } from '../ui/goods-grid.js'
import { orderableGoods, setOwnResearch } from './own-research.js'

const TICK = 100 * TICKS_PER_GAME_YEAR
const SIZE = 64
const card = (books: ResearchCard['books']): ResearchCard => ({
  known: {},
  progress: {},
  academies: {},
  books,
})
const carrier = (carried: Stock, age = 30) => ({
  id: 'w1',
  name: 'Ada',
  x: 4,
  y: 5,
  bornAt: TICK - age * TICKS_PER_GAME_YEAR,
  carried,
  owner: 'r1',
  cityId: null,
})

afterEach(() => setOwnResearch('r1', card({})))

describe('orders with Books (`docs/context/research.md`: Book)', () => {
  it('stores and drops a Book somebody carries', () => {
    const opts = { tick: TICK, size: SIZE, free: () => true }
    const who = [carrier({ 'book:mining:1': 1 })]
    expect(groupRequests({ kind: 'store' }, who, opts).requests[0]!.order).toMatchObject({
      kind: 'store',
      goods: ['book:mining:1'],
    })
    expect(groupRequests({ kind: 'drop' }, who, opts).requests[0]!.order).toMatchObject({
      kind: 'drop',
      goods: { 'book:mining:1': 1 },
    })
  })

  it('names the Books carried and those the realm holds in Store, but not for a child', () => {
    setOwnResearch('r1', card({ forestry: 2 }))
    const goods = storeAll(carrier({ 'book:mining:1': 1 }), TICK).goods
    expect(goods).toContain('book:mining:1')
    expect(goods).toContain('book:forestry:2')
    expect(storeAll(carrier({ 'book:mining:1': 1 }, 0), TICK).goods).not.toContain('book:mining:1')
  })

  it('offers the Books a place or the realm holds to fetch', () => {
    const stock: Stock = { 'book:mining:1': 1, food: 3 }
    expect(heldGoods(stock)).toEqual(['food', 'book:mining:1'])
    const goodsFor = (adult: boolean) =>
      fetchChoices(SIZE, { x: 0, y: 0 }, adult, [{ id: 's1', x: 1, y: 1, stock }])[0]!.goods
    expect(goodsFor(true).map((g) => g.good)).toEqual(['food', 'book:mining:1'])
    expect(goodsFor(false).map((g) => g.good)).toEqual(['food'])
    expect(orderableGoods()).not.toContain('book:mining:1')
    setOwnResearch('r1', card({ mining: 1 }))
    expect(orderableGoods()).toContain('book:mining:1')
  })

  it('names a Book in the realm log and among the goods set aside', () => {
    expect(goodText('book:mining:1')).toBe('Book of Mining')
    expect(goodText('ironOre')).toBe('iron ore')
    const delivery = { kind: 'delivery', units: 1, good: 'book:mining:1', city: 'Ashford' }
    expect(describeDelivery(delivery as Parameters<typeof describeDelivery>[0])).toContain(
      '1 Book of Mining to Ashford',
    )
    const offer: SeenOffer = {
      id: 'o1',
      realmId: 'r1',
      storageId: 's1',
      x: 6,
      y: 6,
      gives: 'book:mining:1',
      givesUnits: 1,
      wants: 'coins',
      wantsUnits: 300,
      times: 1,
      rate: 300,
    }
    expect(setAsideLine({ offers: [offer] }, GOOD_LABELS)).toContain('1 book of mining')
  })
})
