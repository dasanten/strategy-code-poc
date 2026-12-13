import { describe, expect, it } from 'vitest'
import {
  buildProblemOn as buildHereProblem,
  nodeCornerOn as nodeFit,
} from '../../world/test-mirror.js'
import {
  TICKS_PER_GAME_DAY,
  TICKS_PER_GAME_YEAR,
  ticksForAge,
  RICHNESS_FACTOR,
  PATCH_SIZE,
  PATCH_REST_DAYS,
  PATCH_REGROW_DAYS,
  TICKS_PER_GAME_HOUR,
} from '@csp/balance'
import { buildMenu } from '@csp/lang-wasm'
import { MAX_WORKERS } from '../../building/building.js'
import { NODE_GOOD, NODE_WORKPLACE, UNEXPLORED } from '@csp/shared-types'
import { aboutTime } from '../../residents/estimates.js'
import {
  BUILD_MATERIALS,
  BUILD_WORK,
  WORK_OUTPUT_PER_DAY,
  AVERAGE_HORSE_STATS,
} from '../../world/narrowed.js'
import { Terrain } from '../../world/terrain.js'
import type {
  Building,
  City,
  Resident,
  SeenResident,
  SeenHorse,
  Richness,
  VeinWord,
  HaulOrder,
} from '@csp/shared-types'
import { ACTION_KEYS, orderGroupOf } from './actions.js'
import {
  residentActions,
  residentOrders,
  commandedCarriages,
  strangersCarriage,
  type ResidentHere,
} from './resident-orders.js'
import { gatherLine } from './vehicles-and-sites.js'
import { tileActions, thiefAmong, thiefOf, unhitcherOf } from './tile-actions.js'
import { type TileCard, type TileThings } from './tile-card.js'
import { building, carriage, here, ids, tile } from './test-tile.js'

describe('the actions on a tile’s card', () => {
  const actor = { id: 'r1', name: 'Ada' } as Resident

  describe('another realm’s carriage on the tile (`CONTEXT.md`: Stealing a carriage or horse)', () => {
    const tick = 100 * TICKS_PER_GAME_YEAR
    const person = (id: string, more: object = {}) =>
      ({
        id,
        name: id,
        owner: 'me',
        cityId: null,
        x: 5,
        y: 5,
        bornAt: 0,
        carried: {},
        order: null,
        ...more,
      }) as unknown as SeenResident
    const theirs = { ...carriage, realmId: 'them' }
    const horse = {
      id: 'h1',
      realmId: 'them',
      cityId: null,
      x: 5,
      y: 5,
      name: 'Rowan',
      stats: { ...AVERAGE_HORSE_STATS },
      bornAt: 0,
    } as unknown as SeenHorse
    const thing = (residents: SeenResident[], more: Partial<TileThings> = {}) => {
      const strangers = residents.filter((r) => r.owner !== 'me')
      return tile({
        carriages: [{ ...theirs, horseId: 'h1' }],
        horses: [horse],
        residents,
        strangers,
        tick,
        ...more,
      })
    }
    const row = (card: TileCard, actor?: { id: string }) =>
      tileActions(card, actor as Resident).find((a) => a.id === 'driveOff')

    it('offers Drive off, which says it is theft, with a resident of the Player’s there', () => {
      const card = thing([person('ada')])
      expect(card.driveOff).toEqual({
        carriageId: 'k1',
        residents: [{ id: 'ada', name: 'ada', problem: undefined }],
      })
      expect(row(card)).toEqual({ id: 'driveOff', label: 'Drive off (theft)', key: 'D' })
    })

    it('offers nothing with nobody of theirs on the tile, or on their own carriage', () => {
      expect(thing([person('away', { x: 6 })]).driveOff).toBeUndefined()
      expect(thing([person('st', { owner: 'them' })]).driveOff).toBeUndefined()
      expect(thing([person('ada')], { carriages: [carriage] }).driveOff).toBeUndefined()
    })

    it('offers nothing on a carriage of the alliance army they command', () => {
      const commanded = new Set(['k1'])
      expect(thing([person('ada')], { commandedCarriages: commanded }).driveOff).toBeUndefined()
      expect(
        commandedCarriages({ leaderId: 'me', army: [{ is: 'carriage', id: 'k1' }] }, 'me'),
      ).toEqual(commanded)
      expect(
        commandedCarriages({ leaderId: 'them', army: [{ is: 'carriage', id: 'k1' }] }, 'me').size,
      ).toBe(0)
    })

    it('greys it with the reason while it can’t be taken', () => {
      const reason = (...residents: SeenResident[]) => row(thing(residents))?.reason
      const armed = person('st', {
        owner: 'them',
        carried: { spear: 1 },
        equipped: { weapon: 'spear' },
      })
      expect(reason(person('ada'), armed)).toBe('an armed resident guards that carriage')
      expect(row(thing([person('ada'), armed]))?.disabled).toBe(true)
      // One of theirs armed there too lifts the guard.
      expect(
        reason(
          person('ada'),
          armed,
          person('bo', { carried: { sword: 1 }, equipped: { weapon: 'sword' } }),
        ),
      ).toBeUndefined()
      expect(reason(person('ada'), person('st', { owner: 'them', aboard: 'k1' }))).toBe(
        'someone is aboard that carriage',
      )
      const driving = {
        kind: 'drive',
        carriageId: 'k1',
        target: { x: 9, y: 5 },
        path: null,
        progress: 0,
      }
      expect(reason(person('ada'), person('st', { owner: 'them', order: driving }))).toBe(
        'someone is driving that carriage',
      )
      expect(reason(person('kid', { bornAt: tick }))).toBe('children can’t steal')
      const caravans = [{ id: 'cv1', carriageId: 'k1', driverId: 'drv', escortIds: ['esc'] }]
      const crew = (id: string, equipped: { weapon?: string } = {}) =>
        person(id, {
          owner: null,
          equipped,
          carried: equipped.weapon ? { [equipped.weapon]: 1 } : {},
        })
      const offering = (...others: ReturnType<typeof person>[]) =>
        row(thing([person('ada'), ...others], { caravans }))?.reason
      expect(offering()).toBeUndefined()
      expect(offering(crew('drv'))).toBe('its driver is still with that caravan’s carriage')
      expect(offering(crew('esc'))).toBeUndefined()
      expect(offering(crew('esc', { weapon: 'sword' }))).toBe(
        'its escort guards that caravan’s carriage',
      )
      const down = { ...horse, down: true as const }
      expect(row(thing([person('ada')], { horses: [down] }))?.reason).toBe('its horse is Down')
    })

    it('goes by what strangers see, with no horse hitched or none free', () => {
      const bare = { carriages: [{ ...theirs, horseId: null }] }
      expect(row(thing([person('ada')], { ...bare, horses: [] }))?.reason).toBe(
        'no horse here to pull that carriage',
      )
      // Their free horse goes with it, stolen too.
      expect(row(thing([person('ada')], { ...bare, horses: [horse] }))?.reason).toBeUndefined()
      const own = { ...horse, id: 'h2', realmId: 'me' }
      expect(row(thing([person('ada')], { ...bare, horses: [horse, own] }))?.reason).toBeUndefined()
    })

    describe('another realm’s free horse', () => {
      const loose = (residents: SeenResident[], more: Partial<TileThings> = {}) =>
        thing(residents, { carriages: [], ...more })
      const mount = (card: TileCard, actor?: { id: string }) =>
        tileActions(card, actor as Resident).find((a) => a.id === 'stealHorse')

      it('offers Mount, which says it is theft, with a resident of the Player’s there', () => {
        const card = loose([person('ada')])
        expect(card.stealHorse).toEqual({
          horseId: 'h1',
          residents: [{ id: 'ada', name: 'ada', problem: undefined }],
        })
        expect(mount(card)).toEqual({
          id: 'stealHorse',
          label: 'Mount their horse (theft)',
          key: 'M',
        })
      })

      it('offers nothing with nobody of theirs there, nor on their own or a hitched or ridden one', () => {
        expect(loose([person('away', { x: 6 })]).stealHorse).toBeUndefined()
        expect(loose([person('st', { owner: 'them' })]).stealHorse).toBeUndefined()
        const own = { ...horse, realmId: 'me' }
        expect(loose([person('ada')], { horses: [own] }).stealHorse).toBeUndefined()
        expect(thing([person('ada')]).stealHorse).toBeUndefined()
        const rider = person('st', { owner: 'them', riding: 'h1' })
        expect(loose([person('ada'), rider]).stealHorse).toBeUndefined()
      })

      it('greys it with the reason while it can’t be taken', () => {
        const reason = (card: TileCard) => mount(card)?.reason
        const armed = person('st', {
          owner: 'them',
          carried: { spear: 1 },
          equipped: { weapon: 'spear' },
        })
        expect(reason(loose([person('ada'), armed]))).toBe('an armed resident guards that horse')
        expect(mount(loose([person('ada'), armed]))?.disabled).toBe(true)
        expect(
          reason(
            loose([
              person('ada'),
              armed,
              person('bo', { carried: { sword: 1 }, equipped: { weapon: 'sword' } }),
            ]),
          ),
        ).toBeUndefined()
        const down = { ...horse, down: true as const }
        expect(reason(loose([person('ada')], { horses: [down] }))).toBe('that horse is Down')
        expect(reason(loose([person('kid', { bornAt: tick })]))).toBe('children can’t steal')
      })

      it('offers the one that can be taken of several, and the one picked last does it', () => {
        const down = { ...horse, id: 'h9', down: true as const }
        const card = loose([person('kid', { bornAt: tick }), person('ada')], {
          horses: [down, horse],
        })
        expect(card.stealHorse?.horseId).toBe('h1')
        expect(thiefAmong(card.stealHorse?.residents, { id: 'nobody' })?.id).toBe('ada')
        expect(thiefAmong(card.stealHorse?.residents, { id: 'kid' })?.problem).toBe(
          'children can’t steal',
        )
      })
    })

    describe('another realm’s horse by the Player’s own carriage', () => {
      const mine = { carriages: [{ ...carriage, horseId: null }] }
      const hitch = (card: TileCard) =>
        tileActions(card, undefined).find((a) => a.id === 'hitchOff')

      it('says it is theft before it steals', () => {
        const card = thing([person('ada')], mine)
        expect(card.hitchOff).toEqual({
          carriageId: carriage.id,
          horseId: 'h1',
          residents: [{ id: 'ada', name: 'ada', problem: undefined }],
        })
        expect(hitch(card)).toEqual({
          id: 'hitchOff',
          label: 'Drive with their horse (theft)',
          key: 'D',
        })
      })

      it('offers nothing with a horse of their own there or hitched', () => {
        const own = { ...horse, id: 'h2', realmId: 'me' }
        expect(thing([person('ada')], { ...mine, horses: [horse, own] }).hitchOff).toBeUndefined()
        const hitched = { carriages: [{ ...carriage, horseId: 'h2' }], horses: [horse, own] }
        expect(thing([person('ada')], hitched).hitchOff).toBeUndefined()
      })

      it('greys it with the reason while the horse is guarded', () => {
        const armed = person('st', {
          owner: 'them',
          carried: { spear: 1 },
          equipped: { weapon: 'spear' },
        })
        expect(hitch(thing([person('ada'), armed], mine))?.reason).toBe(
          'an armed resident guards that horse',
        )
      })
    })

    it('has the resident picked last do it when they are there, else the first who can', () => {
      const card = thing([person('kid', { bornAt: tick }), person('ada'), person('bo')])
      expect(thiefOf(card, { id: 'bo' })?.id).toBe('bo')
      expect(thiefOf(card, { id: 'nobody' })?.id).toBe('ada')
      expect(thiefOf(card, { id: 'kid' })?.problem).toBe('children can’t steal')
    })

    it('tells a stranger’s carriage from the Player’s', () => {
      expect(strangersCarriage(theirs, 'me')).toBe(true)
      expect(strangersCarriage(carriage, 'me')).toBe(false)
      expect(strangersCarriage(theirs, 'me', new Set(['k1']))).toBe(false)
      expect(strangersCarriage({ id: 'k9', realmId: null }, 'me')).toBe(true)
    })
  })

  it('unhitches a carriage’s horse by a grown resident of the realm on its tile', () => {
    const grown = (id: string, more: object = {}) =>
      ({
        id,
        name: id,
        owner: 'me',
        cityId: null,
        x: 5,
        y: 5,
        bornAt: 0,
        carried: {},
        ...more,
      }) as Resident
    const tick = 100 * TICKS_PER_GAME_YEAR
    const ada = grown('ada')
    const bo = grown('bo')
    const kid = grown('kid', { bornAt: tick })
    const away = grown('away', { x: 6 })
    const stranger = grown('st', { owner: 'them' })
    const residents = [kid, away, stranger, ada, bo]
    const card = tile({ carriages: [carriage], residents, strangers: [stranger], tick })
    expect(card.unhitch).toEqual({
      carriageId: 'k1',
      residents: [
        { id: 'ada', name: 'ada' },
        { id: 'bo', name: 'bo' },
      ],
    })
    expect(tileActions(card, undefined).map((a) => a.label)).toEqual([
      'Unhitch horse',
      'Add waypoint…',
    ])
    // The resident picked last when they may, else the first who may.
    expect(unhitcherOf(card, bo)).toBe('bo')
    expect(unhitcherOf(card, kid)).toBe('ada')
    // Nobody to do it, or no horse hitched: no button.
    expect(tile({ carriages: [carriage], residents: [kid], tick }).unhitch).toBeUndefined()
    const bare = tile({ carriages: [{ ...carriage, horseId: null }], residents, tick })
    expect(bare.unhitch).toBeUndefined()
  })

  it('lists someone Down on it and offers the resident picked last to Feed them', () => {
    const tick = 100 * TICKS_PER_GAME_YEAR
    const ana = { id: 'ana', name: 'Ana', owner: 'them', cityId: null, x: 5, y: 5, carried: {} }
    const down = { ...ana, down: true as const } as unknown as SeenResident
    const card = tile({ strangers: [down], residents: [down], tick })
    expect(card.lines).toContain('Ana · Another realm · Down')
    expect(card.downHere).toEqual([{ id: 'ana', name: 'Ana', x: 5, y: 5, down: true }])
    const feeder = (more: object) =>
      ({ id: 'r1', name: 'Ada', x: 6, y: 5, bornAt: 0, carried: { food: 2 }, ...more }) as Resident
    const feed = (r: Resident) => tileActions(card, r, tick, 64).find((a) => a.id === 'feed')
    expect(feed(feeder({}))).toEqual({
      id: 'feed',
      label: 'Feed Ana…',
      key: ACTION_KEYS.feed,
      opens: true,
    })
    expect(feed(feeder({ x: 9 }))).toMatchObject({
      disabled: true,
      reason: 'stand on or next to their tile to feed them',
    })
    expect(feed(feeder({ carried: {} }))).toMatchObject({ reason: 'no Food in hand' })
    expect(tileActions(card, undefined).some((a) => a.id === 'feed')).toBe(false)
  })

  it('shows what someone Down on it carries, for the realm’s residents there to take', () => {
    const at = (id: string, more: object = {}) =>
      ({ id, name: id, owner: 'me', cityId: null, x: 5, y: 5, carried: {}, ...more }) as Resident
    const ana = at('ana', { owner: 'them', down: true, carried: { stone: 3, food: 0 } })
    const empty = at('cid', { down: true })
    const ada = at('ada')
    const lying = at('bo', { down: true })
    const away = at('away', { x: 6 })
    const stranger = at('st', { owner: 'them' })
    const residents = [ana, empty, ada, lying, away, stranger]
    const card = tile({ residents, strangers: [ana, stranger] })
    // Someone Down carrying nothing is left out; nobody Down takes anything, nor anyone off the
    // tile or of another realm.
    expect(card.downGoods).toEqual([
      { residentId: 'ana', name: 'ana', goods: { stone: 3, food: 0 }, takers: [ada] },
    ])
    expect(card.lines).toContain('2 residents of other realms · 1 Down')
    expect(tile({ residents: [ana], strangers: [ana] }).lines[0]).toBe('ana · Another realm · Down')
    expect(tile({ residents: [ada] }).downGoods).toBeUndefined()
  })

  it('sends the resident picked last there', () => {
    const card = tile()
    expect(tileActions(card, actor).map((a) => a.label)).toEqual(['Send Ada here', 'Add waypoint…'])
    expect(tileActions(card, undefined).map((a) => a.id)).toEqual(['addWaypoint'])
  })

  describe('at a workplace (`CONTEXT.md`: Work here)', () => {
    const tick = 100 * TICKS_PER_GAME_YEAR
    const grown = { ...actor, bornAt: 0 } as Resident
    const labels = (card: TileCard, who: Resident) =>
      tileActions(card, who, tick).map((a) => a.label)

    it('sends the resident picked last to work it, and names a plain walk as only walking', () => {
      const card = tile({ buildings: [building({ kind: 'farm', cityId: 'c-me' })] })
      expect(labels(card, grown).slice(0, 2)).toEqual([
        'Send Ada to work here',
        'Only walk Ada here',
      ])
      const nobodys = tile({ buildings: [building({ kind: 'lumberCamp' })] })
      expect(labels(nobodys, grown)[0]).toBe('Send Ada to work here')
    })

    it('offers it at a site of a workplace too', () => {
      const site = building({ kind: 'quarry', site: { delivered: {}, work: 0 } })
      expect(labels(tile({ buildings: [site] }), grown)[0]).toBe('Send Ada to work here')
    })

    it('offers it at no workplace of another city, nor at a house', () => {
      const theirs = tile({ buildings: [building({ kind: 'farm', cityId: 'c-npc' })] })
      expect(labels(theirs, grown)[0]).toBe('Send Ada here')
      const house = tile({ buildings: [building({ kind: 'house', cityId: 'c-me' })] })
      expect(labels(house, grown)[0]).toBe('Send Ada here')
    })

    it('greys it for a child, and at a smithy, saying why', () => {
      const card = tile({ buildings: [building({ kind: 'farm', cityId: 'c-me' })] })
      const child = { ...actor, bornAt: tick } as Resident
      const work = tileActions(card, child, tick).find((a) => a.id === 'workHere')
      expect(work).toMatchObject({ disabled: true, reason: 'children can’t work' })
      const smithy = tile({ buildings: [building({ kind: 'smithy', cityId: 'c-me' })] })
      const forge = tileActions(smithy, grown, tick).find((a) => a.id === 'workHere')
      expect(forge?.disabled).toBe(true)
    })
  })

  it('opens or closes a gate of the Player’s own city, not another’s', () => {
    const own = tile({ buildings: [building({ kind: 'gate', cityId: 'c-me', closed: true })] })
    expect(tileActions(own, undefined).map((a) => a.label)).toEqual([
      'Open the gate',
      'Add waypoint…',
    ])
    const theirs = tile({ buildings: [building({ kind: 'gate', cityId: 'c-npc' })] })
    expect(tileActions(theirs, undefined).map((a) => a.id)).toEqual(['addWaypoint'])
  })

  it('offers nothing to do with a building only remembered, but still sends there', () => {
    const gate = { ...building({ kind: 'gate', cityId: 'c-me', closed: true }), seenAt: 0 }
    const card = tile({ lastSeen: { buildings: [gate], tick: 10 } })
    expect(tileActions(card, actor).map((a) => a.label)).toEqual(['Send Ada here', 'Add waypoint…'])
  })
})

describe('the card for a resource node', () => {
  const kinds = [
    ['forest', 'lumber camp', 'Lumber camp', 'wood', 'Woodcutting'],
    ['stone', 'quarry', 'Quarry', 'stone', 'Mining'],
    ['ironOre', 'mine', 'Mine', 'iron ore', 'Mining'],
    ['goldOre', 'mine', 'Mine', 'gold ore', 'Mining'],
  ] as const
  const fit = { x: 4, y: 5 }

  it.each(kinds)('says a %s node’s workplace can be built there when it fits', (k, name) => {
    const kind = NODE_WORKPLACE[k]
    const card = tile({ node: { kind: k, x: 5, y: 5, richness: 'normal' as const }, nodeFit: fit })
    expect(card.what).toBe('node')
    expect(card.lines[0]).toBe(`A ${name} can be built here`)
    const work = BUILD_WORK[kind]! / TICKS_PER_GAME_DAY
    const materials = Object.keys(BUILD_MATERIALS[kind]!).length > 0
    expect(card.lines[1]).toMatch(materials ? /^Needs \d+ \w+/ : /^Needs no materials/)
    expect(card.lines[1]).toContain(`${work} game days of one resident’s work`)
    expect(card.buildHere).toEqual({ kind, at: fit })
  })

  it.each(kinds)('says what a %s node’s workplace makes, teaches and takes', (k, ...rest) => {
    const [, , good, skill] = rest
    const kind = NODE_WORKPLACE[k]
    const card = tile({ node: { kind: k, x: 5, y: 5, richness: 'normal' as const }, nodeFit: fit })
    expect(card.lines).toContain(`Makes ${good} · teaches ${skill}`)
    expect(card.lines).toContain(
      `Up to ${MAX_WORKERS[kind]} workers · about ${WORK_OUTPUT_PER_DAY[NODE_GOOD[k]]} ${good} each a game day at average Strength`,
    )
  })

  it.each(kinds)('says there is no room on a %s node where it doesn’t fit', (k, name) => {
    const card = tile({ node: { kind: k, x: 5, y: 5, richness: 'normal' as const } })
    expect(card.lines[0]).toBe(`No room for a ${name} here`)
    expect(card.buildHere).toEqual({ kind: NODE_WORKPLACE[k], at: undefined })
  })

  it.each(kinds)('keeps the short line on a %s node built over', (k) => {
    const workplace = building({ kind: NODE_WORKPLACE[k], cityId: null })
    const card = tile({
      node: { kind: k, x: 5, y: 5, richness: 'normal' as const },
      buildings: [workplace],
      nodeFit: fit,
    })
    expect(card.what).toBe('building')
    const [, , , good] = kinds.find(([kind]) => kind === k)!
    const perDay = WORK_OUTPUT_PER_DAY[NODE_GOOD[k]]
    const words = { forest: 'forest', stone: 'stone', ironOre: 'iron ore', goldOre: 'gold ore' }[k]
    expect(card.lines).toContain(
      `On a normal ${words} node · about ${perDay} ${good} each a game day at average Strength`,
    )
    expect(card.lines.some((l) => l.includes('can be built'))).toBe(false)
    expect(card.buildHere).toBeUndefined()
  })

  it('says a node’s richness and what a worker makes there by it (`CONTEXT.md`: Richness)', () => {
    const iron = WORK_OUTPUT_PER_DAY.ironOre!
    const node = (richness: Richness) => ({ kind: 'ironOre' as const, x: 5, y: 5, richness })
    const poor = tile({ node: node('poor'), nodeFit: fit })
    expect(poor.lines).toContain(`Poor: ${RICHNESS_FACTOR.poor} times what a normal node makes`)
    const day = (factor: number) => Math.round(iron * factor * 10) / 10
    expect(poor.lines).toContain(
      `Up to ${MAX_WORKERS.mine} workers · about ${day(RICHNESS_FACTOR.poor)} iron ore each a game day at average Strength`,
    )
    const mine = building({ kind: 'mine', cityId: null })
    const rich = tile({ node: node('rich'), buildings: [mine], nodeFit: fit })
    expect(rich.lines).toContain(
      `On a rich iron ore node · about ${day(RICHNESS_FACTOR.rich)} iron ore each a game day at average Strength`,
    )
  })

  it('says how the vein stands on the workplace card of whoever works it, in words (`CONTEXT.md`: Running dry)', () => {
    const node = { kind: 'ironOre' as const, x: 5, y: 5, richness: 'rich' as const }
    const mine = building({ kind: 'mine', cityId: null })
    const card = (vein?: VeinWord) =>
      tile({
        node,
        buildings: [mine],
        nodeFit: fit,
        ...(vein ? { veins: { [mine.id]: vein } } : {}),
      })
    expect(card('plenty').lines).toContain('Vein: plenty')
    expect(card('thinning').lines).toContain('Vein: thinning')
    expect(card('nearlyGone').lines).toContain('Vein: nearly gone')
    expect(card('endless').lines).toContain('Vein: never runs dry')
    // A realm not working it is sent no word, and its card says nothing of the vein.
    expect(card().lines.some((l) => l.startsWith('Vein'))).toBe(false)
  })

  it('is named after the node’s kind', () => {
    expect(tile({ node: { kind: 'forest', x: 5, y: 5, richness: 'normal' as const } }).title).toBe(
      'Forest node',
    )
    expect(tile({ node: { kind: 'ironOre', x: 5, y: 5, richness: 'normal' as const } }).title).toBe(
      'Iron ore node',
    )
  })
})

describe('where a node’s workplace fits on what the Player knows', () => {
  const SIZE = 64
  const seen = { buildings: [] as Building[], cities: [] as City[] }
  const forest = { kind: 'forest' as const, x: 10, y: 10, richness: 'normal' as const }
  const nodes = [forest]
  const nodeAt = (x: number, y: number) => nodes.find((n) => n.x === x && n.y === y)
  const lookup = (at: (x: number, y: number) => number) => ({ size: SIZE, at })

  it('lays it out with the node’s own tile north-west on open, explored land', () => {
    expect(
      nodeFit(
        forest,
        seen,
        nodeAt,
        lookup(() => Terrain.Forest),
      ),
    ).toEqual({ x: 10, y: 10 })
  })

  it('moves the footprint round a building in the way, and finds none when it is boxed in', () => {
    const east = building({ kind: 'house', x: 11, y: 9 })
    const within = { ...seen, buildings: [east] }
    expect(
      nodeFit(
        forest,
        within,
        nodeAt,
        lookup(() => Terrain.Forest),
      ),
    ).toEqual({ x: 9, y: 10 })
    const water = lookup((x, y) => (x === 9 && y === 11 ? Terrain.Lake : Terrain.Forest))
    const west = building({ id: 'b-house-2', kind: 'house', x: 9, y: 8 })
    const boxed = { ...seen, buildings: [east, west] }
    expect(nodeFit(forest, boxed, nodeAt, water)).toBeUndefined()
  })

  it('doesn’t lay it out on unexplored land', () => {
    expect(
      nodeFit(
        forest,
        seen,
        nodeAt,
        lookup(() => UNEXPLORED),
      ),
    ).toBeUndefined()
  })
})

describe('what the build menu offers off a node, and why a kind can’t go here', () => {
  const SIZE = 64
  const plains = { size: SIZE, at: () => Terrain.Plains }
  const hall = building({ id: 'hall', kind: 'townHall', cityId: 'c1', x: 20, y: 20 })
  const seen = {
    buildings: [hall],
    cities: [
      { id: 'c1', name: 'Ashford', realmId: 'me', townHallId: 'hall', occupation: null },
    ] as City[],
  }
  const noNodes = () => undefined

  it('lists town hall, storage, wall and gate with everything else that goes off a node', () => {
    const menu = buildMenu(undefined)
    expect(menu).toEqual(expect.arrayContaining(['townHall', 'house', 'storage', 'wall', 'gate']))
    expect(menu).toEqual(expect.arrayContaining(['farm', 'stable', 'smelter', 'mint', 'smithy']))
    expect(menu).not.toContain('road')
    expect(buildMenu({ kind: 'forest' })).toEqual(['lumberCamp'])
  })

  it('says a house goes in a city’s area, and lets a storage go outside one', () => {
    expect(buildHereProblem('house', 23, 20, seen, noNodes, plains)).toBeUndefined()
    expect(buildHereProblem('house', 50, 50, seen, noNodes, plains)).toBe(
      'a house goes in a city’s area',
    )
    // An outpost storage (`CONTEXT.md`: Outpost storage).
    expect(buildHereProblem('storage', 50, 50, seen, noNodes, plains)).toBeUndefined()
    // Walls and gates go anywhere off Mountain and nodes.
    expect(buildHereProblem('wall', 50, 50, seen, noNodes, plains)).toBeUndefined()
    expect(buildHereProblem('gate', 50, 50, seen, noNodes, plains)).toBeUndefined()
  })

  it('says why on taken tiles, nodes and Mountain', () => {
    expect(buildHereProblem('wall', 21, 21, seen, noNodes, plains)).toBe(
      'there is already a building there',
    )
    const forestAt = (x: number, y: number) =>
      x === 51 && y === 51
        ? { kind: 'forest' as const, x, y, richness: 'normal' as const }
        : undefined
    expect(buildHereProblem('townHall', 50, 50, seen, forestAt, plains)).toBe(
      'a townHall goes off any resource node, and not on Mountain',
    )
    const mountain = { size: SIZE, at: () => Terrain.Mountain }
    expect(buildHereProblem('gate', 50, 50, seen, noNodes, mountain)).toBe(
      'a gate goes off any resource node, and not on Mountain',
    )
  })
})

describe('Build a … here on a node’s card', () => {
  const adult = { id: 'r1', name: 'Ada', bornAt: -ticksForAge(30) } as Resident
  const child = { id: 'r2', name: 'Pip', bornAt: -ticksForAge(5) } as Resident
  const node = { kind: 'forest' as const, x: 5, y: 5, richness: 'normal' as const }
  const build = (card: ReturnType<typeof tile>, actor: Resident | undefined) =>
    tileActions(card, actor, 0).find((a) => a.id === 'build')

  it('has the resident picked last build there, on key B', () => {
    const a = build(tile({ node, nodeFit: { x: 5, y: 5 } }), adult)
    expect(a).toMatchObject({ label: 'Build a lumber camp here', key: 'B' })
    expect(a?.disabled).toBeUndefined()
    expect(build(tile({ node, nodeFit: { x: 5, y: 5 } }), undefined)).toBeUndefined()
  })

  it('is turned off with the reason where it doesn’t fit or for a child', () => {
    expect(build(tile({ node }), adult)).toMatchObject({
      disabled: true,
      reason: 'no room for a lumber camp here',
    })
    expect(build(tile({ node, nodeFit: { x: 5, y: 5 } }), child)).toMatchObject({
      disabled: true,
      reason: 'children can’t build',
    })
  })

  it('isn’t offered on a node built over', () => {
    const camp = building({ kind: 'lumberCamp' })
    expect(build(tile({ node, buildings: [camp], nodeFit: { x: 5, y: 5 } }), adult)).toBeUndefined()
  })
})

describe('a carriage on the tile card (`CONTEXT.md`: Goods on cards)', () => {
  const storage = building({ id: 'b-store', kind: 'storage', cityId: 'c-me', x: 1, y: 1 })
  const route = (more: Partial<HaulOrder> = {}): HaulOrder & { kind: 'haul' } => ({
    kind: 'haul',
    carriageId: carriage.id,
    from: { x: 1, y: 1 },
    to: { x: 20, y: 20 },
    goods: ['stone'],
    returnGoods: [],
    keepFood: 2,
    stop: 'to',
    phase: 'driving',
    path: [
      [6, 6],
      [7, 7],
    ],
    progress: 0,
    moving: null,
    ...more,
  })
  const ana = (order: (HaulOrder & { kind: 'haul' }) | null) =>
    ({ id: 'ana', name: 'Ana', x: 5, y: 5, order }) as SeenResident

  it('names its owner on its own card, and only its section otherwise', () => {
    const card = tile({ carriages: [carriage] })
    expect(card.lines[0]).toBe('Yours')
    expect(card.carriage?.title).toBe('Carriage (yours)')
  })

  it('shows its driver, the haul route by its stops, the leg it is on and when it arrives', () => {
    const r = ana(route())
    const card = tile({
      carriages: [carriage],
      buildings: [storage],
      residents: [r],
      arrivesIn: (x) => (x.id === 'ana' ? 3 * TICKS_PER_GAME_HOUR : undefined),
    })
    expect(card.carriage?.driver).toEqual({ id: 'ana', name: 'Ana', pick: true })
    expect(card.carriage?.route).toEqual({
      stops: 'Eastmere storage → 20, 20',
      leg: `Leg 1 of 2 · ${aboutTime(3 * TICKS_PER_GAME_HOUR)}`,
    })
    // Back to the first stop, the second leg; without an estimate, the tiles to go.
    const back = tile({
      carriages: [carriage],
      buildings: [storage],
      residents: [ana(route({ stop: 'from' }))],
    })
    expect(back.carriage?.route?.leg).toBe('Leg 2 of 2 · 2 tiles to go')
    const finding = tile({ carriages: [carriage], residents: [ana(route({ path: null }))] })
    expect(finding.carriage?.route?.leg).toBe('Leg 1 of 2 · finding the way')
  })

  it('says what is done at a stop, and names an army the route supplies', () => {
    const at = (more: Partial<HaulOrder>) =>
      tile({ carriages: [carriage], buildings: [storage], residents: [ana(route(more))] }).carriage
        ?.route?.leg
    expect(at({ stop: 'from', phase: 'loading' })).toBe('Loading at Eastmere storage')
    expect(at({ stop: 'to', phase: 'loading' })).toBe('Unloading at 20, 20')
    expect(at({ stop: 'to', phase: 'loading', returnGoods: ['food'] })).toBe(
      'Unloading and loading at 20, 20',
    )
    const army = tile({
      carriages: [carriage],
      residents: [ana(route({ toArmy: 'a1' }))],
      armies: [{ id: 'a1', name: 'Vanguard' }],
    })
    expect(army.carriage?.route?.stops).toBe('1, 1 → Vanguard')
  })

  it('has no driver or route standing idle', () => {
    const card = tile({ carriages: [carriage], residents: [ana(null)] })
    expect(card.carriage?.driver).toBeUndefined()
    expect(card.carriage?.route).toBeUndefined()
    // Someone else's order on another carriage doesn't make them its driver.
    const other = tile({ carriages: [carriage], residents: [ana(route({ carriageId: 'k9' }))] })
    expect(other.carriage?.driver).toBeUndefined()
  })

  it('shows another realm’s carriage only by how heavily it is loaded, its driver by name, no route', () => {
    const { id, x, y, horseId } = carriage
    const theirs = {
      id,
      x,
      y,
      horseId,
      realmId: 'r-other',
      cityId: null,
      loadLevel: 'heavy' as const,
    }
    const cid = {
      ...ana(route()),
      id: 'cid',
      name: 'Cid',
      owner: 'r-other',
      carried: {},
    } as SeenResident
    const card = tile({ carriages: [theirs], residents: [cid], strangers: [cid] })
    expect(card.lines[0]).toBe('Another realm')
    expect(card.carriage).toEqual({
      title: 'Carriage (another realm)',
      load: { text: 'Heavily loaded' },
      noHorse: 'Horse hitched',
      driver: { id: 'cid', name: 'Cid', pick: false },
    })
  })
})

describe('Rally the crew on the Leader’s card (`CONTEXT.md`: Rallying the crew)', () => {
  const rallyRow = (h: ResidentHere) => residentActions(h).find((a) => a.id === 'rally')
  it('is offered, under Work & build, to the Player’s Leader only', () => {
    expect(rallyRow(here())).toBeUndefined()
    const row = rallyRow(here({ rally: { problem: undefined } }))
    expect(row).toMatchObject({ label: 'Rally the crew', key: ACTION_KEYS.rally })
    expect(row?.disabled).toBeUndefined()
    expect(orderGroupOf('rally')).toBe('work')
  })

  it('is greyed out saying why elsewhere or with no Zeal left', () => {
    for (const reason of ['not at a workplace or construction site', 'no Zeal left']) {
      expect(rallyRow(here({ rally: { problem: reason } }))).toMatchObject({
        disabled: true,
        reason,
      })
    }
  })
})

describe('Gather (CONTEXT.md: Gathering, Patch, Gather)', () => {
  it('is offered to a grown resident, opening its form, and not to a child or one carrying a child', () => {
    const gather = residentActions(here()).find((a) => a.id === 'gather')
    expect(gather).toMatchObject({ label: 'Gather…', opens: true, key: ACTION_KEYS.gather })
    expect(ids(here({ adult: false }))).not.toContain('gather')
    expect(residentOrders(here({ adult: false })).missing.gather).toBe('children can’t gather')
    expect(ids(here({ carrying: true }))).not.toContain('gather')
    expect(residentOrders(here({ carrying: true })).missing.gather).toMatch(/child/)
  })

  it('tells on a tile card what a tile gives by hand and how its patch stands', () => {
    const day = TICKS_PER_GAME_DAY
    expect(gatherLine(Terrain.Plains, undefined, 0)).toBeUndefined()
    expect(gatherLine(Terrain.Forest, undefined, 0)).toBe('Gather by hand: wood, food')
    expect(gatherLine(Terrain.Hills, undefined, 0)).toBe('Gather by hand: stone')
    // Half used, just now.
    expect(gatherLine(Terrain.Forest, { left: 12.6, at: 100 }, 100)).toBe(
      `Gather by hand: wood, food · 12 of ${PATCH_SIZE} left`,
    )
    // Picked over: full again after its rest and its regrowth.
    const full = (PATCH_REST_DAYS + PATCH_REGROW_DAYS) * day
    expect(gatherLine(Terrain.Forest, { left: 0, at: 0 }, 0)).toBe(
      `Gather by hand: wood, food · picked over, full again in ${aboutTime(full)}`,
    )
    // Grown back full: no more to say.
    expect(gatherLine(Terrain.Forest, { left: 0, at: 0 }, full)).toBe('Gather by hand: wood, food')
  })

  it('puts the line on the card of an open forest tile, not under a road or on a node', () => {
    const patch = { id: 'patch:5,5', x: 5, y: 5, left: 0, at: 0 }
    const open = tile({ terrain: Terrain.Forest, patch, tick: 0 })
    expect(open.lines.some((l) => l.startsWith('Gather by hand: wood, food · picked over'))).toBe(
      true,
    )
    const road = { id: 'r1', kind: 'road' as const, cityId: null, x: 5, y: 5 }
    const under = tile({ terrain: Terrain.Forest, patch, tick: 0, buildings: [road] })
    expect(under.lines.some((l) => l.startsWith('Gather by hand'))).toBe(false)
  })
})
