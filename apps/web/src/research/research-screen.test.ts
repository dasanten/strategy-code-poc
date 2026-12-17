import { describe, expect, it } from 'vitest'
import type { Building, ResearchCard } from '@csp/shared-types'
import { topicGain, topicLevel } from '@csp/lang-wasm'
import {
  academyFor,
  academyPlaces,
  gainText,
  realmHolds,
  rowDetail,
  rowStatus,
  sendProblem,
  topicCard,
  topicRow,
  topicTree,
} from './research-screen.js'

const card = (c: Partial<ResearchCard>): ResearchCard => ({
  known: {},
  progress: {},
  academies: {},
  books: {},
  ...c,
})
const academy = {
  topic: null,
  scholars: 0,
  daysLeft: null,
  lacking: [],
  book: null,
  waitingBook: null,
}
const cities = [{ id: 'c1', name: 'Ashford', realmId: 'r1' }]
const buildings = [
  { id: 'a1', kind: 'academy', cityId: 'c1', x: 4, y: 5 },
  { id: 'a2', kind: 'academy', cityId: 'c1', x: 9, y: 5 },
] as Building[]
const seen = (b: Building[], lastSeen: Building[] = []) => ({ buildings: b, lastSeen })

describe('the topic tree (T135.3)', () => {
  it('starts with the topics that need nothing and puts each after what it needs', () => {
    const tree = topicTree(card({}), [])
    const first = tree[0]!.rows.map((r) => r.topic)
    expect(first).toContain('mining')
    expect(first).toContain('buildingMethods')
    const stepOf = (t: string) => tree.findIndex((s) => s.rows.some((r) => r.topic === t))
    expect(stepOf('smelting')).toBe(stepOf('mining') + 1)
    expect(stepOf('steel')).toBeGreaterThan(stepOf('arms'))
    expect(stepOf('crossbows')).toBeGreaterThan(stepOf('arms'))
    expect(tree.flatMap((s) => s.rows)).toHaveLength(23)
  })

  it('says each topic known, researched where and how far, open or not open yet', () => {
    const c = card({
      known: { mining: 1, buildingMethods: 2 },
      progress: { smelting: 0.42, masonry: 0.1 },
      academies: { a1: { ...academy, topic: 'smelting', scholars: 3 } },
    })
    const places = academyPlaces(c, seen(buildings.slice(0, 1)), cities, 'r1')
    const row = (t: Parameters<typeof topicRow>[2]) => rowStatus(topicRow(c, places, t))
    expect(row('mining')).toBe('Known')
    expect(row('smelting')).toBe('Researching 42% at Academy in Ashford')
    expect(row('masonry')).toBe('Open, 10% done')
    expect(row('drill')).toBe('Open')
    expect(row('buildingMethods')).toBe('Level 2 known')
    expect(row('steel')).toBe('Needs Arms')
    expect(row('crossbows')).toBe('Needs Archery and Arms')
  })

  it('names an Academy by its city, and by its tile where the city has two', () => {
    const c = card({ academies: { a1: academy, a2: academy } })
    expect(academyPlaces(c, seen(buildings), cities, 'r1').map((p) => p.name)).toEqual([
      'Academy in Ashford (4, 5)',
      'Academy in Ashford (9, 5)',
    ])
    expect(
      academyPlaces(
        card({ academies: { a1: academy } }),
        seen(buildings.slice(0, 1)),
        cities,
        'r1',
      )[0]!.name,
    ).toBe('Academy in Ashford')
  })
})

describe('the realm’s Academies', () => {
  it('count one in its cities that no scholar holds yet, never a site or another realm’s', () => {
    const more = [
      ...buildings,
      { id: 'a3', kind: 'academy', cityId: 'c2', x: 1, y: 1 },
      { id: 'a4', kind: 'academy', cityId: 'c1', x: 2, y: 2, site: { work: 0 } },
    ] as Building[]
    const all = [...cities, { id: 'c2', name: 'Elsewhere', realmId: 'r2' }]
    const ids = academyPlaces(card({}), seen(more), all, 'r1').map((p) => p.id)
    expect(ids).toEqual(['a1', 'a2'])
  })

  it('leave out one by an NPC city, which is that city’s to use, until its scholars hold it', () => {
    const hall = { id: 'h3', kind: 'townHall', cityId: 'c3', x: 100, y: 100 } as Building
    const theirs = { id: 'a8', kind: 'academy', cityId: null, x: 104, y: 100 } as Building
    const far = { id: 'a9', kind: 'academy', cityId: null, x: 200, y: 100 } as Building
    const all = [...cities, { id: 'c3', name: 'Nearby', realmId: null }]
    const ids = (c: ResearchCard) =>
      academyPlaces(c, seen([hall, theirs, far]), all, 'r1').map((p) => p.id)
    expect(ids(card({}))).toEqual(['a9'])
    expect(ids(card({ academies: { a8: academy } }))).toEqual(['a8', 'a9'])
  })

  it('count one of no city in sight, and one its scholars hold that is out of sight', () => {
    const free = { id: 'a5', kind: 'academy', cityId: null, x: 30, y: 7 } as Building
    const held = { id: 'a6', kind: 'academy', cityId: 'c9', x: 50, y: 8 } as Building
    const gone = { id: 'a7', kind: 'academy', cityId: null, x: 60, y: 9 } as Building
    const c = card({ academies: { a6: academy } })
    const places = academyPlaces(c, seen([free], [held, gone]), cities, 'r1')
    expect(places.map((p) => [p.id, p.name])).toEqual([
      ['a5', 'Academy at (30, 7)'],
      ['a6', 'Academy at (50, 8)'],
    ])
  })
})

describe('a topic’s card', () => {
  it('says what its next level takes, what is still to use up and what the realm holds', () => {
    const c = card({ progress: { mining: 0.5 } })
    const tc = topicCard(c, [], 'mining', { wood: 12.6, food: 3 }, 1440)
    const cost = topicLevel('mining', 1)
    expect(tc.nextLabel).toBe('Mining')
    expect(tc.nextGain).toBeUndefined()
    const wood = tc.takes.find((t) => t.good === 'wood')!
    expect(wood).toEqual({
      good: 'wood',
      takes: cost.goods.wood,
      left: Math.ceil(cost.goods.wood! / 2),
      held: 12,
    })
    expect(tc.takes.map((t) => t.good)).toContain('food')
    expect(tc.scholarDays).toBeCloseTo(cost.work / 1440)
  })

  it('gives an improvement topic’s level, its next gain and what it gives now', () => {
    const c = card({ known: { buildingMethods: 2 } })
    const tc = topicCard(c, [], 'buildingMethods', {}, 1440)
    expect(tc.nextLevel).toBe(3)
    expect(tc.nextLabel).toBe('Building methods level 3')
    const gain = (l: number) => topicGain('buildingMethods', l)
    expect(tc.gainNow).toBe(gain(2))
    expect(tc.nextGain).toBeCloseTo(gain(3) - gain(2))
    // Each level gives less than the one before.
    expect(tc.nextGain!).toBeLessThan(gain(2) - gain(1))
    expect(gainText(0.1)).toBe('+10%')
  })

  it('takes nothing more of a known unlocking topic', () => {
    const tc = topicCard(card({ known: { mining: 1 } }), [], 'mining', {}, 1440)
    expect(tc.takes).toEqual([])
    expect(tc.nextLevel).toBeUndefined()
  })
})

describe('sending scholars from the card', () => {
  const c = card({
    known: { mining: 1 },
    academies: { a1: { ...academy, topic: 'smelting' }, a2: academy },
  })
  const places = academyPlaces(c, seen(buildings), cities, 'r1')

  it('offers the Academy on the topic first, else a free one', () => {
    expect(academyFor(c, places, 'smelting')!.id).toBe('a1')
    expect(academyFor(c, places, 'drill')!.id).toBe('a2')
  })

  it('says why not: no Academy, known, not open, or researched at another', () => {
    expect(sendProblem(card({}), [], 'mining', undefined)).toBe('Build an Academy first')
    expect(sendProblem(c, places, 'mining', 'a2')).toBe('Your realm knows Mining')
    expect(sendProblem(c, places, 'steel', 'a2')).toBe('Needs Arms')
    expect(sendProblem(c, places, 'smelting', 'a2')).toBe('Academy in Ashford (4, 5) researches it')
    expect(sendProblem(c, places, 'smelting', 'a1')).toBeUndefined()
    expect(sendProblem(c, places, 'drill', 'a1')).toBeUndefined()
  })
})

describe('a row’s second line', () => {
  it('is left out where it only says what the chip says', () => {
    const c = card({ known: { mining: 1, buildingMethods: 2 }, progress: { masonry: 0.1 } })
    const detail = (t: Parameters<typeof topicRow>[2]) => rowDetail(topicRow(c, [], t))
    expect(detail('mining')).toBeUndefined()
    expect(detail('drill')).toBeUndefined()
    expect(detail('masonry')).toBe('Open, 10% done')
    expect(detail('buildingMethods')).toBe('Level 2 known')
    expect(detail('steel')).toBe('Needs Arms')
  })
})

describe('what the realm holds', () => {
  it('adds up its finished storages and warehouses, out of sight as last seen', () => {
    const b = (x: Partial<Building>) =>
      ({ kind: 'storage', cityId: 'c1', x: 0, y: 0, ...x }) as Building
    const held = realmHolds(
      {
        buildings: [
          b({ id: 's1', stock: { iron: 3, food: 10 } }),
          b({ id: 's2', kind: 'warehouse', stock: { iron: 2 } }),
          b({ id: 's3', stock: { iron: 50 }, site: { work: 0 } as Building['site'] }),
          b({ id: 's4', cityId: 'c2', stock: { iron: 50 } }),
        ],
        lastSeen: [b({ id: 's1', stock: { iron: 99 } }), b({ id: 's5', stock: { coal: 4 } })],
        cities: [...cities, { id: 'c2', realmId: 'r2' }],
      },
      'r1',
    )
    expect(held).toEqual({ iron: 5, food: 10, coal: 4 })
  })
})

describe('a Book on the topic card (T135.7)', () => {
  it('says what a Book of the next level the realm holds saves at an Academy', () => {
    const tc = topicCard(card({ books: { mining: 1 } }), [], 'mining', {}, 1440)
    expect(tc.book).toBe(
      'Your realm has a Book of it: at an Academy it costs 25% of its work and goods',
    )
  })

  it('counts what a level still takes by the Book at the Academy on it, as its progress is', () => {
    const full = topicLevel('mining', 1)
    const on = { ...academy, topic: 'mining' as const, scholars: 1 }
    const at = (book: 'book:mining:1' | null) =>
      topicCard(
        card({ academies: { a1: { ...on, book } }, progress: { mining: 0.5 } }),
        [],
        'mining',
        {},
        1440,
      )
    const food = (tc: ReturnType<typeof topicCard>) => tc.takes.find((t) => t.good === 'food')!
    const helped = Math.ceil(full.goods.food! * 0.25)
    expect(food(at(null)).takes).toBe(full.goods.food)
    expect(food(at('book:mining:1')).takes).toBe(helped)
    expect(food(at('book:mining:1')).left).toBe(Math.ceil(helped / 2))
    expect(at('book:mining:1').scholarDays).toBeCloseTo(at(null).scholarDays! * 0.25)
  })

  it('says what the realm must know first, and nothing for a Book of a level it knows', () => {
    const locked = topicCard(card({ books: { steel: 1 } }), [], 'steel', {}, 1440)
    expect(locked.book).toBe('Your realm has a Book of it: it helps once your realm knows Arms')
    const known = card({ known: { forestry: 2 }, books: { forestry: 2 } })
    expect(topicCard(known, [], 'forestry', {}, 1440).book).toBeUndefined()
  })
})
