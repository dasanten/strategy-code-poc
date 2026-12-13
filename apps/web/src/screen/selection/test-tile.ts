// What the selection view's tests build their cards from: a building, a carriage, a pile, a
// resident's tile (`here`) and what the Player sees on a tile (`things`, `tile`).

import { mirrorOf } from '../../world/test-mirror.js'
import type { Building, Carriage, Pile } from '@csp/shared-types'
import { describeTile } from './describe-tile.js'
import { residentActions, type ResidentHere } from './resident-orders.js'
import { type TileThings } from './tile-card.js'
import { GOOD_LABELS } from '../../residents/Residents.js'

export const building = (b: Partial<Building> & Pick<Building, 'kind'>): Building => ({
  id: `b-${b.kind}`,
  cityId: null,
  x: 5,
  y: 5,
  ...b,
})

export const carriage: Carriage = {
  id: 'k1',
  realmId: 'me',
  cityId: null,
  x: 5,
  y: 5,
  horseId: 'h1',
  load: { wood: 10 },
}

export const pile: Pile = { id: 'p1', x: 5, y: 5, goods: { stone: 4 } }

/** An idle adult on open ground with nothing about, nobody in sight. */
export const here = (more: Partial<ResidentHere> = {}): ResidentHere => ({
  adult: true,
  busy: false,
  inCity: true,
  othersInSight: 0,
  wallsInSight: 0,
  picking: false,
  ...more,
})

export const ids = (h: ResidentHere) => residentActions(h).map((a) => a.id)

const things = (more: Partial<TileThings> = {}): TileThings => ({
  x: 5,
  y: 5,
  buildings: [],
  carriages: [],
  horses: [],
  piles: [],
  node: undefined,
  strangers: [],
  cities: [
    { id: 'c-me', name: 'Eastmere', realmId: 'me' },
    { id: 'c-npc', name: 'Oakhollow', realmId: null },
  ],
  viewer: { realmId: 'me', allies: new Set() },
  workers: () => 1,
  ...more,
})

/** The card for a tile, with the rules module's mirror holding what is on it (`test-mirror.ts`). */
export const tile = (more: Partial<TileThings> = {}) => {
  const t = things(more)
  const residents = [...(t.residents ?? [])]
  for (const s of t.strangers) if (!residents.some((r) => r.id === s.id)) residents.push(s)
  mirrorOf({ ...t, ...(t.mapSize === undefined ? {} : { size: t.mapSize }), residents }, true)
  return describeTile(t, GOOD_LABELS)
}
