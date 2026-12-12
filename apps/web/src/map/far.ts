import { cityMembershipOf } from '@csp/lang-wasm'
import type { Building, City, SeenCarriage, SeenResident } from '@csp/shared-types'
import { FOOTPRINT } from '../building/footprint.js'
import { tileToScreen, zoomTier, type Camera, type Size, type ZoomTier } from './camera.js'
import { cityRelationship, type Tone, type Viewer } from './tokens.js'

/**
 * The cities as the overview draws them (`CONTEXT.md`: Overview): one emblem each, sized by the
 * city's size and the zoom. The far zoom tier (ADR 0008) shows armies and caravans as small markers
 * beside them, and no single buildings or residents.
 */

/** A city's size, from village to large town (`CONTEXT.md`: City). */
export type CitySize = 'village' | 'town' | 'largeTown'

/**
 * Houses in sight from which a city shows as a town, and as a large town. A starting city or an
 * NPC village has 2–3 houses, an NPC town 5, the Trade Org HQ 9.
 */
export const TOWN_HOUSES = 4
export const LARGE_TOWN_HOUSES = 8

/** An emblem's radius on screen far out, in pixels, by city size. */
export const EMBLEM_RADIUS: Record<CitySize, number> = { village: 9, town: 12, largeTown: 15 }

/**
 * A pixel art emblem's radius on screen far out: the art at its own size, since its picture tells
 * the city's size (`docs/art.md`: Pixel art).
 */
export const PIXEL_EMBLEM_RADIUS = 16

/**
 * How many times its far size an emblem has nearer in: whole steps, so pixel art stays sharp, and
 * a fixed size within a tier, so it never covers the land around a city.
 */
const EMBLEM_ZOOM: Record<ZoomTier, number> = { far: 1, middle: 2, close: 3 }

/** An emblem's radius on screen at a zoom: by the city's size, or the pixel art's own. */
export const emblemRadius = (size: CitySize, pixel: boolean, scale: number): number =>
  (pixel ? PIXEL_EMBLEM_RADIUS : EMBLEM_RADIUS[size]) * EMBLEM_ZOOM[zoomTier(scale)]

/** An army's or caravan's marker radius on screen, in pixels. */
export const MARKER_RADIUS = 4

export function citySize(houses: number): CitySize {
  return houses >= LARGE_TOWN_HOUSES ? 'largeTown' : houses >= TOWN_HOUSES ? 'town' : 'village'
}

/** A city as the overview draws it: on its town hall, whose north-west tile is `x`, `y`. */
export interface CityEmblem {
  id: string
  name: string
  x: number
  y: number
  size: CitySize
  rel: Tone
  /** The Trade Org's HQ (`CONTEXT.md`: Trade Organization), which has an emblem of its own. */
  hq?: boolean
}

/** Where an emblem stands: the middle of its town hall's footprint. */
export const emblemCentre = (e: Pick<CityEmblem, 'x' | 'y'>): [number, number] => [
  e.x + FOOTPRINT.townHall / 2,
  e.y + FOOTPRINT.townHall / 2,
]

/** One emblem per city whose town hall is in sight, sized by its houses in sight. */
export function cityEmblems(
  world: { cities: readonly City[]; buildings: readonly Building[] },
  viewer: Viewer,
  mapSize: number,
): CityEmblem[] {
  return emblemPlaces(world, mapSize).map(({ city, ...place }) => ({
    ...place,
    rel: cityRelationship(city, viewer)!,
  }))
}

type EmblemPlace = Omit<CityEmblem, 'rel'> & { city: City }

/** Each city's emblem but its relationship, kept while the lists of cities and buildings are. */
const places = new WeakMap<
  readonly Building[],
  WeakMap<readonly City[], { mapSize: number; places: EmblemPlace[] }>
>()

/**
 * Where each city's emblem stands and how big it is. Working out which city each building
 * belongs to takes milliseconds for a Player who remembers many cities, so it is done once for
 * each list of cities and buildings, not every frame.
 */
function emblemPlaces(
  world: { cities: readonly City[]; buildings: readonly Building[] },
  mapSize: number,
): EmblemPlace[] {
  const byCities = places.get(world.buildings) ?? new WeakMap()
  places.set(world.buildings, byCities)
  const kept = byCities.get(world.cities)
  if (kept?.mapSize === mapSize) return kept.places
  const members = cityMembershipOf(world.buildings, world.cities, mapSize)
  const houses = new Map<string, number>()
  for (const b of world.buildings) {
    const cityId = members.get(b.id)
    if (b.kind === 'house' && cityId) houses.set(cityId, (houses.get(cityId) ?? 0) + 1)
  }
  const byId = new Map(world.buildings.map((b) => [b.id, b]))
  const out = world.cities.flatMap((c) => {
    const hall = byId.get(c.townHallId)
    if (!hall) return []
    return [
      {
        city: c,
        id: c.id,
        name: c.name,
        x: hall.x,
        y: hall.y,
        size: citySize(houses.get(c.id) ?? 0),
        ...(c.tradeOrg === 'hq' ? { hq: true } : {}),
      },
    ]
  })
  byCities.set(world.cities, { mapSize, places: out })
  return out
}

/** A small marker for an army or a caravan. */
export interface FarMarker {
  kind: 'army' | 'caravan'
  x: number
  y: number
  rel: Tone
}

/**
 * The Player's armies, each where its first member in sight stands, and the Trade Org's caravans
 * and wandering traders, where their carriages are.
 */
export function farMarkers(world: {
  armies: readonly { memberIds: readonly string[] }[]
  caravans: readonly { carriageId: string }[]
  traders?: readonly { carriageId: string }[]
  residents: readonly SeenResident[]
  carriages: readonly SeenCarriage[]
}): FarMarker[] {
  const residents = new Map(world.residents.map((r) => [r.id, r]))
  const carriages = new Map(world.carriages.map((k) => [k.id, k]))
  const out: FarMarker[] = []
  for (const a of world.armies) {
    const m = a.memberIds.map((id) => residents.get(id)).find((r) => r !== undefined)
    if (m) out.push({ kind: 'army', x: m.x, y: m.y, rel: 'own' })
  }
  for (const c of [...world.caravans, ...(world.traders ?? [])]) {
    const k = carriages.get(c.carriageId)
    if (k) out.push({ kind: 'caravan', x: k.x, y: k.y, rel: 'trade' })
  }
  return out
}

/**
 * The emblem under a screen point, if any: the nearest one the point falls on. `pixel` when the
 * emblems are drawn in pixel art, which are all one size.
 */
export function emblemAt(
  emblems: readonly CityEmblem[],
  cam: Camera,
  view: Size,
  mapSize: number,
  sx: number,
  sy: number,
  pixel = false,
): CityEmblem | undefined {
  let best: { e: CityEmblem; d: number } | undefined
  for (const e of emblems) {
    const [ex, ey] = tileToScreen(cam, view, mapSize, ...emblemCentre(e))
    const d = Math.hypot(ex - sx, ey - sy)
    if (d <= emblemRadius(e.size, pixel, cam.scale) + 4 && (!best || d < best.d)) best = { e, d }
  }
  return best?.e
}

/**
 * Where the name of the city whose view the Player is in stands (`CONTEXT.md`: City view): under
 * its town hall, which has no emblem there. None while its town hall is unknown.
 */
export function viewedCityName(
  emblems: readonly CityEmblem[],
  open: string | undefined,
): { name: string; x: number; y: number } | undefined {
  const e = open === undefined ? undefined : emblems.find((c) => c.id === open)
  return e && { name: e.name, x: e.x + FOOTPRINT.townHall / 2, y: e.y + FOOTPRINT.townHall }
}

/**
 * Whether the regions' names are drawn (`CONTEXT.md`: Region): only far out, so the name at a
 * town hall nearer in is its city's, never the heartland's around it (play test, 2026-12-12).
 */
export const regionNamesShown = (tier: ZoomTier): boolean => tier === 'far'
