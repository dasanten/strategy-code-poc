import { createContext, useCallback } from 'react'
import type { MapWorld } from '../map/map-world.js'
import { overviewOf } from '../map/city-reach.js'

/**
 * Whether a resident is at home in a city whose view the Player is not in (`CONTEXT.md`: Home
 * routine, City view), by their id. Their Doing line says what they do in their day, not the step
 * they are at: a city nobody watches may rest, and then that step stands still. With no game
 * around it, nobody is.
 */
export const InTheirDay = createContext<(residentId: string) => boolean>(() => false)

/** What the game's lists and cards ask through `InTheirDay`, in the view of `city` or in none. */
export function useInTheirDay(
  world: MapWorld | null,
  selectedIds: readonly string[],
  city: string | undefined,
): (residentId: string) => boolean {
  return useCallback(
    (id) => !!world && overviewOf(world, selectedIds, city).atHome.has(id),
    [world, selectedIds, city],
  )
}
