import { describe, expect, it } from 'vitest'
import {
  ACTION_KEYS,
  actionForKey,
  escapeStep,
  keepRows,
  groupOrders,
  orderGroupOf,
  rowGroups,
  type ActionId,
  type CardAction,
} from './actions.js'
import {
  residentActions,
  residentOrders,
  residentRows,
  NO_STORAGE_TO_FETCH,
  DOWN_NO_ORDERS,
  HORSE_DOWN_NO_DRIVE,
  type ResidentHere,
} from './resident-orders.js'
import { building, carriage, here } from './test-tile.js'

describe('keys', () => {
  it('run the action with that key, in either case, unless it is turned off', () => {
    const a = residentActions(here({ riding: true, carriage }))
    expect(actionForKey(a, 'w')?.id).toBe('walk')
    expect(actionForKey(a, 'W')?.id).toBe('walk')
    expect(actionForKey(a, 'd')).toBeUndefined()
    expect(actionForKey(a, 'j')).toBeUndefined()
  })
})

describe('the Orders tab', () => {
  it('groups the orders by kind: Move, Work & build, Goods, Scripts, then the rest', () => {
    const a = residentActions(
      here({ busy: true, carriage, carries: true, othersInSight: 1, renamable: true }),
    )
    expect(groupOrders(a).map((g) => [g.label, g.actions.map((x) => x.id)])).toEqual([
      ['Move', ['walk', 'stop', 'drive', 'haul', 'explore']],
      ['Work & build', ['gather', 'build', 'roadTo', 'wallTo', 'pair']],
      ['Goods', ['goods']],
      ['Scripts', ['script']],
      ['Other', ['attack', 'rename']],
    ])
  })

  it('leaves out kinds with no order a child can take', () => {
    expect(groupOrders(residentActions(here({ adult: false }))).map((g) => g.label)).toEqual([
      'Move',
      'Scripts',
    ])
  })
})

describe('the rows of a card that stays open', () => {
  const farm = building({ kind: 'farm' })
  /** The rows after the card showed `before` and the resident is now as `now` says. */
  const keep = (before: ResidentHere | undefined, now: ResidentHere) => {
    const kept = before && keepRows(undefined, residentActions(before), {}, orderGroupOf)
    const { actions, missing } = residentOrders(now)
    return keepRows(kept, actions, missing, orderGroupOf)
  }
  const ids = (rows: CardAction[]) => rows.map((a) => a.id)

  it('are sorted afresh, by kind, when nothing is kept: something else was picked', () => {
    const rows = keep(undefined, here({ building: farm, busy: true }))
    expect(ids(rows)).toEqual(
      groupOrders(residentActions(here({ building: farm, busy: true }))).flatMap((g) =>
        ids(g.actions),
      ),
    )
    expect(ids(rows).at(-1)).toBe('script')
  })

  it('keep an order that stops being possible in its slot, greyed with why', () => {
    // At the farm and working; then they walk off it.
    const before = here({ building: farm, busy: true })
    const rows = keep(before, here({ busy: true }))
    expect(ids(rows)).toEqual(ids(keep(undefined, before)))
    expect(rows.find((a) => a.id === 'work')).toMatchObject({
      label: 'Work at the farm…',
      disabled: true,
      reason: 'not on a workplace',
    })
    // A greyed row runs on no key.
    expect(actionForKey(rows, 'e')).toBeUndefined()
    expect(actionForKey(rows, 'w')?.id).toBe('walk')
  })

  it('add an order that becomes possible at the end of its kind', () => {
    const before = here()
    const rows = keep(before, here({ busy: true, building: farm }))
    expect(rowGroups(rows, orderGroupOf).map((g) => [g.group, ids(g.actions)])).toEqual([
      ['move', ['walk', 'explore', 'stop']],
      ['work', ['gather', 'build', 'roadTo', 'wallTo', 'pair', 'work', 'tearDown']],
      ['scripts', ['script']],
    ])
  })

  it('put a kind that comes up while open below the others, so no row moves', () => {
    const before = here()
    const rows = keep(before, here({ carries: true }))
    const groups = rowGroups(rows, orderGroupOf).map((g) => g.group)
    expect(groups).toEqual(['move', 'work', 'scripts', 'goods'])
    expect(ids(rows).slice(0, -1)).toEqual(ids(keep(undefined, before)))
  })

  it('keep a slot through a change of label, and drop pick mode from a greyed row', () => {
    const riding = keep(here({ horseToRide: true }), here({ riding: true }))
    expect(riding.find((a) => a.id === 'ride')?.label).toBe('Dismount')
    const kept = keepRows(
      undefined,
      residentActions(here({ carriage, picking: 'drive' })),
      {},
      orderGroupOf,
    )
    expect(kept.find((a) => a.id === 'drive')?.active).toBe(true)
    const { actions, missing } = residentOrders(here())
    const drive = keepRows(kept, actions, missing, orderGroupOf).find((a) => a.id === 'drive')
    expect(drive).toMatchObject({ disabled: true, reason: 'no carriage here' })
    expect(drive?.active).toBeUndefined()
  })

  it('grey Drive and leave out Haul route for a carriage whose horse is Down (`CONTEXT.md`: Down)', () => {
    const { actions, missing } = residentOrders(here({ carriage, carriageHorseDown: true }))
    expect(actions.find((a) => a.id === 'drive')).toMatchObject({
      disabled: true,
      reason: HORSE_DOWN_NO_DRIVE,
    })
    expect(actions.some((a) => a.id === 'haul')).toBe(false)
    expect(missing.haul).toBe(HORSE_DOWN_NO_DRIVE)
  })

  it('offer someone Down no orders, and say why on a card left open (`CONTEXT.md`: Down)', () => {
    const { actions, missing } = residentOrders(here({ down: true, carries: true }))
    expect(actions).toEqual([])
    expect(missing.walk).toBe(DOWN_NO_ORDERS)
    const kept = keepRows(undefined, residentActions(here()), {}, orderGroupOf)
    const rows = keepRows(kept, actions, missing, orderGroupOf)
    expect(rows.length).toBe(kept.length)
    expect(rows.every((a) => a.disabled && a.reason === DOWN_NO_ORDERS)).toBe(true)
  })

  it('offer Feed with someone Down nearby, greyed for a child or without Food (`CONTEXT.md`: Reviving)', () => {
    const feed = (h: ResidentHere) => residentActions(h).find((a) => a.id === 'feed')
    expect(feed(here({ toFeedNear: 1, carriesFood: true }))).toEqual({
      id: 'feed',
      label: 'Feed…',
      key: ACTION_KEYS.feed,
      opens: true,
    })
    expect(feed(here({ toFeedNear: 1 }))).toMatchObject({
      disabled: true,
      reason: 'no Food in hand',
    })
    expect(feed(here({ toFeedNear: 1, carriesFood: true, adult: false }))).toMatchObject({
      disabled: true,
      reason: 'children can’t feed others',
    })
    expect(feed(here({ carriesFood: true }))).toBeUndefined()
    expect(residentOrders(here()).missing.feed).toBe('nobody to feed nearby')
  })

  it('say why for every order a resident card can leave out', () => {
    const offered = new Set(ids(residentActions(here())))
    const { missing } = residentOrders(here())
    for (const id of Object.keys(ACTION_KEYS) as ActionId[]) {
      if (offered.has(id)) continue
      // The tile card's actions and the own resident's orders never come and go on a card.
      const tileCard = [
        'sendHere',
        'workHere',
        'gate',
        'openCity',
        'tradeHere',
        'renameCity',
        'renameHorse',
        'addWaypoint',
        'repair',
        'crew',
        'push',
        'ram',
        'throw',
      ]
      if (tileCard.includes(id)) continue
      if (['relocate', 'makeLeader', 'rename', 'rally'].includes(id)) continue
      expect(missing[id], id).toBeTruthy()
    }
    expect(residentOrders(here({ adult: false })).missing.work).toBe('children can’t work')
    expect(residentOrders(here({ carrying: true })).missing.build).toBe('carrying a child')
    expect(residentOrders(here({ inCity: false })).missing.pair).toBe('homeless')
  })
})

describe('Escape', () => {
  it('leaves the top-most thing first: pick mode, a panel, the tile card, the card, the sidebar, the city view', () => {
    const all = { pick: true, panel: true, tile: true, card: true, sidebar: true, city: true }
    expect(escapeStep(all)).toBe('pick')
    expect(escapeStep({ ...all, pick: false })).toBe('panel')
    expect(escapeStep({ ...all, pick: false, panel: false })).toBe('tile')
    expect(escapeStep({ card: true, sidebar: true })).toBe('card')
    expect(escapeStep({ sidebar: true, city: true })).toBe('sidebar')
    expect(escapeStep({ city: true })).toBe('city')
    expect(escapeStep({})).toBeUndefined()
  })
})

describe('every resident’s card in one fixed order (play test, 2026-12-12)', () => {
  const farm = building({ kind: 'farm' })
  const ids = (h: ResidentHere) => residentRows(h).rows.map((a) => a.id)

  it('shows the same rows in the same order wherever they stand, greying what they can’t do', () => {
    const idle = ids(here({ renamable: true, fetch: { problem: undefined } }))
    const working = ids(
      here({ renamable: true, fetch: { problem: undefined }, busy: true, building: farm }),
    )
    expect(working).toEqual(idle)
    const work = residentRows(here({ renamable: true })).rows.find((a) => a.id === 'work')
    expect(work).toMatchObject({ disabled: true, reason: 'not on a workplace', label: 'Work…' })
    expect(residentRows(here()).rows.find((a) => a.id === 'stop')).toMatchObject({
      disabled: true,
      reason: 'nothing to stop',
    })
  })

  it('keeps a child’s card in that order too, every adult’s order greyed with why', () => {
    const child = residentRows(here({ adult: false, renamable: true }))
    const adult = residentRows(here({ renamable: true }))
    expect(child.rows.map((a) => a.id)).toEqual(adult.rows.map((a) => a.id))
    expect(child.rows.find((a) => a.id === 'build')).toMatchObject({
      disabled: true,
      reason: 'children can’t build',
    })
  })

  it('puts Pair up with Work and Build, not under Other', () => {
    expect(orderGroupOf('pair')).toBe('work')
    const rows = ids(here({ renamable: true }))
    expect(rows.indexOf('pair')).toBe(rows.indexOf('build') + 1)
  })

  it('greys the Leader’s rows on anyone else’s card, and Leader and heir on the Leader’s', () => {
    const rows = residentRows(here({ renamable: true })).rows
    expect(rows.find((a) => a.id === 'rally')).toMatchObject({ disabled: true })
    expect(rows.find((a) => a.id === 'makeLeader')).toMatchObject({
      disabled: true,
      reason: 'already your Leader',
    })
  })

  it('shows a theft only while there is something to take, at the end', () => {
    expect(ids(here({ renamable: true }))).not.toContain('driveOff')
    const rows = ids(here({ renamable: true, driveOff: { problem: undefined } }))
    expect(rows.at(-1)).toBe('driveOff')
  })

  it('offers Fetch on a single resident’s card, greyed with no storage to fetch from', () => {
    const rows = residentRows(here({ fetch: { problem: undefined } })).rows
    expect(rows.find((a) => a.id === 'fetch')).toMatchObject({ opens: true, key: 'J' })
    expect(rows.find((a) => a.id === 'fetch')?.disabled).toBeUndefined()
    const none = residentRows(here({ fetch: { problem: NO_STORAGE_TO_FETCH } })).rows
    expect(none.find((a) => a.id === 'fetch')).toMatchObject({
      disabled: true,
      reason: NO_STORAGE_TO_FETCH,
    })
  })
})
