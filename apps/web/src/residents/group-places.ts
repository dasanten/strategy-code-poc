/**
 * What is where a resident of a group stands, for the group orders (`group-orders.ts`): the
 * finished training ground, stable or Academy they stand on, the boats they could row, those to
 * Feed beside them.
 */
import { inContact } from '@csp/lang-wasm'
import { besideVessel } from '../transport/vessels.js'
import { covers } from '../building/footprint.js'
import { wrapDelta } from '../world/terrain.js'
import type { GroupResident, GroupSeen } from './group-orders.js'

/** The thing on a resident's tile, if one is there. */
export const onTile = <T extends { x: number; y: number }>(
  r: { x: number; y: number },
  things: readonly T[] | undefined,
) => things?.filter((t) => t.x === r.x && t.y === r.y) ?? []

/** Whether two tiles touch along a side, the short way round the map. */
export const besides = (a: { x: number; y: number }, b: { x: number; y: number }, size: number) =>
  Math.abs(wrapDelta(a.x, b.x, size)) + Math.abs(wrapDelta(a.y, b.y, size)) === 1

/** The finished training ground a resident stands on, if they stand on one. */
export function groundOf(r: GroupResident, seen: GroupSeen, size: number) {
  return seen.buildings?.find(
    (b) => b.kind === 'trainingGround' && !b.site && covers(b, r.x, r.y, size),
  )
}

/** Those to Feed in sight on or next to a resident's tile, but the resident. */
export function toFeedNear(r: GroupResident, seen: GroupSeen, size: number) {
  return seen.toFeed?.filter((d) => d.id !== r.id && inContact(size, r, d)) ?? []
}

/**
 * The realm's boats a resident could row (`CONTEXT.md`: Rowing): the one they are aboard, or,
 * aboard nothing, those beside them.
 */
export function boatsOf(r: GroupResident, seen: GroupSeen, size: number) {
  // A ship is sailed, never rowed (`CONTEXT.md`: Sailing).
  const boats = (seen.vessels ?? []).filter((v) => v.kind !== 'ship')
  if (r.aboard !== undefined) return boats.filter((v) => v.id === r.aboard)
  return boats.filter((v) => besideVessel(v, r, size))
}

/**
 * Who of them rows which boat (`CONTEXT.md`: Rowing): one rower a boat, the first of them aboard
 * it, else the first beside it. By resident id, the boat's id.
 */
export function rowersOf(going: readonly GroupResident[], seen: GroupSeen, size: number) {
  const rowers = new Map<string, string>()
  const taken = new Set<string>()
  for (const aboard of [true, false]) {
    for (const r of going) {
      if ((r.aboard !== undefined) !== aboard) continue
      const boat = boatsOf(r, seen, size).find((v) => !taken.has(v.id))
      if (!boat) continue
      taken.add(boat.id)
      rowers.set(r.id, boat.id)
    }
  }
  return rowers
}

/** The finished stable a resident stands in, if they stand in one. */
export function stableOf(r: GroupResident, seen: GroupSeen, size: number) {
  return seen.buildings?.find((b) => b.kind === 'stable' && !b.site && covers(b, r.x, r.y, size))
}

/** The finished Academy a resident stands on, if they stand on one. */
export function academyOf(r: GroupResident, seen: GroupSeen, size: number) {
  return seen.buildings?.find((b) => b.kind === 'academy' && !b.site && covers(b, r.x, r.y, size))
}
