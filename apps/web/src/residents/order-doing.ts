import { type City, type ResidentOrder, LINE_BUILDING, type Resident } from '@csp/shared-types'
import { GOOD_LABELS } from '../ui/goods-grid.js'
import { BUILDING_NAMES } from '../map/palette.js'
import { subjectLabel, pct } from './resident-labels.js'
import { aboutTime } from './estimates.js'

/** What `ORDER_DOING`'s texts read besides the order: how far the way is, how they go, the cities. */
interface DoingContext {
  /** What is left of a way: about how long, or tiles to go without an estimate. */
  left: (path: readonly unknown[]) => string
  /** About how long until they arrive, without the tiles to go: none without an estimate. */
  about: string | undefined
  /** "Walking", or "Riding" on a horse (`CONTEXT.md`: Riding). */
  walking: string
  cities: readonly Pick<City, 'id' | 'name'>[]
}

/** An order of one kind. */
type OrderOf<K extends ResidentOrder['kind']> = Extract<ResidentOrder, { kind: K }>

/**
 * What each kind of order has a resident doing (T121.8): one entry per kind of `ResidentOrder`,
 * so a new kind fails typecheck until it says.
 */
const ORDER_DOING: { [K in ResidentOrder['kind']]: (o: OrderOf<K>, c: DoingContext) => string } = {
  relocate: (o, { left, cities }) => {
    const city = cities.find((c) => c.id === o.cityId)?.name ?? 'another city'
    return o.path ? `Relocating to ${city} · ${left(o.path)}` : `Relocating to ${city}`
  },
  walkTo: (o, { left, walking }) => {
    if (!o.path) return `Finding a way to ${o.target.x}, ${o.target.y}`
    return `${walking} to ${o.target.x}, ${o.target.y} · ${left(o.path)}`
  },
  drive: (o, { left }) => {
    if (!o.path) return `Finding a way for the carriage to ${o.target.x}, ${o.target.y}`
    return `Driving to ${o.target.x}, ${o.target.y} · ${left(o.path)}`
  },
  row: (o, { left }) => {
    // `CONTEXT.md`: Rowing.
    if (!o.path) return `Finding a way over the water to ${o.target.x}, ${o.target.y}`
    return `Rowing to ${o.target.x}, ${o.target.y} · ${left(o.path)}`
  },
  crew: (o, { left, walking }) => {
    // `CONTEXT.md`: Siege machine.
    if (!o.path) return 'Finding a way to the ram to crew it'
    return `${walking} to the ram to crew it · ${left(o.path)}`
  },
  // `CONTEXT.md`: Ram: its crew under its roof.
  ram: () => 'Ramming with the crew',
  // `CONTEXT.md`: Catapult.
  throw: () => 'Throwing Stone with the crew',
  // `CONTEXT.md`: Rallying the crew.
  rally: () => 'Rallying the crew',
  push: (o, { left }) => {
    if (!o.path) return `Finding a way for the ram to ${o.target.x}, ${o.target.y}`
    return `Pushing the ram to ${o.target.x}, ${o.target.y} · ${left(o.path)}`
  },
  sail: (o, { left }) => {
    // `CONTEXT.md`: Sailing.
    if (!o.path) return `Finding a way over the Sea to ${o.target.x}, ${o.target.y}`
    return `Sailing to ${o.target.x}, ${o.target.y} · ${left(o.path)}`
  },
  haul: (o, { left }) => {
    const what = o.goods.map((g) => GOOD_LABELS[g].toLowerCase()).join(', ')
    const { x, y } = o[o.stop]
    if (o.phase === 'loading') {
      return o.stop === 'from' ? `Loading ${what} at ${x}, ${y}` : `Unloading ${what} at ${x}, ${y}`
    }
    const back = o.returnGoods.map((g) => GOOD_LABELS[g].toLowerCase()).join(', ')
    const leg =
      o.stop === 'to' ? `Hauling ${what} to` : back ? `Hauling ${back} back to` : 'Driving back to'
    return o.path ? `${leg} ${x}, ${y} · ${left(o.path)}` : `${leg} ${x}, ${y}`
  },
  haulByWater: (o, { left }) => {
    // `CONTEXT.md`: Haul route by water.
    const what = o.goods.map((g) => GOOD_LABELS[g].toLowerCase()).join(', ')
    const { x, y } = o[o.stop]
    if (o.phase === 'loading') {
      return o.stop === 'from' ? `Loading ${what} at ${x}, ${y}` : `Unloading ${what} at ${x}, ${y}`
    }
    const back = o.returnGoods.map((g) => GOOD_LABELS[g].toLowerCase()).join(', ')
    // A ship's captain sails it (`CONTEXT.md`: Sailing); the server names its id after its kind.
    const doing = o.vesselId.startsWith('ship') ? 'Sailing' : 'Rowing'
    const leg =
      o.stop === 'to'
        ? `${doing} ${what} to`
        : back
          ? `${doing} ${back} back to`
          : `${doing} back to`
    return o.path ? `${leg} ${x}, ${y} · ${left(o.path)}` : `${leg} ${x}, ${y}`
  },
  pickUp: () => 'Picking up goods',
  drop: () => 'Putting down goods',
  feed: () => 'Feeding',
  equip: (o) =>
    o.good ? `Putting on ${GOOD_LABELS[o.good].toLowerCase()}` : `Taking off their ${o.slot}`,
  store: (o) => (o.phase === 'refilling' ? 'Taking food along' : 'Storing goods'),
  fetch: () => 'Fetching goods',
  tearDown: () => 'Tearing down',
  repair: () => 'Repairing',
  gather: (o) => `Gathering ${GOOD_LABELS[o.good].toLowerCase()}`,
  breed: () => 'Breeding horses',
  build: (o) => {
    const what = BUILDING_NAMES[o.building].toLowerCase()
    return o.siteId === null ? `Laying out a ${what}` : `Building a ${what}`
  },
  workAt: (o) => {
    if (o.mends) return 'Mending worn gear'
    return o.makes ? `Making ${GOOD_LABELS[o.makes].toLowerCase()}` : 'Working'
  },
  teach: (o) => `Teaching ${subjectLabel(o.subject)}`,
  train: (o) => (o.learning ? `Training ${subjectLabel(o.learning)}` : 'Waiting to train'),
  research: () => 'Researching at an Academy',
  pay: () => 'Paying for mercenaries',
  buyCity: () => 'Buying a city',
  buyOff: () => 'Buying off a directive',
  payDebt: () => 'Paying the debt',
  acceptOffer: () => 'Accepting an offer',
  trade: (o) => (o.side === 'buy' ? 'Buying at a warehouse' : 'Selling at a warehouse'),
  swap: (o) => `Swapping for ${GOOD_LABELS[o.want].toLowerCase()}`,
  buyHorse: () => 'Buying a horse',
  sellHorse: () => 'Selling a horse',
  // A Trade Org transfer (`CONTEXT.md`: Transfer), named for the city it goes to when known.
  handIn: (o, { cities }) => {
    const city = cities.find((c) => c.id === o.toCityId)?.name
    return city ? `Handing in a transfer to ${city}` : 'Handing in a transfer'
  },
  attack: (o, { about }) =>
    o.path
      ? about
        ? `Going after their target · ${about}`
        : 'Going after their target'
      : 'Fighting',
  climb: (o) => `Climbing a wall · ${pct(o.progress)}`,
  roadLine: (o, c) => lineDoing(o, c),
  wallLine: (o, c) => lineDoing(o, c),
}

/** A road or wall order along its line. */
function lineDoing(o: OrderOf<'roadLine' | 'wallLine'>, { walking, about }: DoingContext): string {
  const [x, y] = o.tiles[0]!
  const what = LINE_BUILDING[o.kind]
  const left = `${o.tiles.length} ${what} tile${o.tiles.length === 1 ? '' : 's'} to go`
  return o.phase === 'walking'
    ? `${walking} to lay ${what} at ${x}, ${y} · ${about ? `${about} · ` : ''}${left}`
    : `Building ${what} at ${x}, ${y} · ${left}`
}

/**
 * What a resident's built-in order has them doing (`ORDER_DOING`). A rider rides where others walk
 * (`CONTEXT.md`: Riding): "Riding to 4, 5 · about 3 min (half a game day)", or tiles to go without an
 * estimate (`arrivalTicks`). A relocating resident names their new city from `cities`
 * (`CONTEXT.md`: Relocate).
 */
export function orderDoing(
  r: Pick<Resident, 'order' | 'riding'>,
  arrives?: number,
  cities: readonly Pick<City, 'id' | 'name'>[] = [],
): string {
  const o = r.order
  if (!o) return 'Idle'
  const left = (path: readonly unknown[]) =>
    arrives === undefined ? `${path.length} tiles to go` : aboutTime(arrives)
  const walking = r.riding === undefined ? 'Walking' : 'Riding'
  const doing = ORDER_DOING[o.kind] as (o: ResidentOrder, c: DoingContext) => string
  const about = arrives === undefined ? undefined : aboutTime(arrives)
  return doing(o, { left, about, walking, cities })
}
