import { putAwayUnits } from '@csp/lang-wasm'
import { Terrain, tileIndex } from '../world/terrain.js'
import { UNEXPLORED } from '@csp/shared-types'
import { aboutTime, timeLeft } from './estimates.js'
import { worldMirror } from '../world/world-mirror.js'
import { drivenCarriageId } from '../transport/carriages.js'
import { isVesselId } from '../transport/vessels.js'
import { isDown } from '../world/world.js'
import { MAX_WORKERS, roadTiles } from '../building/building.js'
import { covers } from '../building/footprint.js'
import type {
  Building,
  City,
  Good,
  GoodsPlace,
  GoodsWanted,
  Horse,
  Resident,
  ResidentOrder,
  ScriptSummary,
  SeenScript,
  Task,
  UpSide,
} from '@csp/shared-types'
import { BUILDING_NAMES } from '../city/city-view.js'
import { selectedWay } from '../map/way.js'
import { GOOD_LABELS, goodLabel } from '../ui/goods-grid.js'
import { orderDoing } from './order-doing.js'
import { queueSteps } from '../queue/queue.js'
import type { BuildingKind, Queue } from '@csp/shared-types'

/** What the Doing line is worked out from: the resident's order and the script they run. */
export interface DoingOf {
  order: ResidentOrder | null
  /** The horse they ride: their walks say "Riding" (`CONTEXT.md`: Riding). */
  riding?: string
  /** Expecting a child, which shows while they have no order. */
  carrying?: unknown
  script?: SeenScript
  /** The carriage they are aboard (`CONTEXT.md`: Passenger), which shows while they have no order. */
  aboard?: string
  /** What they carry: storing names only those of its goods (`CONTEXT.md`: Store). */
  carried?: Partial<Record<Good, number>>
  /** What their defence script keeps aside (`CONTEXT.md`: Defence script), if one runs. */
  interrupted?: { order: ResidentOrder | null; script?: SeenScript }
  /** Down (`CONTEXT.md`: Down): from the world, or as a Player sees them. */
  down?: true
  downUntil?: number
  /** Up on a wall walk (`CONTEXT.md`: Wall walk), from the side they came up. */
  up?: UpSide
  /** Their queue (`CONTEXT.md`: Queue), if they work through one. */
  queue?: unknown
  /** Where they stand: Idle at a workplace says they are not working it (`CONTEXT.md`: Work here). */
  x?: number
  y?: number
}

/** The Doing line of someone up on a wall walk with nothing to do (`CONTEXT.md`: Wall walk). */
const UP_ON_THE_WALL = 'Up on the wall walk'

/**
 * Whether a driver just struck drives on with their defence script yet to say otherwise, so their
 * line stays what they were doing and doesn't flicker at each blow (`CONTEXT.md`: On a carriage
 * under attack).
 */
function drivesOn(r: {
  order?: ResidentOrder | null
  interrupted?: DoingOf['interrupted']
  script?: SeenScript
}): boolean {
  if (r.script?.task !== 'defend' || r.script.doing || !r.interrupted) return false
  const driving = drivenCarriageId({ order: r.order ?? null })
  return driving !== undefined && driving === drivenCarriageId(r.interrupted)
}

/**
 * A resident's Doing line (`CONTEXT.md`: Doing): what the script last gave `doing()`, else what
 * their task and current order have them doing, "Building a house: fetching 10 wood from the
 * storage". The script's name is not part of it; the card and list show it on a line of its own.
 * A passenger with no order is "Aboard a carriage", heading where its driver among `residents`
 * drives it. While the script waits on the order (`CONTEXT.md`: Running a script, Waiting), the
 * line ends in "· script waiting". Someone up on a wall walk with nothing to do is "Up on the wall
 * walk"; with something to do, their line ends in "· on the wall walk". For a resident going about
 * their day (`inTheirDay`) it is `dayLine`.
 */
export function doingLine(r: DoingOf, seen: DoingSeen): string {
  if (drivesOn(r)) {
    const goingOn = { ...r }
    delete goingOn.interrupted
    if (r.interrupted!.script) goingOn.script = r.interrupted!.script
    else delete goingOn.script
    return doingLine(goingOn, seen)
  }
  const day = seen.inTheirDay && !r.interrupted ? dayLine(r, seen) : undefined
  if (day !== undefined) return day
  const doing = doingOfOrder(r, seen)
  // Up on a wall walk, whatever they do there (`CONTEXT.md`: Wall walk).
  const up = r.up && !isDown(r) && doing !== UP_ON_THE_WALL
  const line = up ? `${doing} · on the wall walk` : doing
  return r.script?.waiting ? `${line} · script waiting` : line
}

/**
 * The small line under the Doing line naming the script a resident runs (`CONTEXT.md`: Doing):
 * the script's name, left out when it is the default script of their task, which the Doing line
 * already says ("Working the farm" alone). Undefined while they run no script.
 */
export function scriptLine(
  r: { script?: SeenScript },
  scripts: readonly ScriptSummary[],
): string | undefined {
  if (!r.script || taskOf(r.script, scripts)) return undefined
  return scripts.find((s) => s.id === r.script!.scriptId)?.name ?? 'a script'
}

/**
 * What someone Down is doing (`CONTEXT.md`: Down): lying Down from hunger, with about how long
 * is left before they die when that is seen (`downUntil`) and `tick` is given.
 */
function downLine(r: { downUntil?: number }, tick?: number): string {
  if (r.downUntil === undefined || tick === undefined) return 'Down from hunger'
  return `Down from hunger: ${timeLeft(r.downUntil - tick)}`
}

/** What else the Doing line is worked out from (`doingLine`). */
interface DoingSeen {
  scripts?: readonly ScriptSummary[]
  buildings?: readonly (Pick<Building, 'id' | 'kind'> & Partial<Pick<Building, 'x' | 'y'>>)[]
  residents?: readonly Pick<Resident, 'order'>[]
  /** The cities the Player knows, to name where a resident relocates to (`CONTEXT.md`: Relocate). */
  cities?: readonly Pick<City, 'id' | 'name'>[]
  /** The horses the Player knows, to name the two being bred (`CONTEXT.md`: Breeding). */
  horses?: readonly Pick<Horse, 'id' | 'name'>[]
  /** About how many ticks until they arrive where they walk, ride or drive (`arrivalTicks`). */
  arrives?: number
  /** The world's tick, to say how long someone Down has left. */
  tick?: number
  /** They are at home in a city whose view the Player is not in (`InTheirDay`). */
  inTheirDay?: boolean
}

/** Whoever works through a script or queue that says nothing better of what they are at. */
const ABOUT_THEIR_DAY = 'Busy in the city'

/**
 * What a resident at home does in their day (`CONTEXT.md`: Doing), without the step they are at,
 * where they walk or how long it takes: "Working the farm", "Gathering wood", "Hauling wood to 5,
 * 6". Their script's own words go first. Undefined for whoever's line has no such step: Down, with
 * nothing to do, or at an order of its own that is not part of a script or queue.
 */
function dayLine(
  r: DoingOf,
  { scripts = [], cities = [], horses = [], buildings = [] }: DoingSeen,
): string | undefined {
  if (isDown(r)) return undefined
  if (r.script?.doing) return r.script.doing
  const o = r.order
  const task = r.script && taskOf(r.script, scripts)
  if (!o && (r.aboard !== undefined || r.up)) return undefined
  if (o?.kind === 'haul' && (!task || task === 'haul')) {
    return `Hauling ${goodsLine(Object.fromEntries(o.goods.map((g) => [g, null])))} to ${o.to.x}, ${o.to.y}`
  }
  if (!task && !r.script && !r.queue) return undefined
  const good = r.script?.params?.good
  const what =
    task === 'gather' && typeof good === 'string'
      ? `Gathering ${good}`
      : task
        ? taskLine(task, r.script!.building, r.script!.site)
        : !r.script
          ? queuedWork(r.queue, buildings)
          : undefined
  if (!o || !WORK.has(o.kind)) return what ?? ABOUT_THEIR_DAY
  if (!what)
    return o.kind === 'breed' ? breedingLine(o.horseIds, horses) : orderDoing(r, undefined, cities)
  // What a smithy makes, a trainee learns and which horses are bred is not a step.
  if (o.kind === 'breed' && task === 'breed') return breedingLine(o.horseIds, horses)
  if (o.kind === 'train' && task === 'train' && o.learning) return orderDoing(r, undefined, cities)
  return o.kind === 'workAt' && task === 'work' && (o.makes || o.mends)
    ? `${what}: ${lower(orderDoing(r, undefined, cities))}`
    : what
}

/**
 * The work a queue goes on to from the step it is at (`CONTEXT.md`: Doing, Realm order): a realm
 * order walks someone far off to the place first, so "Building a storage" or "Working the lumber
 * camp" is their day while they walk. Undefined when no step from there on names work.
 */
function queuedWork(
  queue: unknown,
  buildings: readonly Pick<Building, 'id' | 'kind'>[],
): string | undefined {
  const q = queue as Partial<Queue> | undefined
  if (!q?.items) return undefined
  const steps = queueSteps(q.items)
  const from = steps.findIndex((s) => s.id === q.current)
  for (const { order } of steps.slice(Math.max(from, 0))) {
    if (order.kind !== 'task') continue
    const task = order.task as Task
    const kind =
      task === 'work'
        ? buildings.find((b) => b.id === order.workplaceId)?.kind
        : (order.building as BuildingKind | undefined)
    if (task === 'work' || task === 'build' || task === 'tearDown' || task === 'repair')
      return taskLine(task, kind)
  }
  return undefined
}

/** The orders that are a day's work by themselves, not a step on the way to one. */
const WORK: ReadonlySet<ResidentOrder['kind']> = new Set([
  'workAt',
  'build',
  'tearDown',
  'repair',
  'gather',
  'teach',
  'train',
  'research',
  'breed',
])

/** The Doing line but for the script waiting (`doingLine`). */
function doingOfOrder(
  r: DoingOf,
  {
    scripts = [],
    buildings = [],
    residents = [],
    cities = [],
    horses = [],
    arrives,
    tick,
  }: DoingSeen,
): string {
  if (isDown(r)) return downLine(r, tick)
  if (r.script?.doing) return r.script.doing
  if (r.aboard !== undefined && !r.order) return aboardLine(r, residents)
  if (r.up && !r.order) return UP_ON_THE_WALL
  if (r.carrying && !r.order) return 'Carrying a child'
  // Walked to a workplace and left there: say they are not working it (`CONTEXT.md`: Work here).
  const idleAt = !r.order && !r.script && !r.queue ? workplaceAt(r, buildings) : undefined
  if (idleAt) return `Idle at the ${BUILDING_NAMES[idleAt].toLowerCase()} · not working it`
  const task = r.script && taskOf(r.script, scripts)
  const step = stepLine(r.order, buildings, horses, r.carried)
  if (!task) return step ?? orderDoing(r, arrives, cities)
  if (task === 'gather') return gatherDoing(r, step, arrives, cities)
  const what = taskLine(task, r.script!.building, r.script!.site)
  const o = r.order
  // Building the workplace first, Work's own order is building (`CONTEXT.md`: Working a site).
  const own = task === 'work' && r.script!.site ? 'build' : TASK_ORDER[task]
  // The task's own order says no more than the task does, but where a haul route is, what a
  // trainee learns, which two horses are bred and what a smithy makes.
  if (o && o.kind === own) {
    if (o.kind === 'breed') return breedingLine(o.horseIds, horses)
    if (o.kind === 'haul' || o.kind === 'train') return orderDoing(r, arrives, cities)
    return o.kind === 'workAt' && (o.makes || o.mends)
      ? `${what}: ${lower(orderDoing(r, arrives, cities))}`
      : what
  }
  return `${what}: ${o ? lower(step ?? orderDoing(r, arrives, cities)) : 'waiting'}`
}

/**
 * The Gather task's Doing line (`CONTEXT.md`: Gather): "Gathering wood" at a tile, "Gathering
 * wood: walking to the forest · about 3 min (half a game day)" (the hills for stone) on the way, and
 * the step's own line while storing a load or fetching Food.
 */
function gatherDoing(
  r: DoingOf,
  step: string | undefined,
  arrives: number | undefined,
  cities: readonly Pick<City, 'id' | 'name'>[],
): string {
  const good = r.script?.params?.good
  const what = typeof good === 'string' ? `Gathering ${good}` : 'Gathering'
  const o = r.order
  if (!o) return `${what}: waiting`
  if (o.kind === 'gather') return what
  if (o.kind === 'walkTo') {
    const going = `${r.riding === undefined ? 'walking' : 'riding'} to ${good === 'stone' ? 'the hills' : 'the forest'}`
    if (!o.path) return `${what}: ${going}`
    const left = arrives === undefined ? `${o.path.length} tiles to go` : aboutTime(arrives)
    return `${what}: ${going} · ${left}`
  }
  return `${what}: ${lower(step ?? orderDoing(r, arrives, cities))}`
}

/**
 * A passenger's line (`CONTEXT.md`: Passenger): "Aboard a boat" or "Aboard a ship" on a vessel
 * (whose id the server names after its kind); "Aboard a carriage",
 * and "· heading to 4, 5" while its driver drives it there.
 */
function aboardLine(
  r: Pick<DoingOf, 'aboard'>,
  residents: readonly Pick<Resident, 'order'>[],
): string {
  if (isVesselId(r.aboard)) return r.aboard!.startsWith('ship') ? 'Aboard a ship' : 'Aboard a boat'
  const to = selectedWay({ order: null, aboard: r.aboard }, residents)?.target
  return to ? `Aboard a carriage · heading to ${to.x}, ${to.y}` : 'Aboard a carriage'
}

/** The order a task's default script gives for the task itself; Feed the stable and Explore have none. */
const TASK_ORDER: Record<Task, ResidentOrder['kind'] | undefined> = {
  work: 'workAt',
  build: 'build',
  buildLine: 'build',
  haul: 'haul',
  tearDown: 'tearDown',
  repair: 'repair',
  breed: 'breed',
  feedStable: undefined,
  train: 'train',
  defend: undefined,
  explore: undefined,
  alarm: undefined,
  gather: 'gather',
  research: 'research',
}

/**
 * The task a running script is the default script of: the one the server says it runs without
 * one of the Player's, or the task of the Player's script it runs.
 */
function taskOf(script: SeenScript, scripts: readonly ScriptSummary[]): Task | undefined {
  return script.task ?? scripts.find((s) => s.id === script.scriptId)?.task ?? undefined
}

/**
 * "Working the farm", "Building the farm (to work it)" while Work builds its workplace first
 * (`site`), "Building a house", "Tearing down the mine", "Breeding horses".
 */
function taskLine(task: Task, building: SeenScript['building'], site?: true): string {
  const name = building && BUILDING_NAMES[building]
  if (task === 'work' && site)
    return name ? `Building the ${name} (to work it)` : 'Building (to work it)'
  if (task === 'work') return name ? `Working the ${name}` : 'Working'
  if (task === 'build') return name ? `Building ${article(name)} ${name}` : 'Building'
  if (task === 'buildLine')
    return name ? `Building ${article(name)} ${name} line` : 'Building a line'
  if (task === 'tearDown') return name ? `Tearing down the ${name}` : 'Tearing down'
  if (task === 'repair') return name ? `Repairing the ${name}` : 'Repairing'
  if (task === 'feedStable') return 'Feeding the stable'
  if (task === 'train') return 'Training'
  if (task === 'defend') return 'Defending'
  if (task === 'alarm') return 'On alarm'
  if (task === 'breed') return 'Breeding horses'
  if (task === 'haul') return 'Hauling'
  if (task === 'explore') return 'Exploring'
  if (task === 'gather') return 'Gathering'
  if (task === 'research') return 'Researching'
  return task satisfies never
}

/**
 * What storing, fetching and breeding say beyond the built-in order line: the goods and where,
 * "Carrying iron to the storage", "Fetching 10 wood from the stable", and the two horses, "Breeding
 * Star and Blaze". Undefined for any other order.
 */
function stepLine(
  o: ResidentOrder | null,
  buildings: readonly Pick<Building, 'id' | 'kind'>[],
  horses: readonly Pick<Horse, 'id' | 'name'>[],
  carried?: Partial<Record<Good, number>>,
): string | undefined {
  if (o?.kind === 'store' && o.phase !== 'refilling') {
    return `Carrying ${goodsLine(storing(o.goods, carried, o.ownFood))} to ${placeLine(o.to, buildings)}`
  }
  if (o?.kind === 'fetch')
    return `Fetching ${goodsLine(o.goods)} from ${placeLine(o.from, buildings)}`
  if (o?.kind === 'breed') return breedingLine(o.horseIds, horses)
  return undefined
}

/**
 * "Breeding Star and Blaze", as far as the Player knows the two (`CONTEXT.md`: Breeding, Doing): one
 * they no longer know of is "another horse", and with neither known it is "Breeding horses".
 */
function breedingLine(
  horseIds: readonly string[],
  horses: readonly Pick<Horse, 'id' | 'name'>[],
): string {
  const names = horseIds.flatMap((id) => horses.find((h) => h.id === id)?.name ?? [])
  if (names.length === 0) return 'Breeding horses'
  return `Breeding ${names[0]} and ${names[1] ?? 'another horse'}`
}

/**
 * The goods a store order puts down of what the resident carries (`CONTEXT.md`: Store): Store all
 * names every good, and the line says only those they have, Food only beyond their own food unless
 * the order names its units (#1881). Without what they carry, all it names.
 */
function storing(
  goods: GoodsWanted,
  carried?: Partial<Record<Good, number>>,
  ownFood?: number,
): GoodsWanted {
  if (!carried) return goods
  const puts = ([good, units]: [string, number | null | undefined]) => {
    const has = carried[good as Good] ?? 0
    return units == null ? putAwayUnits(good as Good, has, ownFood) > 0 : has > 0
  }
  return Object.fromEntries(Object.entries(goods).filter(puts)) as GoodsWanted
}

/** "10 wood and iron": units where the order names them. */
function goodsLine(goods: GoodsWanted): string {
  const parts = Object.entries(goods).map(([good, units]) => {
    const name = goodLabel(good as keyof typeof GOOD_LABELS).toLowerCase()
    return units == null ? name : `${units} ${name}`
  })
  if (parts.length === 0) return 'goods'
  return parts.length === 1 ? parts[0]! : `${parts.slice(0, -1).join(', ')} and ${parts.at(-1)}`
}

/** "the storage", "the stable", "the carriage", "the boat". */
function placeLine(place: GoodsPlace, buildings: readonly Pick<Building, 'id' | 'kind'>[]): string {
  if (place.kind === 'carriage') return 'the carriage'
  if (place.kind === 'vessel') return 'the boat'
  const kind = buildings.find((b) => b.id === place.storageId)?.kind
  return `the ${kind ? BUILDING_NAMES[kind] : 'storage'}`
}

/**
 * What a resident goes on with once their defence script ends (`CONTEXT.md`: Defence script), for
 * the small line under their Doing line: "Then: working the farm". Undefined while none runs.
 */
export function interruptedLine(
  r: Parameters<typeof drivesOn>[0],
  seen: Parameters<typeof doingLine>[1],
): string | undefined {
  const kept = r.interrupted
  if (!kept || drivesOn(r)) return undefined
  const line = doingLine(
    { order: kept.order, ...(kept.script ? { script: kept.script } : {}) },
    seen,
  )
  return `Then: ${lower(line)}`
}

const article = (name: string) => (/^[aeiou]/.test(name) ? 'an' : 'a')
const lower = (line: string) => line.charAt(0).toLowerCase() + line.slice(1)

/**
 * About how many ticks until each resident arrives where they walk, ride or drive
 * (`arrivalTicks`, `CONTEXT.md`: Doing, Estimates), asked of the rules module's mirror once per
 * way, with the ground of the way's tiles as the Player knows it: a road wherever one is built,
 * and Plains where the terrain is unexplored or not loaded yet, as the server guesses too. `way`,
 * when given, is an order to estimate in place of the resident's own (the route preview).
 * Undefined until the mirror has a world, and for a resident not in sight.
 */
export function arrivalOf(
  world: { size: number; buildings: Building[] },
  terrainAt: ((x: number, y: number) => number | undefined) | undefined,
): (r: Pick<Resident, 'id' | 'order'>, way?: ResidentOrder) => number | undefined {
  const roads = roadTiles(world, world.size)
  const ground = (x: number, y: number): Terrain => {
    if (roads.has(tileIndex(world.size, x, y))) return Terrain.Road
    const t = terrainAt?.(x, y)
    return t === undefined || t === UNEXPLORED ? Terrain.Plains : (t as Terrain)
  }
  return (r, way) => {
    const mirror = worldMirror()
    const o = way ?? r.order
    const path = o && 'path' in o ? o.path : undefined
    if (!mirror || !path) return undefined
    return mirror.arrivalTicks(
      r.id,
      way,
      Uint8Array.from(path, ([x, y]) => ground(x, y)),
    )
  }
}

/**
 * The kind of workplace (or site of one) someone stands at, if any (`CONTEXT.md`: Work here):
 * standing there Idle, they are not working it, which a plain walk there leaves them.
 */
function workplaceAt(
  r: { x?: number; y?: number },
  buildings: readonly (Pick<Building, 'kind'> & Partial<Pick<Building, 'x' | 'y'>>)[],
): Building['kind'] | undefined {
  if (r.x === undefined || r.y === undefined) return undefined
  const [x, y] = [Math.floor(r.x), Math.floor(r.y)]
  return buildings.find(
    (b) =>
      b.kind !== 'road' &&
      MAX_WORKERS[b.kind] !== undefined &&
      b.x !== undefined &&
      b.y !== undefined &&
      covers({ kind: b.kind, x: b.x, y: b.y }, x, y),
  )?.kind
}
