// What a single resident's Fetch panel offers (`CONTEXT.md`: Fetch, Errand): the realm's storages,
// nearest first, and of the one chosen only the goods it holds that the resident may carry.

import type { Good, Resident, Stock } from '@csp/shared-types'
import { CHILD_GOODS } from '../world/narrowed.js'
import { goodsIn } from '../ui/goods-grid.js'
import { wrapDistance } from '../world/terrain.js'

/** A storage of the realm to fetch from, as the panel lists it. */
export interface FetchStorage {
  id: string
  x: number
  y: number
  /** The city it stands in, if any. */
  city?: string
  stock?: Stock | null
}

/** One storage on the Fetch panel: its line and the goods it holds that they can fetch. */
export interface FetchChoice {
  id: string
  label: string
  goods: { good: Good; amount: number }[]
}

/**
 * The storages a resident can fetch from, nearest first, each with the goods it holds (whole
 * units) that they may carry: a child only Food (`CONTEXT.md`: Child). A storage holding none of
 * those is left out.
 */
export function fetchChoices(
  size: number,
  r: Pick<Resident, 'x' | 'y'>,
  adult: boolean,
  storages: readonly FetchStorage[],
): FetchChoice[] {
  return [...storages]
    .map((s) => ({ s, d: wrapDistance(size, r, s) }))
    .sort((a, b) => a.d - b.d)
    .map(({ s, d }) => ({
      id: s.id,
      // Short enough for a phone's select: "Dunmere (346, 310) · 15 tiles".
      label: `${s.city ?? 'Storage'} (${s.x}, ${s.y}) · ${Math.round(d)} tiles`,
      goods: goodsIn(s.stock ?? undefined)
        .filter((good) => adult || CHILD_GOODS.includes(good))
        .map((good) => ({ good, amount: Math.floor(s.stock?.[good] ?? 0) }))
        .filter((g) => g.amount > 0),
    }))
    .filter((c) => c.goods.length > 0)
}
