// The selection card's actions: their keys, the Orders tab's kinds, the rows a card keeps open,
// and which open thing Escape leaves (part of `selection-view.ts`).

/** An action the selection card offers. */
export type ActionId =
  | 'walk'
  | 'relocate'
  | 'stop'
  | 'ride'
  | 'board'
  | 'unhitch'
  | 'hitch'
  | 'drive'
  | 'row'
  | 'driveOff'
  | 'rowOff'
  | 'hitchOff'
  | 'stealHorse'
  | 'haul'
  | 'explore'
  | 'gather'
  | 'build'
  | 'roadTo'
  | 'wallTo'
  | 'work'
  | 'feedStable'
  | 'teach'
  | 'train'
  | 'tearDown'
  | 'repair'
  | 'breed'
  | 'goods'
  | 'fetch'
  | 'pair'
  | 'attack'
  | 'feed'
  | 'walls'
  | 'script'
  | 'makeLeader'
  | 'rename'
  | 'sendHere'
  | 'workHere'
  | 'gate'
  | 'openCity'
  | 'tradeHere'
  | 'renameCity'
  | 'renameHorse'
  | 'addWaypoint'
  | 'crew'
  | 'push'
  | 'ram'
  | 'throw'
  | 'rally'

/** The tile card's actions: those about a place, not one resident (the resident card has none). */
export type TileCardActionId = Extract<
  ActionId,
  | 'sendHere'
  | 'workHere'
  | 'gate'
  | 'openCity'
  | 'tradeHere'
  | 'renameCity'
  | 'renameHorse'
  | 'addWaypoint'
  | 'repair'
  | 'crew'
  | 'ram'
  | 'throw'
  | 'push'
>

/** The key that runs each action; fixed per action, so it is the same whatever is selected. */
export const ACTION_KEYS: Record<ActionId, string> = {
  walk: 'W',
  relocate: 'V',
  stop: 'S',
  ride: 'M',
  board: 'K',
  unhitch: 'U',
  hitch: 'J',
  drive: 'D',
  row: 'D',
  driveOff: 'D',
  rowOff: 'D',
  hitchOff: 'D',
  stealHorse: 'M',
  haul: 'H',
  explore: 'Z',
  gather: 'U',
  build: 'B',
  roadTo: 'R',
  wallTo: 'Q',
  work: 'E',
  feedStable: 'F',
  teach: 'Y',
  train: 'I',
  tearDown: 'T',
  repair: 'R',
  breed: 'F',
  goods: 'G',
  // As on the group card.
  fetch: 'J',
  pair: 'P',
  attack: 'A',
  feed: 'O',
  walls: 'C',
  script: 'X',
  makeLeader: 'L',
  rename: 'N',
  sendHere: 'W',
  workHere: 'E',
  gate: 'O',
  openCity: 'C',
  tradeHere: 'T',
  renameCity: 'N',
  renameHorse: 'N',
  addWaypoint: 'J',
  crew: 'K',
  push: 'D',
  ram: 'R',
  throw: 'R',
  rally: 'Y',
}

/**
 * One row of actions on the card. An action either acts at once (or starts picking a tile on the
 * map) or `opens` a panel below the rows with what it needs: goods, a partner, a target, a script.
 */
export interface CardAction<Id extends string = ActionId> {
  id: Id
  label: string
  key: string
  opens?: true
  disabled?: true
  /** Why a disabled action can't run now, shown with it. */
  reason?: string
  /** The map is waiting for a tile for this action. */
  active?: true
}

/** The kinds the Orders tab groups a resident's orders under (ADR 0012). */
export type OrderGroup = 'move' | 'work' | 'goods' | 'scripts' | 'other'

/** Each kind's heading on the Orders tab, in the order they show. */
export const ORDER_GROUP_LABELS: Record<OrderGroup, string> = {
  move: 'Move',
  work: 'Work & build',
  goods: 'Goods',
  scripts: 'Scripts',
  other: 'Other',
}

/**
 * Which kind each action is grouped under; an action not listed goes under Other, the thefts too:
 * they come and go with what stands beside them, at the card's end where they move nothing else.
 */
const ORDER_GROUP: Partial<Record<ActionId, OrderGroup>> = {
  walk: 'move',
  relocate: 'move',
  stop: 'move',
  ride: 'move',
  board: 'move',
  unhitch: 'move',
  hitch: 'move',
  drive: 'move',
  row: 'move',
  haul: 'move',
  explore: 'move',
  work: 'work',
  // Up with Work and Build, where a new Player looks for it (play test, 2026-12-12).
  pair: 'work',
  gather: 'work',
  feedStable: 'work',
  teach: 'work',
  train: 'work',
  build: 'work',
  roadTo: 'work',
  wallTo: 'work',
  tearDown: 'work',
  breed: 'work',
  rally: 'work',
  workHere: 'work',
  goods: 'goods',
  fetch: 'goods',
  feed: 'goods',
  script: 'scripts',
}

/** The kind a resident's order is grouped under on the Orders tab. */
export const orderGroupOf = (id: ActionId): OrderGroup => ORDER_GROUP[id] ?? 'other'

/** A card's rows as a fresh card shows them: by kind in the kinds' order, as listed within each. */
function sortRows<Id extends string>(
  rows: readonly CardAction<Id>[],
  groupOf: (id: Id) => OrderGroup,
): CardAction<Id>[] {
  const kinds = Object.keys(ORDER_GROUP_LABELS)
  const rank = (a: CardAction<Id>) => kinds.indexOf(groupOf(a.id))
  return [...rows].sort((a, b) => rank(a) - rank(b))
}

/**
 * A card's rows by kind for the Orders tab, each kind where its first row is, so a kind that
 * comes up while the card is open goes below the others.
 */
export function rowGroups<Id extends string>(
  rows: readonly CardAction<Id>[],
  groupOf: (id: Id) => OrderGroup,
): { group: OrderGroup; label: string; actions: CardAction<Id>[] }[] {
  const groups: { group: OrderGroup; label: string; actions: CardAction<Id>[] }[] = []
  for (const a of rows) {
    const group = groupOf(a.id)
    let g = groups.find((x) => x.group === group)
    if (!g) groups.push((g = { group, label: ORDER_GROUP_LABELS[group], actions: [] }))
    g.actions.push(a)
  }
  return groups
}

/** A resident's actions by kind for the Orders tab, in the kinds' order, empty kinds left out. */
export function groupOrders(
  actions: CardAction[],
): { group: OrderGroup; label: string; actions: CardAction[] }[] {
  return rowGroups(sortRows(actions, orderGroupOf), orderGroupOf)
}

/**
 * The rows a card shows while it stays open (ADR 0019), from the rows it showed last (`kept`,
 * none when something else was just picked) and the orders it offers now (`fresh`). Each row
 * keeps its slot: an order no longer offered stays, greyed, with why (`missing`); a newly
 * offered one goes at the end of its kind, a new kind below the others. With nothing kept the
 * rows are sorted afresh (`sortRows`).
 */
export function keepRows<Id extends string>(
  kept: readonly CardAction<Id>[] | undefined,
  fresh: readonly CardAction<Id>[],
  missing: Partial<Record<Id, string>>,
  groupOf: (id: Id) => OrderGroup,
): CardAction<Id>[] {
  if (!kept) return sortRows(fresh, groupOf)
  const rows = kept.map((k): CardAction<Id> => {
    const now = fresh.find((a) => a.id === k.id)
    if (now) return now
    const was = { ...k, disabled: true as const, reason: missing[k.id] ?? 'not now' }
    // No longer waiting for a tile: the order can't be given.
    delete was.active
    return was
  })
  for (const a of fresh) {
    if (rows.some((r) => r.id === a.id)) continue
    const group = groupOf(a.id)
    const last = rows.findLastIndex((r) => groupOf(r.id) === group)
    rows.splice(last < 0 ? rows.length : last + 1, 0, a)
  }
  return rows
}

/**
 * The action a key press runs, if one of the shown actions has that key and can run. Keys typed
 * into a field never run actions.
 */
export function actionForKey<Id extends string>(
  actions: readonly CardAction<Id>[],
  key: string,
): CardAction<Id> | undefined {
  const k = key.toUpperCase()
  return actions.find((a) => a.key === k && !a.disabled)
}

/**
 * What Escape leaves, top-most first (`CONTEXT.md`: Picking a target): pick mode, an open panel
 * on the card (an order's, or the form before a script starts), the tile card, the resident or
 * group card, the open sidebar tab, then the city view (`CONTEXT.md`: City view).
 */
export type EscapeStep = 'pick' | 'panel' | 'tile' | 'card' | 'sidebar' | 'city'

const ESCAPE_ORDER: readonly EscapeStep[] = ['pick', 'panel', 'tile', 'card', 'sidebar', 'city']

/** The top-most of what is open, which Escape leaves; undefined with nothing open. */
export function escapeStep(open: Partial<Record<EscapeStep, boolean>>): EscapeStep | undefined {
  return ESCAPE_ORDER.find((s) => open[s])
}
