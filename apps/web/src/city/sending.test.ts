import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import { mirrorOf } from '../world/test-mirror.js'
import { Sending } from './Trading.js'
import type { SendView } from './city-view.js'

/** An NPC city's storage inside a wall ring from 2 to 24, its gate on the south side. */
function walledCity() {
  const ring: object[] = []
  for (let i = 2; i <= 24; i++)
    for (const [x, y] of [
      [i, 2],
      [i, 24],
      [2, i],
      [24, i],
    ] as const)
      ring.push({
        id: `w${x}-${y}`,
        kind: x === 13 && y === 24 ? 'gate' : 'wall',
        cityId: 'c1',
        x,
        y,
      })
  const unique = [...new Map(ring.map((w) => [(w as { id: string }).id, w])).values()]
  return [
    { id: 'th', kind: 'townHall', cityId: 'c1', x: 10, y: 10 },
    { id: 's', kind: 'storage', cityId: 'c1', x: 15, y: 10 },
    ...unique,
  ]
}

const tilde = { id: 't', name: 'Tilde', owner: 'me', x: 13, y: 32 }
const brisa = { id: 'b', name: 'Brisa', owner: 'me', x: 14, y: 32 }
const send = (r: { id: string; name: string }): SendView => ({
  residentId: r.id,
  name: r.name,
  tiles: 22,
  carries: {},
})

/** The trade section's Sending picker at the storage, with `first` picked. */
function sending(first: SendView, other: SendView) {
  return renderToStaticMarkup(
    createElement(Sending, {
      warehouse: { id: 's', kind: 'storage', x: 15, y: 10, prices: [] },
      place: 'storage',
      sendable: [first, other],
      going: [],
      onSend: () => undefined,
    }),
  )
}

describe('sending a trader into an NPC city (`CONTEXT.md`: Trading, NPC city; #1878)', () => {
  it('says why before sending an armed outsider its gates shut to, not for an unarmed one', () => {
    mirrorOf({
      cities: [{ id: 'c1', name: 'Northam IV', townHallId: 'th' }],
      buildings: walledCity(),
      residents: [{ ...tilde, carried: { spear: 1 }, equipped: { weapon: 'spear' } }, brisa],
    })
    const why = 'Northam IV closes its gates to armed outsiders: take off the weapon to go in.'
    expect(sending(send(tilde), send(brisa))).toContain(why)
    expect(sending(send(brisa), send(tilde))).not.toContain('closes its gates')
  })
})
