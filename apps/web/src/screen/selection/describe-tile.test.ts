import { describe, expect, it } from 'vitest'
import {
  CARRIAGE_CAPACITY,
  OCCUPATION_GAME_DAYS,
  MAP_SIZE,
  MAX_HEALTH,
  MAX_HUNGER,
  STABLE_BREED_DAYS,
  STABLE_CAPACITY,
  STABLE_FEED_DAYS,
  HORSE_FOOD_PER_DAY,
  horseFoodFactor,
  TICKS_PER_GAME_DAY,
  TICKS_PER_GAME_YEAR,
  PASSENGER_WEIGHT,
  BOAT_CAPACITY,
  RAM_CREW,
  RAM_STRENGTH,
  SHIP_CAPACITY,
  SHIP_MIN_CREW,
  ticksForAge,
} from '@csp/balance'
import { rebuildWork, stockWeight } from '@csp/lang-wasm'
import { FOOTPRINT, footprintTiles } from '../../building/footprint.js'
import { MAX_WORKERS } from '../../building/building.js'
import { timeLeft } from '../../residents/estimates.js'
import { BUILD_MATERIALS } from '../../world/narrowed.js'
import type { Building, Horse, Resident, SeenResident, SeenHorse } from '@csp/shared-types'
import { BUILDING_NAMES } from '../../map/palette.js'
import { ACTION_KEYS } from './actions.js'
import { residentActions, type ResidentHere } from './resident-orders.js'
import { riddenHorseLine, strangersOnTile } from './tile-lists.js'
import { feedTargetLabel, feedTargets } from './building-lines.js'
import { tileActions, boaterOf, pusherOf } from './tile-actions.js'
import { building, carriage, here, pile, tile } from './test-tile.js'

describe('the card for a tower (CONTEXT.md: Tower)', () => {
  it('shows on every tile of it, saying what it is of', () => {
    const tower = { id: 't1', kind: 'tower' as const, cityId: 'c-me', x: 4, y: 4 }
    expect(tile({ buildings: [tower] }).lines).toContain('Of wood')
    const stone = tile({ buildings: [{ ...tower, material: 'stone' as const }] })
    expect(stone.lines).toContain('Of stone')
    expect(stone.what).toBe('building')
  })
})

describe('the card for a tile with a siege machine', () => {
  const ram = {
    id: 'm1',
    kind: 'ram' as const,
    realmId: 'me',
    x: 5,
    y: 5,
    crewIds: ['a', 'b'],
  }
  const actor = (id: string, x = 9, more: Partial<Resident> = {}) =>
    ({ id, name: id, x, y: 5, bornAt: -1e9, ...more }) as unknown as Resident

  it('shows a ram with its owner, its crew against what it needs, and its damage', () => {
    const card = tile({ machines: [{ ...ram, damage: RAM_STRENGTH / 4 }] })
    expect(card).toMatchObject({ title: 'Ram', rel: 'own', what: 'carriage' })
    expect(card.lines).toEqual([
      'Yours',
      `Crew 2 of ${RAM_CREW}: needs ${RAM_CREW - 2} more to be pushed`,
      'Damaged: 25%',
      'Tile 5, 5',
    ])
    expect(card.machine).toMatchObject({ id: 'm1', own: true, short: RAM_CREW - 2 })
    const theirs = tile({ machines: [{ ...ram, realmId: 'r2' }] })
    expect(theirs.machine?.own).toBe(false)
  })

  it('shows a ram site in the field on a card of its own, with what it still needs', () => {
    const site = {
      id: 'rs',
      kind: 'ram' as const,
      cityId: null,
      x: 5,
      y: 5,
      site: { delivered: { wood: 10 }, work: 0 },
    }
    const card = tile({ buildings: [site] })
    expect(card).toMatchObject({ title: 'Ram site', what: 'building' })
    expect(card.sites?.length).toBe(1)
  })

  it('offers its crew to ram the gate of another realm next to it, once enough (CONTEXT.md: Ram)', () => {
    const gate = { id: 'g1', kind: 'gate' as const, cityId: 'c-npc', x: 6, y: 5 }
    const wall = { id: 'w1', kind: 'wall' as const, cityId: 'c-npc', x: 6, y: 4 }
    const own = { id: 'w2', kind: 'wall' as const, cityId: 'c-me', x: 4, y: 5 }
    const card = tile({ machines: [ram], buildings: [wall, gate, own] })
    expect(card.machine?.ramAt).toEqual({ id: 'g1', name: 'gate' })
    const row = tileActions(card, actor('a')).find((a) => a.id === 'ram')
    expect(row).toMatchObject({
      label: 'Ram the gate',
      disabled: true,
      reason: `the ram needs ${RAM_CREW - 2} more crew to strike`,
    })
    // Nothing of another realm next to it: nothing to ram.
    expect(tile({ machines: [ram], buildings: [own] }).machine?.ramAt).toBeUndefined()
  })

  it('lets the resident picked last crew it, its crew push it once enough, its realm tear it down', () => {
    const card = tile({ machines: [ram] })
    const ids = (r: Resident | undefined) => tileActions(card, r).map((a) => a.id)
    // From anywhere a resident of the realm walks over to crew it.
    expect(ids(actor('c'))).toEqual(expect.arrayContaining(['crew', 'push']))
    expect(ids(actor('a'))).not.toContain('crew')
    // Below its crew size the push is greyed out, saying why.
    const push = tileActions(card, actor('a')).find((a) => a.id === 'push')
    expect(push).toMatchObject({
      label: 'Push the ram to…',
      disabled: true,
      reason: `the ram needs ${RAM_CREW - 2} more crew to be pushed`,
    })
    const full = tile({ machines: [{ ...ram, crewIds: ['a', 'b', 'c', 'd'].slice(0, RAM_CREW) }] })
    expect(tileActions(full, actor('a')).find((a) => a.id === 'push')?.disabled).toBeUndefined()
    expect(pusherOf(full, actor('b'))).toBe('b')
    expect(pusherOf(full, actor('z'))).toBe('a')
    // Only on its tile is it torn down.
    expect(ids(actor('a'))).not.toContain('tearDown')
    expect(ids(actor('a', 5))).toContain('tearDown')
    // Another realm's ram offers none of it.
    const theirs = tile({ machines: [{ ...ram, realmId: 'r2' }] })
    expect(ids(actor('c', 5))).toContain('crew')
    expect(tileActions(theirs, actor('c', 5)).map((a) => a.id)).not.toContain('crew')
  })
})

describe('the card for a tile', () => {
  it('shows a boat on the water with its owner and load, what it holds only to its own realm', () => {
    const boat = {
      id: 'v1',
      kind: 'boat' as const,
      crewIds: [] as string[],
      realmId: 'me',
      x: 5,
      y: 5,
      loadLevel: 'light' as const,
      passengerIds: [],
    }
    const ours = tile({ vessels: [{ ...boat, load: { wood: 10 } }] })
    expect(ours).toMatchObject({ title: 'Boat', rel: 'own', what: 'carriage' })
    expect(ours.lines[0]).toBe('Yours')
    expect(ours.carriage).toMatchObject({ title: 'Boat (yours)', goods: { wood: 10 } })
    expect(ours.carriage?.load.text).toMatch(new RegExp(`/ ${BOAT_CAPACITY} kg$`))
    const theirs = tile({ vessels: [{ ...boat, realmId: 'r2' }] })
    expect(theirs.carriage?.load).toEqual({ text: 'Lightly loaded' })
    expect(theirs.carriage?.goods).toBeUndefined()
  })

  it('shows a ship on a card of its own, its load against what a ship holds', () => {
    const ship = {
      id: 'ship1',
      kind: 'ship' as const,
      crewIds: [] as string[],
      realmId: 'me',
      x: 5,
      y: 5,
      loadLevel: 'empty' as const,
      load: {},
      passengerIds: [],
    }
    const ours = tile({ vessels: [ship] })
    expect(ours).toMatchObject({ title: 'Ship', rel: 'own', what: 'carriage' })
    expect(ours.carriage).toMatchObject({ title: 'Ship (yours)' })
    expect(ours.carriage?.load.text).toBe(`0 / ${SHIP_CAPACITY} kg`)
    // Its crew, and that it can't sail without enough of them (`CONTEXT.md`: Crew).
    expect(ours.carriage?.crew).toEqual({
      residents: [],
      sail: `needs ${SHIP_MIN_CREW} more crew to sail`,
    })
    // Nobody boards it from the shore: only from the haven it is docked at.
    const ana = { id: 'ana', name: 'ana', owner: 'me', x: 4, y: 5, order: null } as SeenResident
    expect(tile({ vessels: [ship], residents: [ana] }).boat).toBeUndefined()
  })

  it('lets the Player’s residents on its haven board a docked ship, and names its crew', () => {
    const haven = { id: 'h1', kind: 'haven', x: 2, y: 4, cityId: null } as Building
    const at = (id: string, x: number, y: number, more: Partial<SeenResident> = {}) =>
      ({ id, name: id, owner: 'me', x, y, order: null, ...more }) as SeenResident
    const ship = {
      id: 'ship1',
      kind: 'ship' as const,
      crewIds: ['cid'],
      realmId: 'me',
      x: 5,
      y: 5,
      dockedAt: 'h1',
      loadLevel: 'empty' as const,
      load: {},
      passengerIds: [] as string[],
    }
    const card = tile({
      vessels: [ship],
      buildings: [haven],
      residents: [at('ana', 2, 4), at('shore', 5, 6), at('cid', 5, 5, { aboard: 'ship1' })],
    })
    expect(card.boat).toMatchObject({
      vesselId: 'ship1',
      name: 'Ship',
      board: [{ id: 'ana', problem: undefined }],
      getOff: [{ id: 'cid' }],
    })
    expect(card.carriage?.crew).toEqual({
      residents: [{ id: 'cid', name: 'cid', pick: true }],
      sail: `needs ${SHIP_MIN_CREW - 1} more crew to sail`,
    })
  })

  it('opens a choice to board a ship as crew or as a passenger', () => {
    const board = (more: Partial<ResidentHere>) =>
      residentActions(here({ boatToBoard: true, ...more })).filter((a) => a.id === 'board')
    expect(board({ shipToBoard: true })).toEqual([
      expect.objectContaining({ label: 'Board ship…', opens: true, key: ACTION_KEYS.board }),
    ])
    expect(board({})[0]).toMatchObject({ label: 'Board boat' })
  })

  it('shows a ship site on its haven’s card under a head of its own', () => {
    const haven = { id: 'h1', kind: 'haven', x: 3, y: 3, cityId: null } as Building
    const site = {
      id: 's1',
      kind: 'ship',
      x: 5,
      y: 5,
      site: { delivered: {}, work: 0 },
    } as unknown as Building
    const card = tile({ buildings: [haven, site] })
    expect(card.sites?.map((s) => s.title)).toContain('Ship site')
    expect(tile({ buildings: [site] }).title).toBe('Ship site')
  })

  it('names a boat’s passengers, counted against what it holds', () => {
    const ana = { id: 'ana', name: 'Ana', x: 5, y: 5, aboard: 'boat1' } as SeenResident
    const boat = {
      id: 'boat1',
      kind: 'boat' as const,
      crewIds: [] as string[],
      realmId: 'me',
      x: 5,
      y: 5,
      loadLevel: 'light' as const,
      load: { wood: 10 },
      passengerIds: ['ana'],
    }
    const card = tile({ vessels: [boat], residents: [ana] })
    expect(card.carriage?.passengers).toEqual({
      residents: [{ id: 'ana', name: 'Ana', pick: true }],
      weight: `${PASSENGER_WEIGHT} kg of it people`,
    })
    expect(card.carriage?.load.text).toBe(`${10 + PASSENGER_WEIGHT} / ${BOAT_CAPACITY} kg`)
    // Its rower is named on a row of their own and weighs nothing against it.
    const bo = { id: 'bo', name: 'Bo', x: 5, y: 5, aboard: 'boat1' } as SeenResident
    const rowed = tile({ vessels: [{ ...boat, rowerId: 'bo' }], residents: [ana, bo] })
    expect(rowed.carriage?.rower).toEqual({ id: 'bo', name: 'Bo', pick: true })
    expect(rowed.carriage?.load.text).toBe(`${10 + PASSENGER_WEIGHT} / ${BOAT_CAPACITY} kg`)
  })

  it('lets the Player’s residents beside their boat board it, and its passengers get off', () => {
    const at = (id: string, x: number, more: Partial<SeenResident> = {}) =>
      ({ id, name: id, owner: 'me', x, y: 5, order: null, ...more }) as SeenResident
    const boat = {
      id: 'boat1',
      kind: 'boat' as const,
      crewIds: [] as string[],
      realmId: 'me',
      x: 5,
      y: 5,
      loadLevel: 'empty' as const,
      load: {},
      passengerIds: ['cid'],
    }
    const ana = at('ana', 4)
    const bo = at('bo', 6, { riding: 'h1' })
    const cid = at('cid', 5, { aboard: 'boat1' })
    const far = at('far', 2)
    const card = tile({ vessels: [boat], residents: [ana, bo, cid, far] })
    expect(card.boat).toEqual({
      vesselId: 'boat1',
      name: 'Boat',
      board: [
        { id: 'ana', name: 'ana', problem: undefined },
        { id: 'bo', name: 'bo', problem: 'no horse goes aboard: dismount first' },
      ],
      getOff: [{ id: 'cid', name: 'cid' }],
    })
    const action = (actor?: SeenResident) =>
      tileActions(card, actor as unknown as Resident).find((a) => a.id === 'board')
    expect(action(ana)).toMatchObject({ label: 'Board boat', key: ACTION_KEYS.board })
    expect(action(bo)).toMatchObject({
      disabled: true,
      reason: 'no horse goes aboard: dismount first',
    })
    expect(action(cid)?.label).toBe('Get off')
    expect(boaterOf(card, cid)).toEqual({ id: 'cid', getOff: true, problem: undefined })
    // Someone else's boat offers nothing.
    expect(tile({ vessels: [{ ...boat, realmId: 'r2' }], residents: [ana] }).boat).toBeUndefined()
  })

  it('shows a boat site on a haven under a head of its own', () => {
    const haven = building({ kind: 'haven', cityId: 'c-me', x: 4, y: 4 })
    const site = building({ kind: 'boat', site: { delivered: {}, work: 0 } })
    const card = tile({ buildings: [haven, site] })
    expect(card.title).toBe('Eastmere haven')
    expect(card.sites?.[0]).toMatchObject({ title: 'Boat site' })
  })

  it('says who occupies a town hall in sight and the game days left (`CONTEXT.md`: Occupying a town hall)', () => {
    const hall = (cityId: string) => building({ kind: 'townHall', cityId, x: 4, y: 4 })
    const cities = [
      { id: 'c-me', name: 'Eastmere', realmId: 'me', occupation: { realmId: 'r2', since: 0 } },
      { id: 'c-npc', name: 'Oakhollow', realmId: null, occupation: { realmId: 'me', since: 0 } },
    ]
    const realms = [{ realmId: 'r2', realm: 'Northmarch' }]
    const mine = tile({ buildings: [hall('c-me')], cities, realms, tick: 0 })
    expect(mine.occupation).toEqual({
      text: `Occupied by Northmarch, ${OCCUPATION_GAME_DAYS} game days left`,
      warning: true,
      realmId: 'r2',
    })
    const theirs = tile({ buildings: [hall('c-npc')], cities, realms, tick: 0 })
    expect(theirs.occupation).toMatchObject({ warning: false })
    expect(theirs.occupation?.text).toMatch(/^Occupied by you,/)
    // Not occupied, or another building of an occupied city: nothing.
    expect(tile({ buildings: [hall('c-npc')] }).occupation).toBeUndefined()
    const farm = building({ kind: 'farm', cityId: 'c-me' })
    expect(tile({ buildings: [farm], cities, realms }).occupation).toBeUndefined()
  })

  it('is named after a building on it, in its owner’s colour', () => {
    const card = tile({ buildings: [building({ kind: 'farm', cityId: 'c-me' })] })
    expect(card).toMatchObject({ title: 'Eastmere farm', rel: 'own', what: 'building' })
    expect(card.lists?.[0]).toMatchObject({ title: 'Crew', count: `1 / ${MAX_WORKERS.farm}` })
  })

  it('lists a farm’s crew in sight as rows with their meters, the Player’s own to open', () => {
    const farm = building({ kind: 'farm', cityId: 'c-me' })
    const working = {
      kind: 'workAt',
      buildingId: farm.id,
      at: { x: farm.x, y: farm.y },
      progress: 0,
    }
    const ana = {
      id: 'ana',
      name: 'Ana',
      owner: 'me',
      cityId: 'c-me',
      order: working,
      health: MAX_HEALTH,
      hunger: MAX_HUNGER / 2,
      stats: { strength: { base: 10, trained: 0 } },
      skills: {},
      bornAt: 0,
    } as unknown as SeenResident
    // As sight sends another realm's worker: without how they fare.
    const cid = { id: 'cid', name: 'Cid', owner: 'them', cityId: null, carried: {}, order: working }
    const idle = { ...ana, id: 'bo', name: 'Bo', order: null }
    const card = tile({
      buildings: [farm],
      residents: [ana, cid as unknown as SeenResident, idle],
      strangers: [cid as unknown as SeenResident],
      workers: () => 2,
    })
    expect(card.lists?.[0]).toEqual({
      title: 'Crew',
      count: `2 / ${MAX_WORKERS.farm}`,
      empty: 'Nobody works here',
      meters: ['Health', 'Hunger'],
      rows: [
        { id: 'ana', name: 'Ana', detail: 'Working', shares: [1, 0.5], opens: 'resident' },
        { id: 'cid', name: 'Cid', detail: 'Working · Another realm' },
      ],
    })
    // Nobody at it: an empty list.
    const none = tile({ buildings: [farm], workers: () => 0 })
    expect(none.lists?.[0]).toMatchObject({ count: `0 / ${MAX_WORKERS.farm}`, rows: [] })
    expect(card.lines.some((l) => l.includes('workers'))).toBe(false)
  })

  it('counts the Player’s own away for the workplace among its crew, saying what they do', () => {
    const smelter = building({ kind: 'smelter', cityId: 'c-me' })
    const crew = (id: string, order: unknown) =>
      ({
        id,
        name: id,
        owner: 'me',
        cityId: 'c-me',
        order,
        script: { scriptId: 1, params: { workplace: smelter.id } },
        stats: { strength: { base: 10, trained: 0 } },
        skills: {},
        bornAt: 0,
      }) as unknown as SeenResident
    const walk = { kind: 'walkTo', target: { x: 0, y: 0 }, path: null, progress: 0 }
    const fetching = { ...walk, kind: 'fetch', goods: { ironOre: 10 }, phase: 'walking' }
    const residents = [
      crew('Ana', {
        kind: 'workAt',
        buildingId: smelter.id,
        at: { x: smelter.x, y: smelter.y },
        progress: 0,
      }),
      crew('Bo', { ...walk, kind: 'store', goods: { iron: null }, phase: 'walking' }),
      crew('Cy', fetching),
      crew('Di', walk),
      crew('Ed', null),
      // Working elsewhere, by another script: not of its crew.
      { ...crew('Fy', walk), script: { scriptId: 2, params: { workplace: 'b-farm' } } },
    ]
    const card = tile({ buildings: [smelter], residents, workers: () => 1 })
    const list = card.lists?.find((l) => l.title === 'Crew')
    expect(list?.count).toBe(`1 / ${MAX_WORKERS.smelter} · 4 away`)
    expect(list?.rows.map((r) => [r.name, r.detail])).toEqual([
      ['Ana', 'Working'],
      ['Bo', 'Carrying a load'],
      ['Cy', 'Fetching iron ore'],
      ['Di', 'On the way'],
      ['Ed', 'Idle'],
    ])
  })

  it('says who works a workplace beyond any city, never "Nobody’s" (CONTEXT.md: Holding a workplace)', () => {
    const quarry = building({ kind: 'quarry' })
    const worker = (id: string, owner: string) =>
      ({
        id,
        name: id,
        owner,
        cityId: null,
        order: { kind: 'workAt', buildingId: quarry.id, at: { x: 0, y: 0 }, progress: 0 },
        stats: { strength: { base: 10, trained: 0 } },
        skills: {},
        bornAt: 0,
      }) as unknown as SeenResident
    const empty = tile({ buildings: [quarry] })
    expect(empty.title).toBe('Quarry')
    expect(empty.lines[0]).toBe('Nobody works it')
    const ours = tile({
      buildings: [quarry],
      residents: [worker('Ana', 'me')],
      realmName: 'Ashford',
    })
    expect(ours.lines[0]).toBe('Worked by Ashford')
    const both = tile({
      buildings: [quarry],
      residents: [worker('Ana', 'me'), worker('Bo', 'r-other')],
      realmName: 'Ashford',
      realms: [{ realmId: 'r-other', realm: 'Northam' }],
    })
    expect(both.lines[0]).toBe('Worked by Ashford and Northam')
  })

  it('says how far home a workplace or site beyond the realm’s cities is (CONTEXT.md: Storage)', () => {
    const far = 10 * TICKS_PER_GAME_DAY
    const quarry = tile({ buildings: [building({ kind: 'quarry' })], tripHome: () => far })
    expect(quarry.lines).toContain(
      'Far from a storage: a storage built beside it saves the walks home',
    )
    const site = building({ kind: 'mine', site: { work: 0, delivered: {} } })
    expect(tile({ buildings: [site], tripHome: () => far }).lines.join()).toMatch(/Trip to the/)
    // The realm's own buildings in its cities, and storages, say nothing of it.
    const farm = building({ kind: 'farm', cityId: 'c-me' })
    expect(tile({ buildings: [farm], tripHome: () => far }).lines.join()).not.toMatch(/Trip/)
    const storage = building({ kind: 'storage', site: { work: 0, delivered: {} } })
    expect(tile({ buildings: [storage], tripHome: () => far }).lines.join()).not.toMatch(/Trip/)
  })

  it('shows a storage’s goods as the goods grid, and what they weigh', () => {
    const storage = building({ kind: 'storage', cityId: 'c-me', stock: { wood: 5, food: 3 } })
    const card = tile({ buildings: [storage] })
    expect(card.lists).toEqual([
      {
        title: 'Goods',
        count: `${Math.round(stockWeight({ wood: 5, food: 3 }))} kg`,
        empty: 'Nothing in it',
        meters: [],
        rows: [],
        goods: { wood: 5, food: 3 },
      },
    ])
    expect(card.lines.some((l) => l.includes('wood'))).toBe(false)
    const empty = tile({ buildings: [{ ...storage, stock: {} }] })
    expect(empty.lists?.[0]).toMatchObject({ title: 'Goods', goods: {} })
  })

  it('names an outpost storage’s realm (`CONTEXT.md`: Outpost storage)', () => {
    const mine = building({ kind: 'storage', realmId: 'me', stock: { food: 3 } })
    expect(tile({ buildings: [mine] })).toMatchObject({ title: 'Outpost storage', rel: 'own' })
    expect(tile({ buildings: [mine] }).lines).toContain('Yours')
    expect(tile({ buildings: [mine] }).lists?.[0]?.goods).toEqual({ food: 3 })
    // As sight sends another realm's: without what it holds.
    const theirs = building({ kind: 'storage', realmId: 'r-other' })
    const card = tile({ buildings: [theirs] })
    expect(card).toMatchObject({ title: 'Outpost storage', rel: 'otherRealm' })
    expect(card.lines).toContain('Another realm')
    expect(card.lists).toBeUndefined()
    expect(tile({ buildings: [building({ kind: 'storage' })] }).lines).toContain('Nobody’s')
  })

  it('says how far a construction site has come', () => {
    const site = building({ kind: 'house', site: { work: 0, delivered: { wood: 2 } } })
    const card = tile({ buildings: [site] })
    expect(card.title).toBe('House site')
    expect(card.sites).toEqual([
      {
        work: { text: '0%', share: 0 },
        materials: [{ good: 'wood', have: 2, need: BUILD_MATERIALS.house!.wood }],
      },
    ])
    expect(card.lists).toBeUndefined()
  })

  it('says how long a site’s work is left at the pace of those building it', () => {
    const site = building({ kind: 'house', site: { work: 0, delivered: {} } })
    expect(tile({ buildings: [site], tick: 0 }).sites?.[0]?.work.left).toBe('nobody is building')
    const builder = {
      id: 'ana',
      name: 'Ana',
      owner: 'me',
      cityId: 'c-me',
      x: 5,
      y: 5,
      bornAt: -ticksForAge(30),
      stats: { strength: { base: 10, trained: 0 } },
      skills: {},
      order: { kind: 'build', building: 'house', at: { x: 5, y: 5 }, siteId: site.id },
    } as unknown as SeenResident
    const left = tile({ buildings: [site], residents: [builder], tick: 0 }).sites?.[0]?.work.left
    // Its materials not in yet, the work alone can't finish it (play test 2026-12-13).
    expect(left).toMatch(/ left of work, and it still needs materials$/)
    // Who builds it, by name (play test 2026-12-13).
    const named = tile({ buildings: [site], residents: [builder], tick: 0 }).sites?.[0]
    expect(named?.builders).toEqual(['Ana'])
    expect(tile({ buildings: [site], tick: 0 }).sites?.[0]?.builders).toBeUndefined()
    const supplied = { ...site, site: { work: 0, delivered: { ...BUILD_MATERIALS.house } } }
    const ready = tile({ buildings: [supplied], residents: [builder], tick: 0 }).sites?.[0]
    expect(ready?.work.left).toMatch(/ left$/)
    const worked = { ...site, site: { work: 1e9, delivered: {} } }
    const waiting = tile({ buildings: [worked], residents: [builder], tick: 0 }).sites?.[0]
    expect(waiting?.work.left).toBe('waiting for its materials')
  })

  it('shows a carriage, a pile and a node when there is no building', () => {
    expect(tile({ carriages: [carriage] })).toMatchObject({ what: 'carriage', rel: 'own' })
    // Its load for the goods grid (`CONTEXT.md`: Goods on cards).
    expect(tile({ carriages: [carriage] }).carriage?.goods).toEqual(carriage.load)
    expect(tile({ piles: [pile] })).toMatchObject({ what: 'pile' })
    expect(tile({ piles: [pile] }).lists).toEqual([
      {
        title: 'On the ground',
        count: `${Math.round(stockWeight({ stone: 4 }))} kg`,
        empty: 'Nothing',
        meters: [],
        rows: [],
        goods: { stone: 4 },
      },
    ])
    const node = { kind: 'ironOre' as const, x: 5, y: 5, richness: 'normal' as const }
    expect(tile({ node })).toMatchObject({ what: 'node', title: 'Iron ore node' })
  })

  it('lists a carriage’s passengers, its load counting them in', () => {
    const ana = { id: 'ana', name: 'Ana' } as SeenResident
    const bo = { id: 'bo', name: 'Bo' } as SeenResident
    const cid = { id: 'cid', name: 'Cid', owner: 'them', cityId: null, carried: {} } as Resident
    const k = { ...carriage, passengerIds: ['ana', 'bo', 'cid'] }
    const card = tile({ carriages: [k], residents: [ana, bo, cid], strangers: [cid] })
    const people = 3 * PASSENGER_WEIGHT
    const weight = stockWeight(carriage.load) + people
    expect(card.carriage?.load).toEqual({
      text: `${Math.round(weight)} / ${CARRIAGE_CAPACITY} kg`,
      share: weight / CARRIAGE_CAPACITY,
    })
    // Each a link to pick them, but the stranger.
    expect(card.carriage?.passengers).toEqual({
      residents: [
        { id: 'ana', name: 'Ana', pick: true },
        { id: 'bo', name: 'Bo', pick: true },
        { id: 'cid', name: 'Cid', pick: false },
      ],
      weight: `${people} kg of it people`,
    })
    // No sentence about it any more (`CONTEXT.md`: Goods on cards).
    expect(card.lines.some((l) => l.startsWith('Passengers') || l.includes(' kg'))).toBe(false)
    // None aboard: no row.
    expect(tile({ carriages: [carriage] }).carriage?.passengers).toBeUndefined()
  })

  it('lists everything on the tile under the building it is named after', () => {
    const card = tile({
      buildings: [building({ kind: 'storage', cityId: 'c-me', stock: { food: 3 } })],
      carriages: [carriage],
      piles: [pile],
    })
    expect(card.what).toBe('building')
    expect(card.lines).toContain('Tile 5, 5')
    expect(card.lists?.map((l) => l.title)).toEqual(['Goods', 'Pile'])
    // The carriage as a section of its own, named with its owner.
    expect(card.carriage?.title).toBe('Carriage (yours)')
    expect(card.lines.some((l) => l.startsWith('Carriage'))).toBe(false)
  })

  it('says only how heavily loaded a carriage is, and nothing of what a storage holds, when it can’t see inside', () => {
    // As sight sends them to a stranger (`CONTEXT.md`: Seeing inside a storage).
    const { id, x, y, horseId } = carriage
    const theirs = {
      id,
      x,
      y,
      horseId,
      realmId: 'r-other',
      cityId: null,
      loadLevel: 'half' as const,
    }
    const card = tile({
      buildings: [building({ kind: 'storage', cityId: 'c-other' })],
      carriages: [theirs],
    })
    expect(card.lists).toBeUndefined()
    expect(card.carriage).toMatchObject({
      title: 'Carriage (another realm)',
      load: { text: 'Half loaded' },
    })
    expect(card.carriage?.load.share).toBeUndefined()
    expect(card.carriage?.goods).toBeUndefined()
  })

  it('ignores what stands on other tiles', () => {
    const far = { ...carriage, x: 6 }
    expect(tile({ carriages: [far] })).toMatchObject({ what: 'tile', title: 'Open ground' })
  })

  it('shows a building and its pile on every tile of its footprint, and not beside it', () => {
    for (const kind of ['gate', 'storage', 'townHall', 'farm'] as const) {
      const b = building({ kind, cityId: 'c-me' })
      for (const [x, y] of footprintTiles(b)) {
        const card = tile({ x, y, buildings: [b], piles: [pile] })
        expect(card).toMatchObject({
          what: 'building',
          title: `Eastmere ${BUILDING_NAMES[kind].toLowerCase()}`,
        })
        expect(card.lists?.find((l) => l.title === 'Pile')?.goods).toEqual(pile.goods)
      }
      const side = FOOTPRINT[kind]
      expect(tile({ x: 5 + side, y: 5, buildings: [b] }).what).toBe('tile')
      expect(tile({ x: 5, y: 5 + side, buildings: [b] }).what).toBe('tile')
    }
  })

  it('finds a building across the map’s join', () => {
    const b = building({
      kind: 'storage',
      cityId: 'c-me',
      x: MAP_SIZE - 1,
      y: MAP_SIZE - 1,
      stock: { food: 3 },
    })
    const card = tile({ x: 0, y: 0, buildings: [b] })
    expect(card.what).toBe('building')
    expect(card.lists?.[0]?.goods).toEqual({ food: 3 })
  })

  it('shows strangers on it in their realm’s colour', () => {
    const r = { name: 'Brann', owner: 'them', cityId: null, carried: {} } as Resident
    expect(tile({ strangers: [r] })).toMatchObject({ title: 'Brann', rel: 'otherRealm' })
  })

  it('counts only the strangers on the tile, not every one in sight (#1663)', () => {
    const at = (id: string, x: number, y: number, owner: string | null = 'them') =>
      ({ id, name: id, owner, cityId: null, carried: {}, x, y }) as Resident
    const mine = at('ana', 5, 5, 'me')
    const all = [at('brann', 5, 5), at('cora', 9, 2), mine]
    const strangers = strangersOnTile(all, [mine], { x: 5, y: 5 })
    expect(strangers.map((r) => r.id)).toEqual(['brann'])
    expect(tile({ strangers, residents: all })).toMatchObject({ title: 'brann' })
  })

  it('counts the strangers on a building’s whole footprint (#1663)', () => {
    const farm = { id: 'f1', kind: 'farm' as const, cityId: 'c-npc', x: 4, y: 4 }
    const at = (id: string, x: number, y: number) =>
      ({ id, name: id, owner: 'them', cityId: null, carried: {}, x, y }) as Resident
    const all = [at('brann', 4, 4), at('cora', 5, 5), at('dov', 20, 20)]
    const strangers = strangersOnTile(all, [], { x: 5, y: 5 }, farm)
    expect(strangers.map((r) => r.id)).toEqual(['brann', 'cora'])
  })

  it('shows a resident of no realm and no city as a drifter', () => {
    const r = { name: 'Ivo', owner: null, cityId: null, carried: { food: 1 } } as Resident
    const card = tile({ strangers: [r] })
    expect(card).toMatchObject({ title: 'Ivo' })
    expect(card.rel).toBeUndefined()
    expect(card.lines).toContain('Ivo · Drifter')
  })

  it('shows a building only remembered as last seen, apart from what is there now', () => {
    const storage = building({ kind: 'storage', cityId: 'c-npc', stock: { food: 3 } })
    const card = tile({
      lastSeen: { buildings: [{ ...storage, seenAt: 0 }], tick: 3 * TICKS_PER_GAME_DAY },
      piles: [pile],
    })
    expect(card).toMatchObject({ title: 'Oakhollow storage', rel: 'npcCity', what: 'building' })
    expect(card.lastSeen).toEqual({
      when: 'Last seen: day 1, 00:00 (3 days ago)',
      lines: ['NPC city', 'Condition: good'],
      lists: [expect.objectContaining({ title: 'Goods', goods: { food: 3 } })],
    })
    // What is in sight there now stays apart from it.
    expect(card.lines).toEqual(['Tile 5, 5'])
    expect(card.lists?.map(({ title, goods }) => ({ title, goods }))).toEqual([
      { title: 'Pile', goods: pile.goods },
    ])
    // A building in sight wins over a memory of the tile.
    const now = tile({
      buildings: [building({ kind: 'farm', cityId: 'c-me' })],
      lastSeen: { buildings: [{ ...storage, seenAt: 0 }], tick: 10 },
    })
    expect(now.title).toBe('Eastmere farm')
    expect(now.lastSeen).toBeUndefined()
  })
})

describe('horses on the tile card', () => {
  const horse = (h: Partial<Horse> = {}): Horse => ({
    id: 'h1',
    realmId: 'me',
    cityId: null,
    x: 5,
    y: 5,
    hunger: MAX_HUNGER,
    health: MAX_HEALTH,
    name: 'Rowan',
    stats: { speed: 12, strength: 8, endurance: 10 },
    bornAt: 0,
    ...h,
  })
  /** As sight sends a stranger's horse: without its hunger and health. */
  const unknown = (h: Partial<Horse>): SeenHorse => {
    const seen: SeenHorse = horse(h)
    delete seen.hunger
    delete seen.health
    return seen
  }
  it('shows the own carriage’s horse as a row with its meters, and how long the Food on board feeds it', () => {
    const fed = tile({ carriages: [{ ...carriage, load: { food: 6 } }], horses: [horse()] })
    expect(fed.carriage?.horse).toEqual({
      title: 'Horse',
      count: 'Food on board for 8 game days',
      meters: ['Health', 'Hunger'],
      rows: [
        {
          id: 'h1',
          name: 'Rowan',
          detail: 'Speed 12, Strength 8, Endurance 10',
          shares: [1, 1],
          opens: 'horse',
        },
      ],
    })
    const hungry = tile({
      carriages: [carriage],
      horses: [horse({ hunger: 10, health: MAX_HEALTH - 5 })],
    })
    expect(hungry.carriage?.horse).toMatchObject({ count: 'No Food on board' })
    expect(hungry.carriage?.horse?.rows[0]?.shares).toEqual([
      (MAX_HEALTH - 5) / MAX_HEALTH,
      10 / MAX_HUNGER,
    ])
    const crumbs = tile({ carriages: [{ ...carriage, load: { food: 0.1 } }], horses: [horse()] })
    expect(crumbs.carriage?.horse?.count).toBe('Food on board for less than a game day')
    // A hitched horse is not a loose one.
    expect(fed.lists).toBeUndefined()
  })

  it('shows a stranger’s carriage’s horse without how it fares, or only whether it has one', () => {
    const { id, x, y } = carriage
    const theirs = { id, x, y, realmId: 'r-other', cityId: null, loadLevel: 'empty' as const }
    const hitched = tile({
      carriages: [{ ...theirs, horseId: 'h1' }],
      horses: [unknown({ realmId: 'r-other' })],
    })
    expect(hitched.carriage?.horse).toEqual({
      title: 'Horse',
      count: '',
      meters: ['Health', 'Hunger'],
      rows: [{ id: 'h1', name: 'Rowan', detail: 'Speed 12, Strength 8, Endurance 10' }],
    })
    // With its horse out of sight, only that one is hitched.
    const unseen = tile({ carriages: [{ ...theirs, horseId: 'h1' }] })
    expect(unseen.carriage).toMatchObject({ noHorse: 'Horse hitched' })
    expect(unseen.carriage?.horse).toBeUndefined()
    const bare = tile({ carriages: [{ ...theirs, horseId: null }] })
    expect(bare.carriage?.noHorse).toBe('No horse')
    const mine = tile({ carriages: [{ ...carriage, horseId: null }] })
    expect(mine.carriage?.noHorse).toBe('No horse hitched')
  })

  it('lists a rider’s horse on their card with its stats, age and how it fares', () => {
    const at = 5 * TICKS_PER_GAME_YEAR + 100
    const ridden = horse({ id: 'h2', hunger: 10, health: MAX_HEALTH - 5 })
    const horses = [horse(), ridden]
    expect(riddenHorseLine({ riding: 'h2' }, horses, at)).toBe(
      'Horse: Rowan · Speed 12, Strength 8, Endurance 10 · 5 years old · hungry, hurt · a resident with Food can Feed it · eats from your spare Food',
    )
    expect(riddenHorseLine({}, horses, at)).toBeUndefined()
    // A horse not in sight shows nothing.
    expect(riddenHorseLine({ riding: 'h9' }, horses, at)).toBeUndefined()
  })

  it('shows each horse’s stats, age and how it fares, and how much its carriage holds', () => {
    const at = 5 * TICKS_PER_GAME_YEAR + 100
    const strong = horse({ stats: { speed: 9, strength: 15, endurance: 13 }, hunger: 10 })
    const card = tile({ horses: [strong], tick: at })
    expect(card.lists?.[0]?.rows).toEqual([
      {
        id: 'h1',
        name: 'Rowan',
        detail:
          'Hungry · a resident with Food can Feed it · Speed 9, Strength 15, Endurance 13 · 5 years old',
        shares: [1, 10 / MAX_HUNGER],
        opens: 'horse',
      },
    ])
    const foal = horse({ bornAt: at - 3 * TICKS_PER_GAME_DAY })
    expect(tile({ horses: [foal], tick: at }).lists?.[0]?.rows[0]?.detail).toBe(
      'Speed 12, Strength 8, Endurance 10 · 3 game days old',
    )
    // A stranger's horse shows its stats and age, but not how it fares, and isn't in the Horses tab.
    const theirs = unknown({ realmId: 'r-other', bornAt: at - TICKS_PER_GAME_YEAR })
    expect(tile({ horses: [theirs], tick: at }).lists?.[0]?.rows).toEqual([
      { id: 'h1', name: 'Rowan', detail: 'Speed 12, Strength 8, Endurance 10 · 1 year old' },
    ])
    // Strength 15 is 5 above average: the carriage it pulls holds a fifth more.
    const k = { ...carriage, horseId: strong.id, load: { stone: 4 } }
    const pulled = tile({ carriages: [k], horses: [strong], tick: at })
    expect(pulled.carriage?.load.text).toContain(`/ ${CARRIAGE_CAPACITY * 1.2} kg`)
  })

  it('counts loose horses on a tile, how they fare only for the Player’s own, and is named after them', () => {
    const card = tile({
      horses: [
        horse({ id: 'h1' }),
        horse({ id: 'h2', hunger: 5 }),
        unknown({ id: 'h3', realmId: 'r-other' }),
      ],
    })
    expect(card).toMatchObject({ title: '3 horses', what: 'horses', rel: 'own' })
    expect(card.lists?.map(({ title, count }) => ({ title, count }))).toEqual([
      { title: 'Horses (yours)', count: '2 · 1 hungry' },
      { title: 'Horse (another realm)', count: '1' },
    ])
    expect(tile({ horses: [horse()] })).toMatchObject({ title: 'Horse', what: 'horses' })
  })

  it('says a Down horse is Down, how long it has left only for the Player’s own (`CONTEXT.md`: Down)', () => {
    const tick = 1000
    const down = horse({ id: 'h2', hunger: 0, health: 0, downUntil: tick + 23 * 3600 })
    const card = tile({ horses: [horse(), { ...down, down: true }], tick })
    expect(card.lists?.[0]).toMatchObject({ title: 'Horses (yours)', count: '2 · 1 Down' })
    expect(card.lists?.[0]?.rows[1]?.detail).toBe(
      `Down from hunger: ${timeLeft(23 * 3600)} · a resident with Food can Feed it · Speed 12, Strength 8, Endurance 10 · 2 game days old`,
    )
    // As sight sends a stranger's Down horse: Down, but not when it dies.
    const seen = unknown({ ...down, realmId: 'r-other' })
    delete seen.downUntil
    const theirs = tile({ horses: [{ ...seen, down: true }], tick })
    expect(theirs.lists?.[0]?.rows[0]?.detail).toMatch(
      /^Down from hunger · a resident with Food can Feed it · Speed 12/,
    )
    // Hitched, the carriage's horse row says so too.
    const hitched = tile({ carriages: [{ ...carriage, horseId: 'h2' }], horses: [down], tick })
    expect(hitched.carriage?.horse?.rows[0]?.detail).toBe(
      `Down from hunger: ${timeLeft(23 * 3600)} · a resident with Food can Feed it · Speed 12, Strength 8, Endurance 10 · 2 game days old`,
    )
  })

  it('says how a building has decayed and offers the resident picked last to repair a worn one (`CONTEXT.md`: Repairing)', () => {
    const tick = 100 * TICKS_PER_GAME_YEAR
    const house = (more: Partial<Building>) =>
      ({ id: 'h1', kind: 'house', cityId: 'c-npc', x: 5, y: 5, ...more }) as Building
    const ada = { id: 'r1', name: 'Ada', x: 1, y: 1, bornAt: 0, carried: {} } as unknown as Resident
    const good = tile({ buildings: [house({})], tick })
    expect(good.lines).toContain('Condition: good')
    expect(good.repair).toBeUndefined()
    expect(tileActions(good, ada, tick).find((a) => a.id === 'repair')).toBeUndefined()
    const worn = tile({ buildings: [house({ decay: 0.5 })], tick })
    expect(worn.lines).toContain('Condition: worn')
    expect(worn.repair).toEqual({ buildingId: 'h1', name: 'house' })
    expect(tileActions(worn, ada, tick).find((a) => a.id === 'repair')).toEqual({
      id: 'repair',
      label: 'Repair house',
      key: ACTION_KEYS.repair,
    })
    const child = { ...ada, bornAt: tick } as Resident
    expect(tileActions(worn, child, tick).find((a) => a.id === 'repair')).toMatchObject({
      disabled: true,
      reason: 'children can’t repair buildings',
    })
    const repairing = tile({
      buildings: [house({ decay: 0.8, repair: { delivered: { wood: 5 }, work: 45 } })],
      tick,
    })
    expect(repairing.lines).toContain(
      'Condition: nearly a ruin · being repaired, 50% of the work done',
    )
    // A worn road under nothing else: the road is repaired.
    const road = { id: 'rd', kind: 'road', cityId: null, x: 5, y: 5, decay: 0.3 } as Building
    expect(tile({ buildings: [road], tick }).repair).toEqual({ buildingId: 'rd', name: 'road' })
  })

  it('says a ruin does nothing and offers to rebuild it (`CONTEXT.md`: Ruin)', () => {
    const tick = 100 * TICKS_PER_GAME_YEAR
    const ruin = (more: Partial<Building>) =>
      ({
        id: 'h1',
        kind: 'house',
        cityId: 'c-npc',
        x: 5,
        y: 5,
        decay: 1,
        ruinedAt: 0,
        ...more,
      }) as Building
    const ada = { id: 'r1', name: 'Ada', x: 1, y: 1, bornAt: 0, carried: {} } as unknown as Resident
    const card = tile({ buildings: [ruin({})], tick })
    expect(card.lines).toContain(
      'A ruin: it does nothing until it is rebuilt, and collapses if left',
    )
    expect(card.repair).toEqual({ buildingId: 'h1', name: 'house', rebuild: true })
    expect(tileActions(card, ada, tick).find((a) => a.id === 'repair')).toEqual({
      id: 'repair',
      label: 'Rebuild house',
      key: ACTION_KEYS.repair,
    })
    // A quarter of a house's rebuild work is a quarter done.
    const work = rebuildWork('house')
    const rebuilding = tile({
      buildings: [ruin({ repair: { delivered: {}, work: work / 4 } })],
      tick,
    })
    expect(rebuilding.lines).toContain(
      'A ruin: it does nothing until it is rebuilt, and collapses if left · being rebuilt, 25% of the work done',
    )
  })

  it('offers the resident picked last to Feed a horse that isn’t full (`CONTEXT.md`: Feeding a horse)', () => {
    const tick = 100 * TICKS_PER_GAME_YEAR
    const feeder = (more: object) =>
      ({ id: 'r1', name: 'Ada', x: 6, y: 5, bornAt: 0, carried: { food: 2 }, ...more }) as Resident
    const down = horse({
      id: 'h2',
      name: 'Star',
      x: 5,
      y: 5,
      hunger: 0,
      health: 0,
      downUntil: tick,
    })
    const card = tile({ horses: [down], tick })
    expect(card.horsesToFeed).toEqual([{ id: 'h2', name: 'Star', x: 5, y: 5, down: true }])
    const feed = (r: Resident) => tileActions(card, r, tick, 64).find((a) => a.id === 'feed')
    expect(feed(feeder({}))).toEqual({
      id: 'feed',
      label: 'Feed Star…',
      key: ACTION_KEYS.feed,
      opens: true,
    })
    expect(feed(feeder({ x: 9 }))).toMatchObject({
      disabled: true,
      reason: 'stand on or next to its tile to feed it',
    })
    expect(feed(feeder({ carried: {} }))).toMatchObject({ reason: 'no Food in hand' })
    expect(feed(feeder({ bornAt: tick }))).toMatchObject({ reason: 'children can’t feed others' })
    // A full horse is no one to feed; a stranger's, of unknown hunger, is offered.
    const full = tile({ horses: [horse({ x: 5, y: 5, hunger: MAX_HUNGER })], tick })
    expect(full.horsesToFeed).toBeUndefined()
    // Nor is one with room for less than a whole unit (`CONTEXT.md`: Feeding a horse).
    const nearlyFull = tile({ horses: [horse({ x: 5, y: 5, hunger: MAX_HUNGER - 1 })], tick })
    expect(nearlyFull.horsesToFeed).toBeUndefined()
    const theirs = tile({ horses: [unknown({ x: 5, y: 5, realmId: 'r-other' })], tick })
    expect(theirs.horsesToFeed).toEqual([{ id: 'h1', name: 'Rowan', x: 5, y: 5 }])
    // With more than one the row doesn't name them; the block lists them, Down residents first.
    const ana = { id: 'ana', name: 'Ana', x: 5, y: 5, down: true as const }
    const both = { ...card, downHere: [ana] }
    expect(tileActions(both, feeder({}), tick, 64).find((a) => a.id === 'feed')?.label).toBe(
      'Feed…',
    )
    expect(feedTargets(both, feeder({})).map((t) => [t.id, t.horse])).toEqual([
      ['ana', undefined],
      ['h2', true],
    ])
  })

  it('lists the horses to Feed most in need first, and says which are Down', () => {
    const card = tile({
      horses: [
        unknown({ id: 'stranger', x: 5, y: 5, realmId: 'r-other' }),
        horse({ id: 'full', x: 5, y: 5, hunger: MAX_HUNGER }),
        horse({ id: 'hungry', x: 5, y: 5, hunger: 10 }),
        horse({ id: 'down', x: 5, y: 5, hunger: 0, downUntil: 500 }),
        { ...unknown({ id: 'stranger-down', x: 5, y: 5, realmId: 'r-other' }), down: true },
      ],
    })
    const targets = feedTargets(card, { id: 'a1' })
    expect(targets.map((t) => t.id)).toEqual(['down', 'stranger-down', 'hungry', 'stranger'])
    expect(targets.map((t) => t.down)).toEqual([true, true, undefined, undefined])
    expect(feedTargetLabel({ name: 'Rowan', horse: true, down: true })).toBe('Rowan (horse, Down)')
    expect(feedTargetLabel({ name: 'Rowan', horse: true })).toBe('Rowan (horse)')
    expect(feedTargetLabel({ name: 'Ana', down: true })).toBe('Ana')
  })

  it('offers renaming the Player’s own horses on the card, by name (`CONTEXT.md`: Renaming a horse)', () => {
    const one = tile({ horses: [horse({ name: 'Ember' })] })
    expect(one.renameHorses).toEqual([{ id: 'h1', name: 'Ember' }])
    expect(tileActions(one, undefined).find((a) => a.id === 'renameHorse')).toMatchObject({
      label: 'Rename Ember…',
      key: 'N',
      opens: true,
    })
    const mixed = tile({
      horses: [
        horse({ id: 'h1', name: 'Ember' }),
        horse({ id: 'h2', name: 'Flint' }),
        unknown({ id: 'h3', realmId: 'r-other' }),
      ],
    })
    // Only her own: another realm's horse keeps its name.
    expect(mixed.renameHorses?.map((h) => h.id)).toEqual(['h1', 'h2'])
    expect(tileActions(mixed, undefined).find((a) => a.id === 'renameHorse')?.label).toBe(
      'Rename a horse…',
    )
    const theirs = tile({ horses: [unknown({ realmId: 'r-other' })] })
    expect(theirs.renameHorses).toBeUndefined()
    expect(tileActions(theirs, undefined).some((a) => a.id === 'renameHorse')).toBe(false)
    // In a stable, every own horse in it can be renamed.
    const stable = building({ kind: 'stable', cityId: 'c-me' })
    const pair = [horse({ id: 'h1' }), horse({ id: 'h2', x: 6, y: 6 })]
    expect(tile({ buildings: [stable], horses: pair }).renameHorses).toHaveLength(2)
    expect(tile({ horses: [horse({ x: 6 })] }).what).toBe('tile')
  })

  it('shows a stable’s horses, room, Food and how long until the foal while a resident breeds', () => {
    const stable = building({ kind: 'stable', cityId: 'c-me', stock: { food: 30 } })
    // The carriage's hitched horse stands in the stable too, and can be bred.
    const pair = [horse({ id: 'h1' }), horse({ id: 'h2', x: 6, y: 6 })]
    const breeder = {
      id: 'ana',
      name: 'Ana',
      x: 5,
      y: 5,
      order: {
        kind: 'breed',
        stableId: stable.id,
        horseIds: ['h1', 'h2'],
        at: { x: 5, y: 5 },
        progress: 3 * TICKS_PER_GAME_DAY,
      },
    } as unknown as SeenResident
    const card = tile({
      buildings: [stable],
      horses: pair,
      carriages: [carriage],
      residents: [breeder],
    })
    expect(card.what).toBe('building')
    expect(card.lines).toEqual(
      expect.arrayContaining([
        `Room for ${STABLE_CAPACITY - 2} more horses`,
        `Breeding: a foal in about ${STABLE_BREED_DAYS - 3} game days`,
      ]),
    )
    // Its horses as rows with meters, each to open in the Horses tab.
    expect(card.lists).toEqual([
      expect.objectContaining({
        title: 'Horses (yours)',
        count: '2',
        meters: ['Health', 'Hunger'],
        rows: [
          expect.objectContaining({ id: 'h1', shares: [1, 1], opens: 'horse' }),
          expect.objectContaining({ id: 'h2', shares: [1, 1], opens: 'horse' }),
        ],
      }),
    ])
    // Its Food as a meter of how long it lasts them, full at what Feed the stable keeps.
    const perDay = 2 * HORSE_FOOD_PER_DAY * horseFoodFactor(pair[0]!)
    expect(card.stableFood).toEqual({
      units: 30,
      share: Math.min(1, 30 / perDay / STABLE_FEED_DAYS),
      lasts: `about ${Math.floor(30 / perDay)} game days for its horses`,
    })
    expect(card.lists?.some((l) => l.goods)).toBe(false)
    // Fed horses alone breed no foal.
    const alone = tile({ buildings: [stable], horses: pair })
    expect(alone.lines.some((l) => l.startsWith('Breeding'))).toBe(false)
    // A breeding the stable keeps: paused while nobody tends the pair, with the two horses.
    const kept = {
      ...stable,
      breedings: [{ horseIds: ['h1', 'h2'] as [string, string], progress: 4 * TICKS_PER_GAME_DAY }],
    }
    const paused = tile({ buildings: [kept], horses: pair })
    const pct = Math.floor((4 / STABLE_BREED_DAYS) * 100)
    const at = paused.lines.indexOf(`Breeding paused: ${pct}% of the way to a foal`)
    expect(at).toBeGreaterThan(-1)
    expect(paused.lines[at + 1]).toMatch(/^· Rowan · Speed/)
    expect(paused.lines[at + 2]).toMatch(/^· Rowan · Speed/)
    const tended = tile({ buildings: [kept], horses: pair, residents: [breeder] })
    expect(tended.lines.some((l) => l.startsWith('Breeding paused'))).toBe(false)
    const empty = tile({ buildings: [{ ...stable, stock: {} }] })
    expect(empty.lines).toEqual(
      expect.arrayContaining(['No horses in it', `Room for ${STABLE_CAPACITY} more horses`]),
    )
  })

  it('keeps a stranger’s stable’s Food and its horses’ condition hidden', () => {
    const theirs = building({ kind: 'stable', cityId: 'c-other' })
    const card = tile({
      buildings: [theirs],
      horses: [
        unknown({ id: 'h1', realmId: 'r-other' }),
        unknown({ id: 'h2', realmId: 'r-other' }),
      ],
    })
    expect(card.stableFood).toBeUndefined()
    expect(card.lines.some((l) => l.startsWith('Breeding'))).toBe(false)
    expect(card.lists).toEqual([
      expect.objectContaining({
        title: 'Horses (another realm)',
        count: '2',
        rows: [
          expect.not.objectContaining({ shares: expect.anything() }),
          expect.not.objectContaining({ shares: expect.anything() }),
        ],
      }),
    ])
  })
})
