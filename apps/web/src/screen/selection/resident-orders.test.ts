import { describe, expect, it } from 'vitest'
import { mirrorOf } from '../../world/test-mirror.js'
import { TICKS_PER_GAME_YEAR } from '@csp/balance'
import type { City, ContractView, Diplomacy, CarriageHorse, Resident } from '@csp/shared-types'
import { actionForKey, groupOrders } from './actions.js'
import {
  makeLeaderProblem as handOverCheck,
  nameHeirProblem as heirCheck,
  residentActions,
  residentOrders,
  HAUL_STARTS_ASHORE,
  type ResidentHere,
} from './resident-orders.js'
import { hitchChoice } from './tile-lists.js'
import { building, carriage, here, ids, pile } from './test-tile.js'

describe('the actions on a resident’s card', () => {
  it('offers walking, exploring, building, a road, a wall, pairing and scripts to an idle adult on open ground', () => {
    expect(ids(here())).toEqual([
      'walk',
      'explore',
      'gather',
      'build',
      'roadTo',
      'wallTo',
      'pair',
      'script',
    ])
  })

  it('offers stop only while they have an order or run a script', () => {
    expect(ids(here())).not.toContain('stop')
    expect(ids(here({ busy: true }))).toContain('stop')
  })

  it('offers driving and a haul route with a carriage on their tile, and goods on it', () => {
    const a = ids(here({ carriage }))
    expect(a).toEqual(expect.arrayContaining(['drive', 'haul', 'goods']))
  })

  it('offers work at a finished workplace, not at a site or a house', () => {
    expect(ids(here({ building: building({ kind: 'farm' }) }))).toContain('work')
    const node = { kind: 'stone' as const, x: 5, y: 5, richness: 'normal' as const }
    expect(ids(here({ building: building({ kind: 'quarry' }), node }))).toContain('work')
    expect(ids(here({ building: building({ kind: 'smithy' }) }))).toContain('work')
    const site = building({ kind: 'farm', site: { work: 0, delivered: {} } })
    expect(ids(here({ building: site }))).not.toContain('work')
    expect(ids(here({ building: building({ kind: 'house' }) }))).not.toContain('work')
  })

  it('names the site to help build on one', () => {
    const site = building({ kind: 'farm', site: { work: 0, delivered: {} } })
    const build = residentActions(here({ building: site })).find((a) => a.id === 'build')
    expect(build?.label).toBe('Help build the farm…')
  })

  it('offers feeding a finished stable on their tile', () => {
    expect(ids(here({ building: building({ kind: 'stable' }) }))).toContain('feedStable')
    const site = building({ kind: 'stable', site: { work: 0, delivered: {} } })
    expect(ids(here({ building: site }))).not.toContain('feedStable')
    expect(ids(here({ building: building({ kind: 'storage' }) }))).not.toContain('feedStable')
  })

  it('offers teaching and training on a finished training ground on their tile, to the grown', () => {
    const ground = building({ kind: 'trainingGround' })
    const site = building({ kind: 'trainingGround', site: { work: 0, delivered: {} } })
    for (const id of ['teach', 'train']) {
      expect(ids(here({ building: ground }))).toContain(id)
      expect(ids(here({ building: site }))).not.toContain(id)
      // Off the ground's footprint there is no ground on their tile.
      expect(ids(here({ building: building({ kind: 'farm' }) }))).not.toContain(id)
      expect(ids(here({}))).not.toContain(id)
      expect(ids(here({ building: ground, adult: false }))).not.toContain(id)
    }
    const teach = residentActions(here({ building: ground })).find((a) => a.id === 'teach')!
    expect(teach.opens).toBe(true)
  })

  it('offers tearing down what was built on their tile, but not a warehouse', () => {
    expect(ids(here({ building: building({ kind: 'farm' }) }))).toContain('tearDown')
    expect(ids(here({ road: building({ kind: 'road' }) }))).toContain('tearDown')
    expect(ids(here({ building: building({ kind: 'warehouse' }) }))).not.toContain('tearDown')
  })

  it('offers breeding horses at a finished stable', () => {
    const stable = building({ kind: 'stable' })
    expect(ids(here({ building: stable }))).toContain('breed')
    expect(ids(here({ building: { ...stable, site: { work: 0, delivered: {} } } }))).not.toContain(
      'breed',
    )
    expect(ids(here({ building: building({ kind: 'farm' }) }))).not.toContain('breed')
  })

  it('offers goods only with something carried or something on their tile to pick up', () => {
    expect(ids(here())).not.toContain('goods')
    expect(ids(here({ carries: true }))).toContain('goods')
    expect(ids(here({ pile }))).toContain('goods')
    expect(ids(here({ pile: { ...pile, goods: {} } }))).not.toContain('goods')
    // What someone Down on the tile carries (`CONTEXT.md`: Down).
    expect(ids(here({ downCarrying: [{ stone: 2 }] }))).toContain('goods')
    expect(ids(here({ adult: false, downCarrying: [{ stone: 2 }] }))).not.toContain('goods')
    expect(ids(here({ storage: building({ kind: 'storage', stock: { food: 2 } }) }))).toContain(
      'goods',
    )
  })

  it('offers attacking only with someone of another realm in sight', () => {
    expect(ids(here())).not.toContain('attack')
    expect(ids(here({ othersInSight: 2 }))).toContain('attack')
  })

  it('offers breaking or climbing only with another realm’s wall in sight', () => {
    expect(ids(here())).not.toContain('walls')
    expect(ids(here({ wallsInSight: 1 }))).toContain('walls')
  })

  it('does not offer pairing to a child or to someone of no city', () => {
    expect(ids(here({ adult: false }))).not.toContain('pair')
    expect(ids(here({ inCity: false }))).not.toContain('pair')
  })

  it('shows a child only the orders they can take: walking, riding, goods, scripts, attacking', () => {
    const stable = building({ kind: 'stable' })
    const child = here({
      adult: false,
      carriage,
      pile,
      carries: true,
      building: stable,
      horseToRide: true,
      othersInSight: 1,
      renamable: true,
    })
    expect(ids(child)).toEqual(['walk', 'ride', 'goods', 'attack', 'script', 'rename'])
    expect(residentActions(child).some((a) => a.disabled)).toBe(false)
  })

  it('offers a child Goods only with Food carried or on their tile', () => {
    const child = (more: Partial<ResidentHere>) => ids(here({ adult: false, ...more }))
    expect(child({ pile })).not.toContain('goods')
    expect(child({ storage: building({ kind: 'storage', stock: { wood: 9 } }) })).not.toContain(
      'goods',
    )
    expect(child({ storage: building({ kind: 'storage', stock: { food: 9 } }) })).toContain('goods')
    expect(child({ pile: { ...pile, goods: { food: 1 } } })).toContain('goods')
    expect(ids(here({ pile }))).toContain('goods')
  })

  it('hides work, building, hauling and pairing from someone carrying a child', () => {
    const carrying = here({
      carrying: true,
      carriage,
      carries: true,
      building: building({ kind: 'farm' }),
    })
    expect(ids(carrying)).toEqual(['walk', 'drive', 'explore', 'goods', 'script'])
  })

  it('shows a grown resident every order that fits their tile', () => {
    const stable = building({ kind: 'stable' })
    expect(ids(here({ carriage, carries: true, building: stable }))).toEqual([
      'walk',
      'drive',
      'haul',
      'explore',
      'gather',
      'feedStable',
      'build',
      'roadTo',
      'wallTo',
      'tearDown',
      'breed',
      'goods',
      'pair',
      'script',
    ])
  })

  it('shows which action the map is picking a tile for', () => {
    const walk = residentActions(here({ picking: 'walk' })).find((a) => a.id === 'walk')!
    expect(walk).toMatchObject({ active: true, label: 'Pick a tile…' })
  })

  it('offers Build line for road and wall, picking its start and then its end', () => {
    const line = (picking: ResidentHere['picking']) =>
      residentActions(here({ picking })).find((a) => a.id === 'wallTo')!
    expect(line(false)).toMatchObject({ label: 'Build line: wall' })
    expect(line('wallFrom')).toMatchObject({ active: true, label: 'Pick the start…' })
    expect(line('wallTo')).toMatchObject({ active: true, label: 'Pick the end…' })
    expect(line('roadFrom')).not.toHaveProperty('active')
  })

  it('offers mounting with a free horse on their tile, and dismounting while they ride', () => {
    expect(ids(here())).not.toContain('ride')
    const mount = residentActions(here({ horseToRide: true })).find((a) => a.id === 'ride')
    expect(mount?.label).toBe('Mount horse')
    const off = residentActions(here({ riding: true, horseToRide: true })).filter(
      (a) => a.id === 'ride',
    )
    expect(off.map((a) => a.label)).toEqual(['Dismount'])
    const drive = residentActions(here({ riding: true, carriage })).find((a) => a.id === 'drive')
    expect(drive).toMatchObject({ disabled: true, reason: 'dismount first to drive' })
  })

  it('never offers driving or hauling another realm’s carriage, only Drive off on its own row', () => {
    const theirs = here({ carriage, carriageTheirs: true })
    expect(ids(theirs)).not.toContain('drive')
    expect(ids(theirs)).not.toContain('haul')
    expect(residentOrders(theirs).missing.drive).toBe('no carriage of yours here')
    const off = here({ carriage, carriageTheirs: true, driveOff: { problem: undefined } })
    expect(residentActions(off).find((a) => a.id === 'driveOff')).toEqual({
      id: 'driveOff',
      label: 'Drive off (theft)',
      key: 'D',
    })
    const refused = here({ carriageTheirs: true, driveOff: { problem: 'guarded' } })
    expect(residentActions(refused).find((a) => a.id === 'driveOff')).toMatchObject({
      disabled: true,
      reason: 'guarded',
    })
    const picking = here({ driveOff: { problem: undefined }, picking: 'driveOff' })
    expect(residentActions(picking).find((a) => a.id === 'driveOff')).toMatchObject({
      label: 'Pick a tile…',
      active: true,
    })
    expect(residentOrders(here()).missing.driveOff).toBe('no carriage of another realm here')
    // A rival's boat beside them likewise, on a row of its own (`CONTEXT.md`: its vessel part).
    const rowOff = (h: ResidentHere) => residentActions(h).find((a) => a.id === 'rowOff')
    expect(rowOff(here({ rowOff: { problem: undefined } }))).toEqual({
      id: 'rowOff',
      label: 'Row off (theft)',
      key: 'D',
    })
    expect(rowOff(here({ rowOff: { problem: 'someone is aboard that boat' } }))).toMatchObject({
      disabled: true,
      reason: 'someone is aboard that boat',
    })
    expect(residentOrders(here()).missing.rowOff).toBe('no boat of another realm beside them')
    const mount = (h: ResidentHere) => residentActions(h).find((a) => a.id === 'stealHorse')
    expect(mount(here({ stealHorse: { problem: undefined } }))).toEqual({
      id: 'stealHorse',
      label: 'Mount their horse (theft)',
      key: 'M',
    })
    expect(mount(here({ stealHorse: { problem: 'guarded' } }))).toMatchObject({
      disabled: true,
      reason: 'guarded',
    })
    expect(residentOrders(here()).missing.stealHorse).toBe('no free horse of another realm here')
    const hitch = (h: ResidentHere) => residentActions(h).find((a) => a.id === 'hitchOff')
    expect(hitch(here({ hitchOff: { problem: undefined } }))).toMatchObject({
      label: 'Drive with their horse (theft)',
    })
    expect(hitch(here({ hitchOff: { problem: 'guarded' } }))).toMatchObject({
      disabled: true,
      reason: 'guarded',
    })
  })

  it('offers hitching with a carriage and a free horse on their tile to grown-ups', () => {
    expect(ids(here({ carriage }))).not.toContain('hitch')
    const hitch = residentActions(here({ horseToHitch: true })).find((a) => a.id === 'hitch')
    expect(hitch).toMatchObject({ label: 'Hitch horse…', key: 'J', opens: true })
    expect(ids(here({ horseToHitch: true, adult: false }))).not.toContain('hitch')
    expect(residentOrders(here({ adult: false })).missing.hitch).toBe('children can’t hitch')
  })

  it('lists the horses to hitch to the carriage on their tile, also when only one stands there', () => {
    const horse = (id: string, more: object = {}) =>
      ({
        id,
        realmId: 'r1',
        cityId: null,
        x: 2,
        y: 2,
        ...more,
      }) as unknown as CarriageHorse
    const k = { id: 'k1', realmId: 'r1', cityId: null, x: 2, y: 2, horseId: 'h1' }
    const r = { x: 2, y: 2, owner: 'r1', cityId: 'c1' }
    const free = horse('h2')
    const world = {
      carriages: [{ ...k, id: 'k0', realmId: 'r2' }, k, { ...k, id: 'k2', horseId: 'h3', x: 5 }],
      residents: [{ riding: 'h4' }, {}],
      horses: [
        horse('h1'),
        free,
        horse('h3', { x: 5 }),
        horse('h4'),
        horse('h5', { down: true }),
        horse('h6', { realmId: 'r2' }),
        horse('h7', { x: 3 }),
      ],
    } as unknown as Parameters<typeof hitchChoice>[0]
    expect(hitchChoice(world, r)).toEqual({ carriageId: 'k1', horses: [free] })
    expect(hitchChoice(world, { ...r, x: 3 })).toBeUndefined()
    expect(hitchChoice({ ...world, horses: [horse('h1')] }, r)).toBeUndefined()
  })

  it('offers unhitching a hitched carriage of the realm on their tile to grown-ups', () => {
    expect(ids(here({ carriage }))).not.toContain('unhitch')
    const unhitch = residentActions(here({ carriageToUnhitch: true })).find(
      (a) => a.id === 'unhitch',
    )
    expect(unhitch).toMatchObject({ label: 'Unhitch horse', key: 'U' })
    expect(ids(here({ carriageToUnhitch: true, adult: false }))).not.toContain('unhitch')
  })

  it('offers boarding a carriage of the realm on their tile, children too, and getting off aboard', () => {
    expect(ids(here())).not.toContain('board')
    const board = (h: Parameters<typeof here>[0]) =>
      residentActions(here(h)).filter((a) => a.id === 'board')
    expect(board({ carriageToBoard: true, adult: false })).toEqual([
      expect.objectContaining({ label: 'Board carriage', key: 'K' }),
    ])
    expect(board({ carriageToBoard: true, riding: true })).toEqual([
      expect.objectContaining({ disabled: true, reason: 'dismount first to board' }),
    ])
    expect(board({ carriageToBoard: true, driving: true })).toEqual([
      expect.objectContaining({ disabled: true, reason: 'the driver can’t board' }),
    ])
    expect(board({ aboard: true, carriageToBoard: true }).map((a) => a.label)).toEqual(['Get off'])
  })

  it('offers a haul route, not sailing, to one on the haven their ship is docked at', () => {
    const ids = (h: Parameters<typeof here>[0]) => residentActions(here(h)).map((a) => a.id)
    const ashore = ids({ boatToRow: { ship: true } })
    expect(ashore).toContain('haul')
    expect(ashore).not.toContain('row')
    expect(residentOrders(here({ boatToRow: { ship: true } })).missing.row).toBe(
      'board the ship as crew to sail it',
    )
    // Too few crew aboard to sail once they board: no route either, saying why.
    const short = {
      boatToRow: { ship: true, problem: 'the ship needs 1 more crew aboard to sail' },
    }
    expect(ids(short)).not.toContain('haul')
    expect(residentOrders(here(short)).missing.haul).toBe(
      'the ship needs 1 more crew aboard to sail',
    )
  })

  it('offers one of a ship’s crew aboard it sailing it to a picked tile', () => {
    const sailRow = (h: Parameters<typeof here>[0]) =>
      residentActions(here(h)).filter((a) => a.id === 'row')
    expect(sailRow({ aboard: true, boatToRow: { ship: true } })).toEqual([
      expect.objectContaining({ label: 'Sail ship to', key: 'D' }),
    ])
    expect(
      sailRow({
        aboard: true,
        boatToRow: { ship: true, problem: 'the ship needs 2 more crew to sail' },
      })[0],
    ).toMatchObject({ disabled: true, reason: 'the ship needs 2 more crew to sail' })
  })

  it('offers rowing a boat of theirs to a picked tile, to grown residents on foot', () => {
    const rowRow = (h: Parameters<typeof here>[0]) =>
      residentActions(here(h)).filter((a) => a.id === 'row')
    expect(rowRow({ boatToRow: {} })).toEqual([
      expect.objectContaining({ label: 'Row boat to', key: 'D' }),
    ])
    expect(rowRow({ boatToRow: {}, picking: 'row' })[0]).toMatchObject({
      label: 'Pick a tile…',
      active: true,
    })
    expect(rowRow({ boatToRow: {}, adult: false })[0]).toMatchObject({
      disabled: true,
      reason: 'children can’t row',
    })
    expect(rowRow({ boatToRow: { problem: 'the boat is full' } })[0]).toMatchObject({
      disabled: true,
      reason: 'the boat is full',
    })
    expect(residentOrders(here()).missing.row).toBe('no boat or ship of yours here')
  })

  it('offers a haul route by boat from the shore beside it (`CONTEXT.md`: Haul route by water)', () => {
    const haul = (h: Parameters<typeof here>[0]) =>
      residentActions(here(h)).filter((a) => a.id === 'haul')
    expect(haul({ boatToRow: {} })).toEqual([
      expect.objectContaining({ label: 'Haul route…', opens: true }),
    ])
    expect(haul({ boatToRow: {}, picking: 'haul' })[0]).toMatchObject({
      label: 'Pick the other stop…',
    })
    // Aboard, the route can't start: its first stop is the shore they stand on.
    expect(haul({ boatToRow: {}, aboard: true })).toEqual([])
    expect(residentOrders(here({ boatToRow: {}, aboard: true })).missing.haul).toBe(
      HAUL_STARTS_ASHORE,
    )
    expect(residentOrders(here({ boatToRow: { problem: 'the boat is full' } })).missing.haul).toBe(
      'the boat is full',
    )
    expect(haul({ boatToRow: {}, adult: false })).toEqual([])
  })

  it('offers boarding a boat of the realm beside them, never on horseback', () => {
    const board = (h: Parameters<typeof here>[0]) =>
      residentActions(here(h)).filter((a) => a.id === 'board')
    expect(board({ boatToBoard: true })).toEqual([
      expect.objectContaining({ label: 'Board boat', key: 'K' }),
    ])
    expect(board({ boatToBoard: true, riding: true })).toEqual([
      expect.objectContaining({ disabled: true, reason: 'no horse goes aboard: dismount first' }),
    ])
    expect(board({ aboard: true, boatToBoard: true }).map((a) => a.label)).toEqual(['Get off'])
    expect(residentOrders(here()).missing.board).toBe('no carriage or boat of yours here')
  })

  it('gives every shown action its own key', () => {
    const all = here({
      busy: true,
      carriage,
      pile,
      building: building({ kind: 'farm' }),
      road: building({ kind: 'road' }),
      othersInSight: 1,
      wallsInSight: 1,
      makeLeader: { problem: undefined },
      relocate: { problem: undefined },
      renamable: true,
      horseToRide: true,
      carriageToBoard: true,
    })
    const keys = residentActions(all).map((a) => a.key)
    expect(new Set(keys).size).toBe(keys.length)
  })

  it('offers Leader and heir only for an own resident who isn’t the Leader', () => {
    expect(ids(here())).not.toContain('makeLeader')
    const make = residentActions(here({ makeLeader: { problem: undefined } })).find(
      (a) => a.id === 'makeLeader',
    )
    expect(make).toMatchObject({ label: 'Leader and heir…', key: 'L', opens: true })
    expect(make?.disabled).toBeUndefined()
  })

  it('keeps Leader and heir on while they can be named heir or are the heir', () => {
    const problem = 'Ana must stand in the same city as your Leader'
    const row = (heir: { problem: string | undefined; named: boolean }) =>
      residentActions(here({ makeLeader: { problem, heir } })).find((x) => x.id === 'makeLeader')
    expect(row({ problem: undefined, named: false })?.disabled).toBeUndefined()
    expect(row({ problem: 'Ana is your Leader', named: true })?.disabled).toBeUndefined()
    expect(row({ problem: 'Ana is a child', named: false })).toMatchObject({
      disabled: true,
      reason: problem,
    })
  })

  it('offers Relocate for an own resident, a child too, off with the reason when it can’t go', () => {
    expect(ids(here())).not.toContain('relocate')
    const a = residentActions(here({ adult: false, relocate: { problem: undefined } }))
    expect(a.find((x) => x.id === 'relocate')).toMatchObject({
      label: 'Relocate…',
      key: 'V',
      opens: true,
    })
    const problem = 'carrying a child'
    expect(
      residentActions(here({ relocate: { problem } })).find((x) => x.id === 'relocate'),
    ).toMatchObject({ disabled: true, reason: problem })
    expect(
      groupOrders(a)
        .find((g) => g.group === 'move')
        ?.actions.map((x) => x.id),
    ).toContain('relocate')
  })

  it('offers Rename only for an own resident', () => {
    expect(ids(here())).not.toContain('rename')
    const a = residentActions(here({ renamable: true })).find((x) => x.id === 'rename')
    expect(a).toMatchObject({ label: 'Rename…', key: 'N', opens: true })
  })

  it('turns Make Leader off with the reason when the handover would be refused', () => {
    const problem = 'Ana must stand in the same city as your Leader'
    const a = residentActions(here({ makeLeader: { problem } }))
    expect(a.find((x) => x.id === 'makeLeader')).toMatchObject({ disabled: true, reason: problem })
    expect(actionForKey(a, 'l')).toBeUndefined()
  })
})

describe('whether a resident can be made Leader', () => {
  const realm = { id: 'me', leaderId: 'lead' }
  const grown = -30 * TICKS_PER_GAME_YEAR
  const person = (r: Partial<Resident> & Pick<Resident, 'id' | 'name'>): Resident =>
    ({ owner: 'me', health: 100, bornAt: grown, x: 10, y: 10, cityId: 'c1', ...r }) as Resident
  const leader = person({ id: 'lead', name: 'Old Bram' })
  const ana = person({ id: 'ana', name: 'Ana', x: 11 })
  const city = { id: 'c1', name: 'Oakford', realmId: 'me' } as City
  const contract = (startedAt: number | null): ContractView =>
    ({
      id: 'k1',
      lender: { realmId: 'me', realm: 'Me' },
      hirer: { realmId: 'them', realm: 'Them' },
      offeredBy: 'hirer',
      residents: [{ id: 'ana', name: 'Ana' }],
      days: 10,
      pricePerWeek: 5,
      storage: null,
      startedAt,
      endsAt: null,
      weeks: 0,
      paidWeeks: 0,
      payBy: null,
    }) as ContractView
  const seen = (diplomacy: Partial<Pick<Diplomacy, 'alliance' | 'contracts'>> = {}) => ({
    alliance: null,
    contracts: [],
    ...diplomacy,
  })
  /** The mirror holds the city, its town hall and `residents` (`test-mirror.ts`). */
  const inSight = (...residents: Resident[]) =>
    mirrorOf({
      size: 256,
      cities: [city],
      buildings: [building({ id: 'th', kind: 'townHall', cityId: 'c1', x: 10, y: 10 })],
      residents,
    })
  const makeLeaderProblem = (
    d: ReturnType<typeof seen>,
    r: typeof realm,
    lead: Resident,
    target: Resident,
  ) => {
    inSight(lead, ...(target.id === lead.id ? [] : [target]))
    return handOverCheck(d, r, target.id)
  }
  const nameHeirProblem = (d: ReturnType<typeof seen>, r: typeof realm, target: Resident) => {
    inSight(...(target.id === leader.id ? [] : [leader]), target)
    return heirCheck(d, r, target.id)
  }

  it('can when both stand in the same city of the realm and the resident serves no one', () => {
    expect(makeLeaderProblem(seen(), realm, leader, ana)).toBeUndefined()
  })

  it('can’t while the Leader is out of the city', () => {
    const away = { ...leader, x: 60, y: 60 }
    expect(makeLeaderProblem(seen(), realm, away, ana)).toBe(
      'Ana must stand in the same city as your Leader',
    )
  })

  it('can’t make a child Leader', () => {
    const child = { ...ana, bornAt: 0 }
    expect(makeLeaderProblem(seen(), realm, leader, child)).toBe('Ana is a child')
  })

  it('can’t make someone in a mercenary contract or named in an offer Leader', () => {
    expect(makeLeaderProblem(seen({ contracts: [contract(0)] }), realm, leader, ana)).toBe(
      'Ana is in a mercenary contract',
    )
    expect(makeLeaderProblem(seen({ contracts: [contract(null)] }), realm, leader, ana)).toBe(
      'Ana is named in a mercenary contract offer',
    )
  })

  it('can’t make someone in the alliance army Leader', () => {
    const alliance = {
      id: 'a1',
      name: 'North',
      leaderId: 'them',
      members: [],
      invites: [],
      army: [{ realmId: 'me', realm: 'Me', is: 'resident' as const, id: 'ana', recallAt: null }],
    }
    expect(makeLeaderProblem(seen({ alliance }), realm, leader, ana)).toBe(
      'Ana is in the alliance army',
    )
  })

  it('can’t make another realm’s resident Leader', () => {
    const theirs = { ...ana, owner: 'them' }
    expect(makeLeaderProblem(seen(), realm, leader, theirs)).toBe('not one of your residents')
  })

  it('names an heir from anywhere, but not the Leader, a child, a soldier lent out or a homeless one', () => {
    const away = { ...ana, x: 200, y: 200 }
    expect(nameHeirProblem(seen(), realm, away)).toBeUndefined()
    expect(nameHeirProblem(seen(), realm, leader)).toBe('Old Bram is your Leader')
    expect(nameHeirProblem(seen(), realm, { ...ana, bornAt: 0 })).toBe('Ana is a child')
    expect(nameHeirProblem(seen({ contracts: [contract(0)] }), realm, ana)).toBe(
      'Ana is in a mercenary contract',
    )
    expect(nameHeirProblem(seen(), realm, { ...ana, cityId: null })).toBe(
      'Ana lives in no city of your realm',
    )
    expect(nameHeirProblem(seen(), realm, { ...ana, owner: 'them' })).toBe(
      'not one of your residents',
    )
  })
})
