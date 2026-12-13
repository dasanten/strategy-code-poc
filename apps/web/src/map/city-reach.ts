import { FOOTPRINT } from '@csp/balance'
import { ReachIndex, type ReachBuilding, type ReachThing } from '@csp/lang-wasm'
import type { Building, SeenCity } from '@csp/shared-types'
import type { MapWorld } from './map-world.js'
import { structuresOf } from './structures.js'
import type { ReachBox } from './city-hold.js'
import { wrap, wrapDelta } from '../world/terrain.js'
import { emblemsOf, lastSeenEmblemsOf } from './viewer.js'

/**
 * What of the world the overview draws (`CONTEXT.md`: Overview, Reach): every city is its emblem
 * over its plain ground, and what is in its reach and at home there is left out: its buildings
 * and piles, its residents, horses and carriages. Whoever only passes through (another city's
 * people, caravans, vessels) and an army outside the city are on the land and stay, as do roads,
 * walls and gates.
 */

/** What `overviewOf` makes of a world. */
export interface Overview {
  /** The world less what its cities hold, for drawing and picking what is on the land. */
  land: MapWorld
  /** The cities drawn as an emblem, by id. */
  shut: ReadonlySet<string>
  /** The ground of each city the Player knows, by city id, drawn under its emblem. */
  grounds: ReadonlyMap<string, CityGround>
  /** The city in whose reach each place lies, if it is drawn as an emblem. */
  citiesAt(places: readonly { x: number; y: number }[]): (string | undefined)[]
  /** The city in whose reach something is, drawn as an emblem or not. */
  reachAt(thing: ReachThing): string | undefined
  /** Who is at home in a city drawn as an emblem (`CONTEXT.md`: Home routine), picked or not. */
  atHome: ReadonlySet<string>
  /** How far a city's reach goes, once the Player knows where the city is. */
  reachBox(cityId: string): ReachBox | undefined
}

/** A city's area as a plain shape (`CONTEXT.md`: City area), with the gaps it goes all round. */
export interface CityGround {
  /** Its tiles as x, y pairs. */
  tiles: Int32Array
  /** The tiles' sides on its outline, as x, y and the side (`EDGE`). */
  edges: Int32Array
  /** A tile of it, and how many tiles from it, along either side, it reaches. */
  x: number
  y: number
  reach: number
}

/** The sides of a tile in `CityGround.edges`: how far the neighbour across it is. */
export const EDGE = [
  [0, -1],
  [1, 0],
  [0, 1],
  [-1, 0],
] as const

/** Reaches and grounds, kept while no building the Player knows comes, goes or changes hands. */
interface Reaches {
  size: number
  from: readonly ReachBuilding[]
  index: ReachIndex
  /** The city each building is in the reach of: those in sight, then those last seen. */
  ofBuildings: readonly (string | null)[]
  grounds: ReadonlyMap<string, CityGround>
  /** The city that goes all round each tile in a gap of its area, by tile (`tileKey`). */
  gaps: ReadonlyMap<number, string>
  /** The boxes asked for so far (`boxOf`), by city id. */
  boxes: Map<string, ReachBox | undefined>
}
let kept: Reaches | undefined

/** The last overview worked out: a map draws many frames of the same world. */
let last:
  | { world: MapWorld; picked: readonly string[]; open: string | undefined; overview: Overview }
  | undefined

const NOBODY: readonly string[] = []

/**
 * The overview of what the Player sees. `picked` residents are drawn wherever they are, so an
 * order's way starts at someone. `open` is the city whose view the Player is in (`CONTEXT.md`: City
 * view), drawn with everything in its reach and no emblem. The admin map has no overview: it shows
 * the whole world as it is.
 */
export function overviewOf(
  world: MapWorld,
  picked: readonly string[] = NOBODY,
  open?: string,
): Overview {
  if (last?.world === world && last.picked === picked && last.open === open) return last.overview
  const overview = world.admin ? asItIs(world) : workOut(world, new Set(picked), open)
  last = { world, picked, open, overview }
  return overview
}

const asItIs = (world: MapWorld): Overview => ({
  land: world,
  shut: new Set(),
  grounds: new Map(),
  citiesAt: (places) => places.map(() => undefined),
  reachAt: () => undefined,
  atHome: new Set(),
  reachBox: () => undefined,
})

function workOut(world: MapWorld, picked: ReadonlySet<string>, open?: string): Overview {
  const reaches = reachesOf(world)
  const { index, ofBuildings, grounds, gaps } = reaches
  const citiesOf = (things: readonly ReachThing[]) =>
    index
      .ofThings(things)
      .map((c, i) => c ?? gaps.get(tileKey(things[i]!.x, things[i]!.y, world.map.size)))
  // Only a city with an emblem can stand for what is in it.
  const emblems = [...emblemsOf(world), ...lastSeenEmblemsOf(world)]
  const shut = new Set(emblems.map((e) => e.id).filter((id) => id !== open))
  const inside = (city: string | null | undefined): city is string => !!city && shut.has(city)

  const hidden = (b: Building, i: number) => !STAYS.has(b.kind) && inside(ofBuildings[i])
  const { buildings, lastSeen } = world
  const land: MapWorld = { ...world, buildings: buildings.filter((b, i) => !hidden(b, i)) }
  if (lastSeen) {
    const n = buildings.length
    const left = lastSeen.buildings.filter((b, i) => !hidden(b, n + i))
    land.lastSeen = { ...lastSeen, buildings: left }
  }

  // Where each of them is. A soldier is at home only in the city itself, not on the land around
  // it on the way to its workplaces, so an army shows as soon as it leaves.
  const { residents, horses, carriages, piles } = world
  const machines = world.machines ?? []
  const soldiers = new Set(world.armies.flatMap((a) => a.memberIds))
  const things: ReachThing[] = [
    ...residents.map((r) => (soldiers.has(r.id) ? { x: r.x, y: r.y } : r)),
    ...horses,
    ...carriages,
    ...machines.map(({ x, y }) => ({ x, y })),
    ...piles.map(({ x, y }) => ({ x, y })),
  ]
  const where = citiesOf(things)
  let from = 0
  const next = <T>(list: readonly T[]) => {
    const at = where.slice(from, (from += list.length))
    return new Map(list.map((e, i) => [e, at[i]]))
  }
  const residentsAt = next(residents)
  const horsesAt = next(horses)
  const carriagesAt = next(carriages)
  const machinesAt = next(machines)
  const pilesAt = next(piles)
  const atHome = (e: { cityId?: string | null }, city: string | null | undefined) =>
    inside(city) && e.cityId === city

  // A caravan is always on its way (`CONTEXT.md`: Caravan), also at its post.
  const caravans = [...world.caravans, ...world.traders]
  const passing = new Set(caravans.flatMap((c) => [c.carriageId, c.driverId, ...c.escortIds]))
  const hiddenCarriages = new Set(
    carriages.filter((k) => !passing.has(k.id) && atHome(k, carriagesAt.get(k))).map((k) => k.id),
  )
  // A siege machine is at home where its crew is, or with nobody at it where its realm is.
  const byId = new Map(residents.map((r) => [r.id, r]))
  const realmOf = new Map(world.cities.map((c) => [c.id, c.realmId]))
  const hiddenMachines = machines.filter((m) => {
    const city = machinesAt.get(m)
    const crew = m.crewIds.map((id) => byId.get(id)).find((r) => r !== undefined)
    if (crew) return atHome(crew, city)
    return inside(city) && m.realmId !== null && realmOf.get(city) === m.realmId
  })
  const crews = new Map(machines.flatMap((m) => m.crewIds.map((id) => [id, m])))

  // Whoever is in or on something goes with it: passengers, a crew, a rider's horse, a hitched one.
  const atHomeIds = new Set<string>()
  const hiddenResidents = new Set<string>()
  for (const r of residents) {
    if (passing.has(r.id)) continue
    const machine = crews.get(r.id)
    const hides =
      r.aboard !== undefined
        ? hiddenCarriages.has(r.aboard)
        : machine
          ? hiddenMachines.includes(machine)
          : atHome(r, residentsAt.get(r))
    if (!hides) continue
    atHomeIds.add(r.id)
    if (!picked.has(r.id)) hiddenResidents.add(r.id)
  }
  const riders = new Map(residents.flatMap((r) => (r.riding ? [[r.riding, r.id]] : [])))
  const pulls = new Map(carriages.flatMap((k) => (k.horseId ? [[k.horseId, k.id]] : [])))
  const hiddenHorse = (h: MapWorld['horses'][number]) => {
    const rider = riders.get(h.id)
    if (rider !== undefined) return hiddenResidents.has(rider)
    const carriage = pulls.get(h.id)
    if (carriage !== undefined) return hiddenCarriages.has(carriage)
    return atHome(h, horsesAt.get(h))
  }
  land.residents = residents.filter((r) => !hiddenResidents.has(r.id))
  land.horses = horses.filter((h) => !hiddenHorse(h))
  land.carriages = carriages.filter((k) => !hiddenCarriages.has(k.id))
  if (world.machines) land.machines = machines.filter((m) => !hiddenMachines.includes(m))
  land.piles = piles.filter((p) => !inside(pilesAt.get(p)))

  return {
    land,
    shut,
    grounds,
    atHome: atHomeIds,
    citiesAt: (places) =>
      citiesOf(places.map(({ x, y }) => ({ x, y }))).map((city) =>
        inside(city) ? city : undefined,
      ),
    reachAt: ({ x, y, cityId }) => citiesOf([{ x, y, cityId }])[0] ?? undefined,
    reachBox: (id) => {
      const { boxes } = reaches
      if (!boxes.has(id)) boxes.set(id, boxOf(reaches, id))
      return boxes.get(id)
    },
  }
}

/** How far a city's reach goes from its town hall: its area and the workplaces beyond it. */
function boxOf({ size, from, ofBuildings, grounds }: Reaches, id: string): ReachBox | undefined {
  const ground = grounds.get(id)
  const at = from.find((b) => b.kind === 'townHall' && b.cityId === id) ?? ground
  if (!at) return undefined
  const box: ReachBox = { x: at.x, y: at.y, left: 0, right: 0, up: 0, down: 0 }
  const reachTo = (x: number, y: number) => {
    const [dx, dy] = [wrapDelta(at.x, x, size), wrapDelta(at.y, y, size)]
    box.left = Math.max(box.left, -dx)
    box.right = Math.max(box.right, dx)
    box.up = Math.max(box.up, -dy)
    box.down = Math.max(box.down, dy)
  }
  if (ground)
    for (let i = 0; i < ground.tiles.length; i += 2) reachTo(ground.tiles[i]!, ground.tiles[i + 1]!)
  from.forEach((b, i) => {
    if (ofBuildings[i] !== id || STAYS.has(b.kind)) return
    reachTo(b.x, b.y)
    reachTo(b.x + FOOTPRINT[b.kind] - 1, b.y + FOOTPRINT[b.kind] - 1)
  })
  return box
}

/** What a city's reach leaves on the map: its streets and its walls, as part of its plain shape. */
const STAYS: ReadonlySet<string> = new Set(['road', 'wall', 'gate'])

/** The reaches of the cities the Player knows, from the buildings in sight and last seen. */
function reachesOf(world: MapWorld): Reaches {
  const { size } = world.map
  const cities: readonly SeenCity[] = [...world.cities, ...(world.lastSeen?.cities ?? [])]
  // A workplace on the land belongs to the city whose books it is on (`CONTEXT.md`: Reach).
  const books = new Map(cities.flatMap((c) => (c.workplaceIds ?? []).map((id) => [id, c.id])))
  const known = [...world.buildings, ...(world.lastSeen?.buildings ?? [])]
  const from = known.map((b) => ({ ...b, cityId: b.cityId ?? books.get(b.id) ?? null }))
  if (kept?.size === size && sameBuildings(kept.from, from)) return kept
  const index = new ReachIndex(from, size)
  const grounds = new Map<string, CityGround>()
  const gaps = new Map<number, string>()
  for (const [id, area] of structuresOf(known, size).areas) {
    const inner = gapsOf(area, size)
    for (let i = 0; i < inner.length; i += 2) gaps.set(tileKey(inner[i]!, inner[i + 1]!, size), id)
    const tiles = Int32Array.from([...area.tiles, ...inner])
    grounds.set(id, { ...area, tiles, edges: outline(tiles, size) })
  }
  kept?.index.free()
  kept = { size, from, index, ofBuildings: index.ofBuildings(), grounds, gaps, boxes: new Map() }
  return kept
}

/** Whether the buildings are the same as far as reaches go: goods and work on them don't matter. */
function sameBuildings(a: readonly ReachBuilding[], b: readonly ReachBuilding[]): boolean {
  return (
    a.length === b.length &&
    a.every((p, i) => {
      const q = b[i]!
      return (
        p.x === q.x &&
        p.y === q.y &&
        p.kind === q.kind &&
        p.cityId === q.cityId &&
        !p.site === !q.site &&
        (p.ruinedAt === undefined) === (q.ruinedAt === undefined)
      )
    })
  )
}

const tileKey = (x: number, y: number, size: number) => wrap(y, size) * size + wrap(x, size)

/**
 * The tiles an area goes all round without holding them, as x, y pairs: a square or a park in the
 * middle of a city is the city's as anyone sees it. Found by walking in from outside.
 */
function gapsOf(area: Omit<CityGround, 'edges'>, size: number): number[] {
  const { tiles, x, y, reach } = area
  // The square around the area and one tile more on each side, which all joins up outside it. An
  // area that reaches round the map has no outside to walk in from.
  const side = 2 * (reach + 1) + 1
  if (side > size) return []
  const FREE = 0
  const HELD = 1
  const OUTSIDE = 2
  const square = new Uint8Array(side * side)
  for (let i = 0; i < tiles.length; i += 2) {
    const dx = wrapDelta(x, tiles[i]!, size) + reach + 1
    const dy = wrapDelta(y, tiles[i + 1]!, size) + reach + 1
    square[dy * side + dx] = HELD
  }
  square[0] = OUTSIDE
  const open = [0]
  while (open.length > 0) {
    const at = open.pop()!
    const [cx, cy] = [at % side, Math.floor(at / side)]
    for (const [dx, dy] of EDGE) {
      const [nx, ny] = [cx + dx, cy + dy]
      if (nx < 0 || ny < 0 || nx >= side || ny >= side) continue
      const to = ny * side + nx
      if (square[to] !== FREE) continue
      square[to] = OUTSIDE
      open.push(to)
    }
  }
  const out: number[] = []
  square.forEach((s, i) => {
    if (s !== FREE) return
    const [cx, cy] = [i % side, Math.floor(i / side)]
    out.push(wrap(x + cx - reach - 1, size), wrap(y + cy - reach - 1, size))
  })
  return out
}

/** The sides of the tiles (x, y pairs) with none of them across. */
function outline(tiles: Int32Array, size: number): Int32Array {
  const key = (x: number, y: number) => tileKey(x, y, size)
  const held = new Set<number>()
  for (let i = 0; i < tiles.length; i += 2) held.add(key(tiles[i]!, tiles[i + 1]!))
  const edges: number[] = []
  for (let i = 0; i < tiles.length; i += 2) {
    const [x, y] = [tiles[i]!, tiles[i + 1]!]
    EDGE.forEach(([dx, dy], side) => {
      if (!held.has(key(x + dx, y + dy))) edges.push(x, y, side)
    })
  }
  return Int32Array.from(edges)
}
