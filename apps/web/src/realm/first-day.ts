// The first-day card on the client (`CONTEXT.md`: First day). Its rules with a Rust original are
// twins of it, held to it by `client-twins.test.ts` (T122.8, docs/wasm-rules.md): the client asks
// them per frame or per row.

import type { FirstDay, FirstDayLine } from '@csp/shared-types'
import { FIRST_DAY_LINES } from '@csp/shared-types'
import { wrapDistance } from '../world/terrain.js'
import type { ClientWorld } from '../world/useWorld.js'

/**
 * The first-day card (`CONTEXT.md`: First day): a checklist a new realm's HUD shows, kept per
 * Player rather than per realm.
 */

/** Whether the card shows: until every line is ticked or the Player dismisses it, for good. */
export function firstDayShown(card: FirstDay): boolean {
  return !card.dismissed && FIRST_DAY_LINES.some((l) => !card.done.includes(l))
}

/** Where a line of the card is done, with what stands there, for the lines that have a place. */
export type FirstDayPlaces = Partial<
  Record<FirstDayLine, { name: string; x: number; y: number; cityId: string | null }>
>

/**
 * What the card's lines point at in the home city: its town hall, where the offered horses come,
 * and for picking and ordering a resident the one picked, else the one nearest the town hall who
 * isn't the Leader.
 */
export function firstDayPlaces(
  world: Pick<ClientWorld, 'cities' | 'buildings' | 'residents' | 'home' | 'map'>,
  picked: readonly string[],
): FirstDayPlaces {
  const { cityId, leaderId } = world.home
  const city = world.cities.find((c) => c.id === cityId)
  const hall = city && world.buildings.find((b) => b.id === city.townHallId)
  if (!city || !hall) return {}
  const far = (r: { x: number; y: number }) => wrapDistance(world.map.size, hall, r)
  const own = world.residents.filter((r) => r.cityId === city.id)
  const someone =
    own.find((r) => picked.includes(r.id)) ??
    own.filter((r) => r.id !== leaderId).sort((a, b) => far(a) - far(b))[0]
  const resident = someone && {
    name: someone.name,
    x: Math.floor(someone.x),
    y: Math.floor(someone.y),
    cityId: city.id,
  }
  return {
    claimHorses: { name: `${city.name}’s town hall`, x: hall.x, y: hall.y, cityId: city.id },
    ...(resident ? { pickResident: resident, giveOrder: resident } : {}),
  }
}
