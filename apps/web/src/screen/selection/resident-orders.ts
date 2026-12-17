// The orders a resident's card offers, and why the Leader and heir rows can't run now (part of
// `selection-view.ts`).

import { CHILD_GOODS, RECIPES, WORKPLACE_SKILL } from '../../world/narrowed.js'
import { BUILDABLE, MAX_WORKERS } from '../../building/building.js'
import { NODE_GOOD, CARRYING_A_CHILD, NO_CHILD_FEEDS, NO_FOOD_TO_FEED } from '@csp/shared-types'
import { goodsIn } from '../../ui/goods-grid.js'
import type { Building, Carriage, KnownNode, Pile, Stock, Diplomacy, Good } from '@csp/shared-types'
import { BUILDING_NAMES } from '../../map/palette.js'
import { handOverProblem, heirProblem, type Serving } from '../../world/world-rules.js'
import type { Picking } from '../../residents/Residents.js'
import { ACTION_KEYS, type ActionId, type CardAction } from './actions.js'

/** What a resident's card needs to know about them and their tile. */
export interface ResidentHere {
  /** A child can't build, work, drive or pair, and handles only Food (`CONTEXT.md`: Child). */
  adult: boolean
  /** They have an order or run a script, so there is something to stop. */
  busy: boolean
  /** They belong to a city, so they can pair. */
  inCity: boolean
  carriage?: Carriage
  /** The horse hitched to that carriage is Down (`CONTEXT.md`: Down), so it can't be driven. */
  carriageHorseDown?: boolean
  /** That carriage is another organization's: not theirs to drive or haul with. */
  carriageTheirs?: boolean
  /**
   * Another organization's carriage on their tile, to drive off, and why it can't be taken now, if
   * so (`CONTEXT.md`: Stealing a carriage or horse).
   */
  driveOff?: { problem: string | undefined }
  /**
   * Another organization's boat (or nobody's) beside them, to row off, and why it can't be taken
   * now, if so (`CONTEXT.md`: Stealing a carriage or horse, its vessel part).
   */
  rowOff?: { problem: string | undefined }
  /**
   * Their realm's carriage on their tile with no horse of the realm's to pull it, and another
   * organization's free horse there to steal for it, and why they can't now, if so (`CONTEXT.md`:
   * Stealing a carriage or horse).
   */
  hitchOff?: { problem: string | undefined }
  /**
   * Another organization's free horse on their tile, to mount, and why it can't be taken now, if
   * so (`CONTEXT.md`: Stealing a carriage or horse).
   */
  stealHorse?: { problem: string | undefined }
  pile?: Pile
  storage?: Building
  /** The building or construction site on their tile, not a road. */
  building?: Building
  road?: Building
  /** The carriage site on their tile (`CONTEXT.md`: Carriage). */
  carriageSite?: Building
  node?: KnownNode
  /** Residents of other realms, or of none, in sight. */
  othersInSight: number
  /** Walls and gates of other realms' cities, or of none, in sight. */
  wallsInSight: number
  /** What the map is waiting for a tile for. */
  picking: Picking
  /**
   * For one of the Player's own residents who isn't their Leader: why the Leader can't hand the
   * realm over to them now (`CONTEXT.md`: Leader handover), undefined when they can. Absent for
   * the Leader and for anyone else's resident, who get no Leader and heir row. `heir` says
   * whether they are the realm's heir, and why they can't be named it now (`CONTEXT.md`: Heir).
   */
  makeLeader?: {
    problem: string | undefined
    heir?: { problem: string | undefined; named: boolean }
  }
  /**
   * For one of the Player's own residents: why they can't fetch from the realm's storages now,
   * undefined when they can (`CONTEXT.md`: Fetch, Errand). Absent for anyone else's resident.
   */
  fetch?: { problem: string | undefined }
  /** One of the Player's own residents, whom they can rename (`CONTEXT.md`: Renaming a resident). */
  renamable?: boolean
  /**
   * For the Player's own Leader: why they can't rally the crew where they stand now, undefined when
   * they can (`CONTEXT.md`: Rallying the crew). Absent for anyone else, who gets no such row.
   */
  rally?: { problem: string | undefined }
  /**
   * For one of the Player's own residents: why they can't be told to relocate at all
   * (`relocateActionProblem`), undefined when they can. Absent for anyone else's resident, who
   * gets no Relocate row (`CONTEXT.md`: Relocate).
   */
  relocate?: { problem: string | undefined }
  /** They ride a horse, and can dismount (`CONTEXT.md`: Riding). */
  riding?: boolean
  /** They are aboard a carriage, and can get off (`CONTEXT.md`: Passenger). */
  aboard?: boolean
  /** They drive a carriage, so they can't board one (`CONTEXT.md`: Passenger). */
  driving?: boolean
  /** A carriage of their realm on their tile, to board (`CONTEXT.md`: Passenger). */
  carriageToBoard?: boolean
  /** A boat of their realm beside them with room, to board (`CONTEXT.md`: Beside a vessel). */
  boatToBoard?: boolean
  /**
   * The vessel to board is a ship docked at their haven: Board opens a choice, as crew or as a
   * passenger (`CONTEXT.md`: Crew).
   */
  shipToBoard?: boolean
  /**
   * A boat of their realm they are aboard or beside, to row, with why they can't take its oars
   * now, if so (`CONTEXT.md`: Rowing).
   */
  boatToRow?: { problem?: string; ship?: boolean }
  /** A carriage of their realm on their tile with a horse hitched, to unhitch (`CONTEXT.md`: Hitched horse). */
  carriageToUnhitch?: boolean
  /** A carriage of their realm on their tile and a horse to hitch to it (`hitchChoice`). */
  horseToHitch?: boolean
  /** A horse of their realm on their tile that pulls no carriage and nobody rides, to mount. */
  horseToRide?: boolean
  /** They carry a child (`CONTEXT.md`: Carrying), so they can't work, build, tear down, haul or pair. */
  carrying?: boolean
  /** They carry goods, so there is something to drop or store. */
  carries?: boolean
  /** What anyone Down on their tile carries, which they can take (`CONTEXT.md`: Down). */
  downCarrying?: Stock[]
  /** They are Down (`CONTEXT.md`: Down) and take no orders. */
  down?: boolean
  /**
   * Others in sight on or next to their tile whom they could Feed: anyone Down, any horse that isn't
   * full (`CONTEXT.md`: Reviving, Feeding a horse).
   */
  toFeedNear?: number
  /** They have Food in their hands, to Feed with. */
  carriesFood?: boolean
}

/**
 * Whether a building can be worked: a finished workplace with something to make (`CONTEXT.md`:
 * Workplace), on its node for a node's workplace.
 */
function isWorkable(building: Building | undefined, node: KnownNode | undefined): boolean {
  if (!building || building.site || MAX_WORKERS[building.kind] === undefined) return false
  if (!WORKPLACE_SKILL[building.kind]) return false
  const good = building.kind === 'farm' ? 'food' : node && NODE_GOOD[node.kind]
  return !!good || (RECIPES[building.kind] ?? []).length > 0
}

/**
 * The actions a resident's card offers, in the order it shows them. Orders they can't take right
 * now are left out (ADR 0012): a child's work, building and pairing (`CONTEXT.md`: Child), the
 * work, building, hauling and pairing of someone carrying a child (`CONTEXT.md`: Carrying), and
 * Goods with nothing carried and nothing on their tile to pick up (for a child: no Food).
 */
export function residentActions(h: ResidentHere): CardAction[] {
  return residentOrders(h).actions
}

/** Why a carriage whose horse is Down can't be driven (`CONTEXT.md`: Down). */
export const HORSE_DOWN_NO_DRIVE = 'its horse is Down'

/** Why a haul route by water can't start aboard (`CONTEXT.md`: Haul route by water). */
export const HAUL_STARTS_ASHORE = 'the route starts on the shore beside the boat: get off first'

/** The action that steals a carriage, which says so (`CONTEXT.md`: Stealing a carriage or horse). */
export const DRIVE_OFF_LABEL = 'Drive off (theft)'

/** The action that steals a boat by rowing it off, which says so (its vessel part). */
const ROW_OFF_LABEL = 'Row off (theft)'

/** The action that steals a horse by driving off with it hitched, which says so. */
export const HITCH_OFF_LABEL = 'Drive with their horse (theft)'

/** The action that steals a horse by mounting it, which says so. */
export const STEAL_HORSE_LABEL = 'Mount their horse (theft)'

/**
 * The carriages of the alliance army a realm commands as its leader (`CONTEXT.md`: Alliance army):
 * another realm's, but no theft to drive.
 */
export function commandedCarriages(
  alliance: { leaderId: string; army: readonly { is: string; id: string }[] } | null | undefined,
  realmId: string | undefined,
): ReadonlySet<string> {
  if (!alliance || alliance.leaderId !== realmId) return new Set()
  return new Set(alliance.army.filter((p) => p.is === 'carriage').map((p) => p.id))
}

/**
 * Whether a carriage is another organization's as the Player sees it (`stealsCarriage`): driving
 * it off would be theft. `commanded` is `commandedCarriages`.
 */
export function strangersCarriage(
  k: { id: string; realmId: string | null },
  realmId: string | undefined,
  commanded: ReadonlySet<string> = new Set(),
): boolean {
  return k.realmId !== realmId && !commanded.has(k.id)
}

/** Why a resident can't fetch: no storage of the realm in sight holds what they may carry. */
export const NO_STORAGE_TO_FETCH = 'no storage of yours in sight holds what they can carry'

/** Why a Down resident's card offers no orders (`CONTEXT.md`: Down). */
export const DOWN_NO_ORDERS = 'Down: takes no orders'

/**
 * The actions a resident's card offers (`residentActions`), and why each order left out can't be
 * given now: the reason its row shows greyed while the card stays open (ADR 0019). Someone Down
 * gets none (`CONTEXT.md`: Down).
 */
export function residentOrders(h: ResidentHere): {
  actions: CardAction[]
  missing: Partial<Record<ActionId, string>>
} {
  const orders = ordersOffered(h)
  if (!h.down) return orders
  const ids = [...orders.actions.map((a) => a.id), ...(Object.keys(orders.missing) as ActionId[])]
  return { actions: [], missing: Object.fromEntries(ids.map((id) => [id, DOWN_NO_ORDERS])) }
}

/** The orders a resident's card offers while they aren't Down (`residentOrders`). */
function ordersOffered(h: ResidentHere): {
  actions: CardAction[]
  missing: Partial<Record<ActionId, string>>
} {
  const row = (id: ActionId, label: string, more: Partial<CardAction> = {}): CardAction => ({
    id,
    label,
    key: ACTION_KEYS[id],
    ...more,
  })
  const picks = (mode: ResidentHere['picking'], label: string) =>
    h.picking === mode ? { label: 'Pick a tile…', active: true as const } : { label }
  // A Build line's two ends, its start first (`CONTEXT.md`: Build line).
  const picksLine = (start: Picking, end: Picking, label: string) =>
    h.picking === start || h.picking === end
      ? { label: h.picking === start ? 'Pick the start…' : 'Pick the end…', active: true as const }
      : { label }
  // Working, building, tearing down, hauling and pairing (`CONTEXT.md`: Child, Carrying).
  const works = h.adult && !h.carrying
  const unfit = (doing: string) => (!h.adult ? `children can’t ${doing}` : CARRYING_A_CHILD)
  const actions: CardAction[] = []
  const missing: Partial<Record<ActionId, string>> = {}
  const add = (a: CardAction) => actions.push(a)
  const miss = (id: ActionId, why: string) => (missing[id] ??= why)
  add(row('walk', '', picks('walk', 'Walk to')))
  if (h.busy) add(row('stop', 'Stop'))
  else miss('stop', 'nothing to stop')
  // Children and homeless residents too (`CONTEXT.md`: Relocate).
  if (h.relocate) {
    const { problem } = h.relocate
    const refused = problem ? { disabled: true as const, reason: problem } : {}
    add(row('relocate', 'Relocate…', { opens: true, ...refused }))
  }
  if (h.riding) add(row('ride', 'Dismount'))
  else if (h.horseToRide) add(row('ride', 'Mount horse'))
  else miss('ride', 'no free horse here')
  // Children ride along too; a rider gets off their horse first, and the driver stays the driver
  // (`CONTEXT.md`: Passenger).
  if (h.aboard) add(row('board', 'Get off'))
  else if (h.carriageToBoard) {
    const reason = h.driving ? 'the driver can’t board' : h.riding ? 'dismount first to board' : ''
    const refused = reason ? { disabled: true as const, reason } : {}
    add(row('board', 'Board carriage', refused))
  } else if (h.boatToBoard) {
    // From beside it, onto its water tile; no horse goes aboard (`CONTEXT.md`: Beside a vessel).
    const reason = h.driving
      ? 'the driver can’t board'
      : h.riding
        ? 'no horse goes aboard: dismount first'
        : ''
    const refused = reason ? { disabled: true as const, reason } : {}
    if (h.shipToBoard) add(row('board', 'Board ship…', { ...refused, opens: true }))
    else add(row('board', 'Board boat', refused))
  } else miss('board', 'no carriage or boat of yours here')
  if (h.adult && h.carriageToUnhitch) add(row('unhitch', 'Unhitch horse'))
  else miss('unhitch', h.adult ? 'no hitched horse here' : 'children can’t unhitch')
  if (h.adult && h.horseToHitch) add(row('hitch', 'Hitch horse…', { opens: true }))
  else miss('hitch', h.adult ? 'no carriage and free horse here' : 'children can’t hitch')
  const drivable = h.carriage && !h.carriageTheirs
  if (drivable && h.adult) {
    // A rider doesn't drive (`CONTEXT.md`: Riding), and a Down horse pulls nothing (Down).
    const refused = (reason: string) => ({ disabled: true as const, reason })
    const unable = h.riding
      ? refused('dismount first to drive')
      : h.carriageHorseDown
        ? refused(HORSE_DOWN_NO_DRIVE)
        : {}
    add(row('drive', '', { ...picks('drive', 'Drive carriage to'), ...unable }))
    if (h.carriageHorseDown) miss('haul', HORSE_DOWN_NO_DRIVE)
    else if (!h.carrying) {
      const label = h.picking === 'haul' ? 'Pick the other stop…' : 'Haul route…'
      add(row('haul', label, { opens: true }))
    } else miss('haul', CARRYING_A_CHILD)
  } else {
    const why = h.carriageTheirs
      ? 'no carriage of yours here'
      : h.carriage
        ? 'children can’t drive'
        : 'no carriage here'
    miss('drive', why)
    // A boat of theirs beside them hauls instead (`CONTEXT.md`: Haul route by water).
    if (!h.boatToRow || !h.adult) miss('haul', why)
  }
  // Rowing a boat of theirs they are aboard or beside (`CONTEXT.md`: Rowing); a carriage to drive
  // on the same tile keeps the key.
  if (h.boatToRow && !(drivable && h.adult)) {
    const reason = !h.adult
      ? 'children can’t row'
      : h.riding
        ? 'no horse goes aboard: dismount first'
        : h.driving
          ? 'the driver can’t row'
          : h.boatToRow.problem
    // A ship is sailed by one of its crew aboard (`CONTEXT.md`: Sailing); ashore on its haven
    // they take it on a haul route instead.
    if (h.boatToRow.ship && !h.aboard) miss('row', 'board the ship as crew to sail it')
    else {
      add(
        row('row', '', {
          ...picks('row', h.boatToRow.ship ? 'Sail ship to' : 'Row boat to'),
          ...(reason ? { disabled: true as const, reason } : {}),
        }),
      )
    }
    // A haul route by water starts on the shore beside the boat, the first stop
    // (`CONTEXT.md`: Haul route by water).
    if (h.adult && !reason && !h.aboard && !h.carrying) {
      const label = h.picking === 'haul' ? 'Pick the other stop…' : 'Haul route…'
      add(row('haul', label, { opens: true }))
    } else if (h.adult) {
      miss('haul', h.carrying ? CARRYING_A_CHILD : h.aboard ? HAUL_STARTS_ASHORE : (reason ?? ''))
    }
  } else miss('row', 'no boat or ship of yours here')
  // Only ever on its own row, saying what it is (`CONTEXT.md`: Stealing a carriage or horse).
  if (h.driveOff) {
    const { problem } = h.driveOff
    add(
      row('driveOff', '', {
        ...picks('driveOff', DRIVE_OFF_LABEL),
        ...(problem ? { disabled: true as const, reason: problem } : {}),
      }),
    )
  } else miss('driveOff', 'no carriage of another realm here')
  // A boat likewise, from beside it (`CONTEXT.md`: Stealing a carriage or horse, its vessel part).
  if (h.rowOff) {
    const { problem } = h.rowOff
    add(
      row('rowOff', '', {
        ...picks('rowOff', ROW_OFF_LABEL),
        ...(problem ? { disabled: true as const, reason: problem } : {}),
      }),
    )
  } else miss('rowOff', 'no boat of another realm beside them')
  if (h.hitchOff) {
    const { problem } = h.hitchOff
    add(
      row('hitchOff', '', {
        ...picks('hitchOff', HITCH_OFF_LABEL),
        ...(problem ? { disabled: true as const, reason: problem } : {}),
      }),
    )
  } else miss('hitchOff', 'no horse of another realm to hitch here')
  if (h.stealHorse) {
    const { problem } = h.stealHorse
    add(
      row(
        'stealHorse',
        STEAL_HORSE_LABEL,
        problem ? { disabled: true as const, reason: problem } : {},
      ),
    )
  } else miss('stealHorse', 'no free horse of another realm here')
  // Into the unknown and back for Food (`CONTEXT.md`: Explore).
  if (h.adult) add(row('explore', 'Explore'))
  else miss('explore', 'children can’t explore')
  // Wood, Food or Stone by hand from the land around (`CONTEXT.md`: Gather).
  if (works) add(row('gather', 'Gather…', { opens: true }))
  else miss('gather', h.adult ? CARRYING_A_CHILD : 'children can’t gather')
  if (works && isWorkable(h.building, h.node)) {
    add(
      row('work', `Work at the ${BUILDING_NAMES[h.building!.kind].toLowerCase()}…`, {
        opens: true,
      }),
    )
  } else miss('work', works ? 'not on a workplace' : unfit('work'))
  const stable = h.building?.kind === 'stable' && !h.building.site
  // A finished stable: keep Food in it for its horses (`CONTEXT.md`: Feeding the stable).
  if (h.adult && stable) add(row('feedStable', 'Feed the stable'))
  else miss('feedStable', h.adult ? 'not in a stable' : 'children can’t work')
  // A finished training ground: teach a subject there, or train (`CONTEXT.md`: Teacher, Trainee).
  if (h.adult && h.building?.kind === 'trainingGround' && !h.building.site) {
    add(row('teach', 'Teach…', { opens: true }))
    add(row('train', 'Train'))
  } else {
    miss('teach', h.adult ? 'not on a training ground' : 'children can’t teach')
    miss('train', h.adult ? 'not on a training ground' : 'children can’t train')
  }
  if (works) {
    const site = h.building?.site
      ? h.building
      : (h.carriageSite ?? (h.road?.site ? h.road : undefined))
    add(
      row('build', site ? `Help build the ${BUILDING_NAMES[site.kind].toLowerCase()}…` : 'Build…', {
        opens: true,
      }),
    )
    add(row('roadTo', '', picksLine('roadFrom', 'roadTo', 'Build line: road')))
    add(row('wallTo', '', picksLine('wallFrom', 'wallTo', 'Build line: wall')))
    const torn = [h.building, h.carriageSite, h.road].filter((b) => b && BUILDABLE.includes(b.kind))
    if (torn.length > 0) add(row('tearDown', 'Tear down…', { opens: true }))
    else miss('tearDown', 'nothing to tear down here')
    if (stable) add(row('breed', 'Breed horses…', { opens: true }))
    else miss('breed', 'not in a stable')
  } else {
    for (const id of ['build', 'roadTo', 'wallTo', 'tearDown'] as const) miss(id, unfit('build'))
    miss('breed', unfit('breed horses'))
  }
  if (h.carries || goodsOnTile(h, h.adult ? undefined : CHILD_GOODS)) {
    add(row('goods', 'Goods…', { opens: true }))
  } else miss('goods', 'nothing carried or here to pick up')
  // From a storage of the realm, as an errand (`CONTEXT.md`: Errand).
  if (h.fetch) {
    const { problem } = h.fetch
    add(
      row('fetch', 'Fetch…', {
        opens: true,
        ...(problem ? { disabled: true, reason: problem } : {}),
      }),
    )
  } else miss('fetch', 'not your resident')
  // Anyone Down or a horse that isn't full nearby, of any realm (`CONTEXT.md`: Reviving, Feeding a horse).
  if (h.toFeedNear) {
    const reason = !h.adult ? NO_CHILD_FEEDS : !h.carriesFood ? NO_FOOD_TO_FEED : undefined
    add(row('feed', 'Feed…', { opens: true, ...(reason ? { disabled: true, reason } : {}) }))
  } else miss('feed', 'nobody to feed nearby')
  if (works && h.inCity) add(row('pair', 'Pair…', { opens: true }))
  else miss('pair', works ? 'homeless' : unfit('pair'))
  if (h.othersInSight > 0) add(row('attack', 'Attack…', { opens: true }))
  else miss('attack', 'nobody in sight to attack')
  if (h.wallsInSight > 0) add(row('walls', 'Break or climb a wall…', { opens: true }))
  else miss('walls', 'no wall in sight')
  add(row('script', 'Run script…', { opens: true }))
  if (h.makeLeader) {
    // One row for both: making them Leader and naming them heir (`CONTEXT.md`: Heir). It is off
    // only when neither can be done and there is no heir to clear.
    const { problem, heir } = h.makeLeader
    const off = problem && (!heir || (heir.problem && !heir.named))
    add(
      row('makeLeader', 'Leader and heir…', {
        opens: true,
        ...(off ? { disabled: true as const, reason: problem } : {}),
      }),
    )
  } else if (h.renamable) miss('makeLeader', 'already your Leader')
  if (h.renamable) add(row('rename', 'Rename…', { opens: true }))
  // The Leader's own order, by hand only (`CONTEXT.md`: Rallying the crew, ADR 0042).
  if (h.rally) {
    const { problem } = h.rally
    add(row('rally', 'Rally the crew', problem ? { disabled: true, reason: problem } : {}))
  } else if (h.renamable) miss('rally', 'only your Leader rallies the crew')
  return { actions, missing }
}

/**
 * Every row of a resident's card in one fixed order (play test, 2026-12-12): the same on every
 * card, so a button is always where it was. An order they can't take now is greyed with why
 * (`residentOrders`' `missing`) rather than left out. Only the thefts come and go, at the end,
 * with what stands beside them (`CONTEXT.md`: Stealing a carriage or horse).
 */
const RESIDENT_ROWS: readonly ActionId[] = [
  'walk',
  'stop',
  'relocate',
  'ride',
  'board',
  'unhitch',
  'hitch',
  'drive',
  'row',
  'haul',
  'explore',
  'work',
  'build',
  'pair',
  'gather',
  'roadTo',
  'wallTo',
  'tearDown',
  'feedStable',
  'teach',
  'train',
  'breed',
  'rally',
  'goods',
  'fetch',
  'feed',
  'script',
  'attack',
  'walls',
  'makeLeader',
  'rename',
  'driveOff',
  'rowOff',
  'hitchOff',
  'stealHorse',
]

const THEFTS: readonly ActionId[] = ['driveOff', 'rowOff', 'hitchOff', 'stealHorse']

/** What a greyed row says when the order it stands for isn't offered now. */
const GREYED_LABELS: Partial<Record<ActionId, string>> = {
  walk: 'Walk to',
  stop: 'Stop',
  relocate: 'Relocate…',
  ride: 'Mount horse',
  board: 'Board',
  unhitch: 'Unhitch horse',
  hitch: 'Hitch horse…',
  drive: 'Drive carriage to',
  row: 'Row boat to',
  haul: 'Haul route…',
  explore: 'Explore',
  work: 'Work…',
  build: 'Build…',
  pair: 'Pair…',
  gather: 'Gather…',
  roadTo: 'Build line: road',
  wallTo: 'Build line: wall',
  tearDown: 'Tear down…',
  feedStable: 'Feed the stable',
  teach: 'Teach…',
  train: 'Train',
  breed: 'Breed horses…',
  rally: 'Rally the crew',
  goods: 'Goods…',
  fetch: 'Fetch…',
  feed: 'Feed…',
  script: 'Run script…',
  attack: 'Attack…',
  walls: 'Break or climb a wall…',
  makeLeader: 'Leader and heir…',
  rename: 'Rename…',
}

/**
 * A resident card's rows (`RESIDENT_ROWS`): what `residentOrders` offers, and each order it
 * leaves out greyed with why, all in the one fixed order.
 */
export function residentRows(h: ResidentHere): {
  rows: CardAction[]
  actions: CardAction[]
  missing: Partial<Record<ActionId, string>>
} {
  const { actions, missing } = residentOrders(h)
  const rows: CardAction[] = []
  for (const id of RESIDENT_ROWS) {
    const offered = actions.find((a) => a.id === id)
    if (offered) rows.push(offered)
    else if (missing[id] !== undefined && !THEFTS.includes(id)) {
      const label = GREYED_LABELS[id] ?? id
      rows.push({ id, label, key: ACTION_KEYS[id], disabled: true, reason: missing[id] })
    }
  }
  for (const a of actions) if (!rows.includes(a)) rows.push(a)
  return { rows, actions, missing }
}

/**
 * Whether there are some of `goods` (by default any) on a resident's tile to pick up: on the
 * ground, stored, at a site, on a carriage or carried by someone Down there.
 */
function goodsOnTile(h: ResidentHere, goods?: readonly Good[]): boolean {
  const some = (stock: Stock | undefined) => goodsIn(stock).some((g) => !goods || goods.includes(g))
  return (
    some(h.pile?.goods) ||
    some(h.storage?.stock) ||
    some(h.building?.site?.delivered) ||
    some(h.carriageSite?.site?.delivered) ||
    some(h.road?.site?.delivered) ||
    some(h.carriage?.load) ||
    (h.downCarrying ?? []).some(some)
  )
}

/** Who serves others as far as the Player knows, from their diplomacy (`Serving`). */
function servingOf(diplomacy: Pick<Diplomacy, 'alliance' | 'contracts'>): Serving {
  return {
    army: diplomacy.alliance?.army.map((p) => p.id) ?? [],
    contracts: diplomacy.contracts.map((c) => ({
      residentIds: c.residents.map((r) => r.id),
      started: c.startedAt !== null,
    })),
  }
}

/**
 * The shared handover check (`handOverProblem`, the one the server runs) on what the Player
 * sees: their alliance's army and their realm's contracts stand in for the world's. The server
 * checks again when the order arrives.
 */
export function makeLeaderProblem(
  diplomacy: Pick<Diplomacy, 'alliance' | 'contracts'>,
  realm: { id: string; leaderId: string },
  targetId: string,
): string | undefined {
  return handOverProblem(realm, targetId, servingOf(diplomacy))
}

/**
 * The shared heir check (`heirProblem`, the one the server runs) on what the Player sees, as for
 * the handover (`CONTEXT.md`: Heir). The server checks again when the order arrives.
 */
export function nameHeirProblem(
  diplomacy: Pick<Diplomacy, 'alliance' | 'contracts'>,
  realm: { id: string; leaderId: string },
  targetId: string,
): string | undefined {
  return heirProblem(realm, targetId, servingOf(diplomacy))
}
