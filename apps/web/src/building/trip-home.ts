// How far a workplace or site lies from the realm's nearest storage (`CONTEXT.md`: Storage), for
// its card (`tripHomeLines`). Only the UI: nothing in the world changes by it.

import { footTicks, previewPath } from '../map/path-preview.js'
import { wrapDistance, type Terrain } from '../world/terrain.js'

type Tile = { x: number; y: number }

/** The ground a way is found on and the tiles it can't step onto (`wayGround`). */
export interface WayGround {
  ground: (x: number, y: number) => Terrain | undefined
  blocked: (x: number, y: number) => boolean
}

/** The ways worked out, by from and to: a card asks each tick, the ground hardly changes. */
const known = new Map<string, number>()

/**
 * About how many ticks an unloaded resident of average Agility takes on foot from `from` to the
 * nearest of `storages` (as the crow flies), along the way `previewPath` finds on the ground the
 * Player knows (`footTicks`). Undefined with no storage.
 */
export function tripHomeTicks(
  size: number,
  from: Tile,
  storages: readonly Tile[],
  way: WayGround,
): number | undefined {
  let nearest: Tile | undefined
  let best = Infinity
  for (const s of storages) {
    const d = wrapDistance(size, from, s)
    if (d < best) [nearest, best] = [s, d]
  }
  if (!nearest) return undefined
  const key = `${from.x},${from.y}>${nearest.x},${nearest.y}`
  const seen = known.get(key)
  if (seen !== undefined) return seen
  const path = previewPath(size, from, nearest, way.ground, 'foot', way.blocked)
  const ticks = footTicks(size, from, path, way.ground)
  if (known.size > 500) known.clear()
  known.set(key, ticks)
  return ticks
}
