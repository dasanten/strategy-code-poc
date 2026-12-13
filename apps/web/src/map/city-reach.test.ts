import { describe, expect, it } from 'vitest'
import { CITY_AREA_MARGIN, CITY_REACH_WALK } from '@csp/balance'
import type { Building, BuildingKind, SeenCity } from '@csp/shared-types'
import { cityAlarms } from './city-alarm.js'
import { overviewOf } from './city-reach.js'
import { emblemRadius } from './far.js'
import { pickUnder, type PickScene } from './map-picks.js'
import type { MapWorld } from './map-world.js'

const size = 1024

const building = (
  id: string,
  kind: BuildingKind,
  x: number,
  cityId: string | null = 'c1',
): Building => ({ id, kind, cityId, x, y: 100 })
const city = (id: string, realmId: string | null, more: Partial<SeenCity> = {}): SeenCity => ({
  id,
  name: id,
  realmId,
  townHallId: `${id}-hall`,
  occupation: null,
  ...more,
})

/** Where the City area of c1 ends: its house covers 110 and 111. */
const edge = 111 + CITY_AREA_MARGIN
/** A mine on c1's books, on the land a short walk east of it. */
const mine = edge + 40

/** c1 of the Player's realm r1, with a mine beside it, and a farm of nobody's far off. */
const world = (more: object = {}): MapWorld =>
  ({
    map: { size },
    home: { realmId: 'r1', leaderId: null, x: 100, y: 100 },
    cities: [city('c1', 'r1', { workplaceIds: ['mine'] })],
    buildings: [
      building('c1-hall', 'townHall', 100),
      building('house', 'house', 110),
      building('wall', 'wall', 96),
      building('road', 'road', 105),
      building('mine', 'mine', mine, null),
      building('farm', 'farm', edge + CITY_REACH_WALK + 50, null),
    ],
    residents: [],
    horses: [],
    carriages: [],
    piles: [],
    armies: [],
    caravans: [],
    traders: [],
    diplomacy: {},
    ...more,
  }) as unknown as MapWorld

const at = (id: string, x: number, cityId: string | null = 'c1', more: object = {}) => ({
  id,
  owner: 'r1',
  realmId: 'r1',
  x,
  y: 100,
  cityId,
  ...more,
})
const ids = (list: readonly { id: string }[] | undefined) => (list ?? []).map((e) => e.id)

describe('overviewOf', () => {
  it("leaves out a city's buildings and its workplaces in reach, not its roads and walls", () => {
    const { land, shut } = overviewOf(world())
    expect([...shut]).toEqual(['c1'])
    expect(ids(land.buildings)).toEqual(['wall', 'road', 'farm'])
  })

  it('leaves out who is at home, on their way to work too, and shows who passes through', () => {
    const { land } = overviewOf(
      world({
        residents: [
          at('home', 103),
          at('commuter', edge + 20),
          at('explorer', edge + CITY_REACH_WALK + 20),
          at('visitor', 103, 'c2'),
          at('enemy', 103, 'c9', { owner: 'r2' }),
          at('aboard', 103, 'c2', { aboard: 'cart' }),
          at('rider', 103, 'c2', { riding: 'mount' }),
        ],
        carriages: [at('cart', 103), at('guest-cart', 103, 'c2', { horseId: 'hitched' })],
        horses: [at('mare', 103), at('mount', 103), at('hitched', 103)],
        piles: [
          { x: 103, y: 100, goods: {} },
          { x: edge + 20, y: 100, goods: {} },
        ],
      }),
    )
    expect(ids(land.residents)).toEqual(['explorer', 'visitor', 'enemy', 'rider'])
    expect(ids(land.carriages)).toEqual(['guest-cart'])
    expect(ids(land.horses)).toEqual(['mount', 'hitched'])
    expect(land.piles.map((p) => p.x)).toEqual([edge + 20])
  })

  it('shows an army as soon as it is out of the city, and a caravan at its post', () => {
    const { land } = overviewOf(
      world({
        residents: [at('guard', 103), at('soldier', edge + 2), at('driver', 103)],
        carriages: [at('wagon', 103)],
        armies: [{ id: 'a', realmId: 'r1', memberIds: ['guard', 'soldier'] }],
        caravans: [{ id: 'cv', carriageId: 'wagon', driverId: 'driver', escortIds: [] }],
      }),
    )
    expect(ids(land.residents)).toEqual(['soldier', 'driver'])
    expect(ids(land.carriages)).toEqual(['wagon'])
  })

  it('shows those picked wherever they are, and still says they are at home', () => {
    const w = world({ residents: [at('a', 103), at('b', 103), at('out', 103, 'c2')] })
    const overview = overviewOf(w, ['b'])
    expect(ids(overview.land.residents)).toEqual(['b', 'out'])
    expect([...overview.atHome]).toEqual(['a', 'b'])
    expect(overviewOf(w, [], 'c1').atHome.size).toBe(0)
  })

  it('shows a siege machine of others at the walls, not one kept at home', () => {
    const machine = (id: string, realmId: string, crewIds: string[]) => ({
      id,
      kind: 'ram',
      realmId,
      x: 98,
      y: 100,
      crewIds,
    })
    const { land } = overviewOf(
      world({
        residents: [at('crew', 98, 'c9', { owner: 'r2' })],
        machines: [machine('theirs', 'r2', ['crew']), machine('ours', 'r1', [])],
      }),
    )
    expect(ids(land.machines)).toEqual(['theirs'])
    expect(ids(land.residents)).toEqual(['crew'])
  })

  it('stands for a remembered city too, and for one whose town hall is only remembered', () => {
    const remembered = { cities: [], buildings: [building('c1-hall', 'townHall', 100)] }
    const half = world({ lastSeen: remembered })
    half.buildings = half.buildings.filter((b) => b.kind !== 'townHall')
    expect([...overviewOf(half).shut]).toEqual(['c1'])
    const w = world()
    const gone = overviewOf({ ...w, cities: [], buildings: [], lastSeen: w } as MapWorld)
    expect([...gone.shut]).toEqual(['c1'])
    expect(ids(gone.land.lastSeen?.buildings)).toEqual(['wall', 'road', 'farm'])
  })

  it('says whose reach a place is in', () => {
    const { citiesAt } = overviewOf(world())
    const places = [103, edge + 20, mine, edge + CITY_REACH_WALK + 50].map((x) => ({ x, y: 100 }))
    expect(citiesAt(places)).toEqual(['c1', undefined, 'c1', undefined])
  })

  it("outlines a city's ground all round", () => {
    const { tiles, edges } = overviewOf(world()).grounds.get('c1')!
    // West of the wall to east of the house, and as high as the town hall and its margin.
    const xs = Array.from({ length: tiles.length / 2 }, (_, i) => tiles[2 * i]!)
    expect([Math.min(...xs), Math.max(...xs)]).toEqual([96 - CITY_AREA_MARGIN, edge])
    const sides = [0, 0, 0, 0]
    for (let i = 0; i < edges.length; i += 3) sides[edges[i + 2]!]!++
    // As much of the outline looks north as south, and east as west.
    expect(sides[0]).toBe(sides[2])
    expect(sides[1]).toBe(sides[3])
    expect(sides[0]).toBeGreaterThanOrEqual(edge - (96 - CITY_AREA_MARGIN) + 1)
  })

  it('holds the gaps a city goes all round, as its walls go round a green', () => {
    const wall = (x: number, y: number) => ({ ...building(`w${x},${y}`, 'wall', x), y })
    const ring = Array.from({ length: 41 }, (_, i) => 60 + i).flatMap((i) => [
      wall(i, 60),
      wall(i, 100),
      wall(60, i),
      wall(100, i),
    ])
    const w = world({ buildings: [building('c1-hall', 'townHall', 100), ...ring] })
    const { citiesAt, grounds } = overviewOf(w)
    expect(
      citiesAt([
        { x: 80, y: 80 },
        { x: 80, y: 40 },
      ]),
    ).toEqual(['c1', undefined])
    const { edges } = grounds.get('c1')!
    const inside = (i: number) =>
      edges[i]! > 65 && edges[i]! < 95 && edges[i + 1]! > 65 && edges[i + 1]! < 95
    expect(Array.from({ length: edges.length / 3 }, (_, i) => inside(3 * i))).not.toContain(true)
  })

  it('draws the city whose view the Player is in with everything in it, and no emblem', () => {
    const w = world({ residents: [at('home', 103)] })
    const { land, shut, citiesAt, reachAt } = overviewOf(w, [], 'c1')
    expect([...shut]).toEqual([])
    expect(ids(land.buildings)).toEqual(ids(w.buildings))
    expect(ids(land.residents)).toEqual(['home'])
    expect(citiesAt([{ x: 103, y: 100 }])).toEqual([undefined])
    expect(reachAt({ x: 103, y: 100 })).toBe('c1')
  })

  it("says how far a city's reach goes from its town hall, to its furthest workplace", () => {
    const { reachBox } = overviewOf(world())
    const box = reachBox('c1')!
    expect(box).toMatchObject({ x: 100, y: 100, left: CITY_AREA_MARGIN + 4 })
    expect(box.right).toBeGreaterThanOrEqual(mine - 100)
    expect(box.right).toBeLessThan(mine - 90)
    expect(reachBox('nowhere')).toBeUndefined()
  })

  it('leaves the admin map as it is', () => {
    const w = world({ admin: { emblems: [] } })
    expect(overviewOf(w).land).toBe(w)
  })
})

describe('a click in the overview', () => {
  const scene = (w: MapWorld, scale: number): PickScene => ({
    cam: { x: 100, y: 100, scale },
    view: { width: 1600, height: 900 },
    mapSize: size,
    world: w,
    spots: new Map(),
    controlMode: 'unit',
    selected: [],
  })
  /** A click on the middle of tile (x, 100). */
  const click = (w: MapWorld, x: number, scale = 12) =>
    pickUnder(scene(w, scale), { x: 800 + (x - 100 + 0.5) * scale, y: 450 + 0.5 * scale })

  it('picks the city anywhere in its reach, not a tile, building or resident in it', () => {
    const w = world({ residents: [at('home', 112)] })
    expect(click(w, 112)).toEqual({ kind: 'city', id: 'c1' })
    expect(click(w, mine)).toEqual({ kind: 'city', id: 'c1' })
    expect(click(w, edge + 10)).toMatchObject({ kind: 'tile', x: edge + 10 })
  })

  it("picks the Player's own passing through, whom the map draws", () => {
    const w = world({ residents: [at('visitor', 112, 'c2')], carriages: [at('cart', 107, 'c2')] })
    expect(click(w, 112)).toEqual({ kind: 'resident', id: 'visitor' })
    expect(click(w, 107)).toMatchObject({ kind: 'tile', on: { kind: 'carriage', id: 'cart' } })
  })
})

describe('emblems', () => {
  it('grow with the zoom tier', () => {
    const r = (scale: number) => emblemRadius('town', false, scale)
    expect(r(4)).toBeLessThan(r(10))
    expect(r(10)).toBeLessThan(r(20))
  })

  it('warn of an attack before any other alarm', () => {
    const alarmed = at('w', 103, 'c1', { script: { scriptId: 0, task: 'alarm' } })
    const worker = at('w', 103, 'c1', { script: { scriptId: 0, task: 'work' } })
    const of = (w: object) => cityAlarms(world(w)).get('c1')
    expect(of({ residents: [worker] })).toBeUndefined()
    expect(of({ residents: [alarmed] })).toBe('alarm')
    const cities = [city('c1', 'r1', { underAttack: true })]
    expect(of({ residents: [alarmed], cities })).toBe('attack')
  })
})
