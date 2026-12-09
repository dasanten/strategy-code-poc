import type { MapWorld } from '../map/map-world.js'
import { inReachBox } from '../map/city-hold.js'
import { overviewOf } from '../map/city-reach.js'

// Which city's view the Player may enter, what showing a place enters, and which view a tab comes
// back to (`CONTEXT.md`: City view).

/** What a Player is told of a city they only remember, on its card. */
export const ONLY_REMEMBERED = 'Nobody of yours sees this city now, so you can’t enter it.'

/**
 * Why the Player can't enter a city's view, or undefined: their own and their allies' always,
 * another only while they see it. The server has the last word (`watchCity`).
 */
export function enterProblem(
  world: Pick<MapWorld, 'cities' | 'lastSeen' | 'home' | 'diplomacy'>,
  cityId: string,
): string | undefined {
  if (world.cities.some((c) => c.id === cityId)) return undefined
  const city = world.lastSeen?.cities.find((c) => c.id === cityId)
  // An NPC city is an Organization of its own, an alliance's member by its own id.
  const organization = city && (city.realmId ?? city.id)
  const ours =
    organization === world.home.realmId ||
    !!world.diplomacy.alliance?.members.some((m) => m.realmId === organization)
  return ours ? undefined : ONLY_REMEMBERED
}

/**
 * The city whose view shows a place, if the Player may enter it: the one in whose reach the place
 * lies. A resident, horse or carriage (`cityId`: its home) is also in its own city's reach on the
 * way to a workplace. None for a place on the land, which the overview shows.
 */
export function cityToShow(
  world: MapWorld,
  place: { x: number; y: number; cityId?: string | null },
): string | undefined {
  const overview = overviewOf(world)
  const city = overview.reachAt(place)
  if (city === undefined || enterProblem(world, city) !== undefined) return undefined
  const box = overview.reachBox(city)
  return box && inReachBox(box, world.map.size, place) ? city : undefined
}

/** Where a tab keeps the view it is in, for a reload: the realm, and the city or `-` for none. */
const VIEW_KEY = 'csp.cityView'

/**
 * The city whose view a tab starts in: the one it was in before the page was reloaded, else the
 * starting city of a new realm. None is the overview.
 */
export function viewAtStart(
  world: Pick<MapWorld, 'cities' | 'lastSeen' | 'diplomacy'> & {
    home: { realmId: string; cityId: string | null }
  },
  newRealm: boolean,
  storage: () => Pick<Storage, 'getItem'> = () => sessionStorage,
): string | undefined {
  const enterable = (id: string | null | undefined) =>
    id && enterProblem(world as MapWorld, id) === undefined ? id : undefined
  try {
    const [realm, city] = (storage().getItem(VIEW_KEY) ?? '').split(' ')
    if (realm === world.home.realmId) return city === '-' ? undefined : enterable(city)
  } catch {
    // Storage can be off (a private window); then it starts as in a fresh tab.
  }
  return newRealm ? enterable(world.home.cityId) : undefined
}

export function rememberView(
  realmId: string,
  cityId: string | undefined,
  storage: () => Pick<Storage, 'setItem'> = () => sessionStorage,
): void {
  try {
    storage().setItem(VIEW_KEY, `${realmId} ${cityId ?? '-'}`)
  } catch {
    // Not remembered: a reload starts in the overview.
  }
}
