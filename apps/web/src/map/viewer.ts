import { cityEmblems, type CityEmblem } from './far.js'
import type { MapWorld } from './map-world.js'
import type { Leaders, Viewer } from './tokens.js'

// Who looks at the map (`MapView`): whose realm is "own", who wears the crown, which cities show
// as emblems and where the view centres.

/** Where the view starts and re-centres: the middle of the Player's home city. */
export function homeCentre(world: MapWorld): { x: number; y: number } {
  return { x: world.home.x + 0.5, y: world.home.y + 0.5 }
}
/** The Player's realm and its allies, for relationship colours; on the admin map, realm colours. */
export const viewerOf = (world: MapWorld): Viewer => ({
  realmId: world.home.realmId,
  allies: new Set(world.diplomacy.alliance?.members.map((m) => m.realmId)),
  ...(world.admin ? { realmColour: world.admin.realmColour } : {}),
})

/** Who wears the crown: the Player's Leader, or on the admin map every Leader. */
export const leadersOf = (world: MapWorld): Leaders => world.admin?.leaders ?? world.home.leaderId

/**
 * The emblems of the cities in sight, or on the admin map of every city. One seen only in part
 * stands on the town hall the Player remembers.
 */
export function emblemsOf(world: MapWorld): readonly CityEmblem[] {
  if (world.admin) return world.admin.emblems
  const viewer = viewerOf(world)
  const inSight = cityEmblems(world, viewer, world.map.size)
  if (!world.lastSeen || inSight.length === world.cities.length) return inSight
  const { cities } = world
  const { buildings } = world.lastSeen
  return [...inSight, ...cityEmblems({ cities, buildings }, viewer, world.map.size)]
}

/** How strongly what the Player only remembers is drawn (`CONTEXT.md`: Last seen). */
export const LAST_SEEN_FADE = 0.4

/** The emblems of the cities the Player remembers out of sight; none on the admin map. */
export const lastSeenEmblemsOf = (world: MapWorld): readonly CityEmblem[] =>
  world.lastSeen && !world.admin ? cityEmblems(world.lastSeen, viewerOf(world), world.map.size) : []
