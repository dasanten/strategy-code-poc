import { wrap } from '../world/terrain.js'
import { controlPickAt, type ControlMode } from '../realm/control-mode.js'
import { screenToTile, tileToScreen, zoomTier, type Camera, type Size } from './camera.js'
import { artStyle } from './art-style.js'
import { overviewOf } from './city-reach.js'
import { emblemAt, type CityEmblem } from './far.js'
import type { MapWorld } from './map-world.js'
import { pinAt } from './pins.js'
import { pickables, tilePick, type MapPick, type Point } from './selection.js'
import type { BuildingKind } from '@csp/shared-types'
import { BUILDING_NAMES } from './palette.js'
import type { Spot } from './unit-tokens.js'
import { emblemsOf, lastSeenEmblemsOf } from './viewer.js'

/** The map as a click on it sees it (`MapView`): the view, the world and the tokens drawn. */
export interface PickScene {
  cam: Camera
  view: Size
  mapSize: number
  world: MapWorld
  /** Where each resident's token was drawn last frame. */
  spots: ReadonlyMap<string, Spot>
  controlMode: ControlMode
  /** The residents picked, whom the overview draws wherever they are. */
  selected: readonly string[]
  /** The city whose view the Player is in, if any (`CONTEXT.md`: City view). */
  city?: string
}

/** The Player's residents where they show on screen, to click or box. */
export function ownOnScreen(scene: PickScene) {
  const { cam, view, mapSize, world, spots, selected } = scene
  const { home, residents, machines } = overviewOf(world, selected, scene.city).land
  const place = (x: number, y: number) => tileToScreen(cam, view, mapSize, x, y)
  const close = zoomTier(cam.scale) === 'close'
  // A siege machine's crew is inside it, as passengers in a cart: a click there is the machine's.
  const crew = new Set((machines ?? []).flatMap((m) => m.crewIds))
  return pickables(residents, home.realmId, spots, place, cam.scale, close, crew)
}

/**
 * What a click at a point on screen picks below the far tier (`CONTEXT.md`: Picking on the map):
 * what is drawn there (`map/selection.ts`), and in a city's reach or on its emblem, besides those
 * of the Player's passing through, the city.
 */
export function pickUnder(scene: PickScene, p: Point): MapPick {
  const { cam, view, mapSize } = scene
  const overview = overviewOf(scene.world, scene.selected, scene.city)
  const w = overview.land
  const [tx, ty] = screenToTile(cam, view, mapSize, p.x, p.y).map(Math.floor) as [number, number]
  const pick = controlPickAt(
    scene.controlMode,
    ownOnScreen(scene),
    p.x,
    p.y,
    tx,
    ty,
    pickWorldOf(w, mapSize),
  )
  if (pick.kind !== 'tile' || (pick.on && pick.on.kind !== 'building')) return pick
  if (scene.world.admin) return pick
  const city = cityAt(scene, p)?.id ?? overview.citiesAt([{ x: tx, y: ty }])[0]
  return city === undefined ? pick : { kind: 'city', id: city }
}

/** What of the world the picking rule looks at, from what the overview leaves on the land. */
const pickWorldOf = (w: MapWorld, size: number) => ({
  realmId: w.home.realmId,
  size,
  residents: w.residents,
  buildings: [...w.buildings, ...(w.lastSeen?.buildings ?? [])],
  carriages: w.carriages,
  horses: w.horses,
  machines: w.machines ?? [],
})

/** What a tap on a phone could mean on a tile holding both: the building first, then the people. */
export interface TapChoice {
  building: { x: number; y: number; kind: BuildingKind }
  people: Extract<MapPick, { kind: 'resident' | 'group' }>
}

/**
 * A tap that picks the Player's residents on a tile that also holds a building (`CONTEXT.md`:
 * Picking on the map): on a phone, which has no hover outline to tell, both are offered. None
 * otherwise; `onTile` is what the tile holds (`tilePick`).
 */
function tapChoice(pick: MapPick, onTile: MapPick): TapChoice | undefined {
  if (pick.kind !== 'resident' && pick.kind !== 'group') return undefined
  if (onTile.kind !== 'tile' || onTile.on?.kind !== 'building') return undefined
  return { building: { x: onTile.x, y: onTile.y, kind: onTile.on.building.kind }, people: pick }
}

/** `tapChoice` for a tap at a point on screen, in unit control mode. */
export function tapChoiceAt(scene: PickScene, p: Point): TapChoice | undefined {
  if (scene.controlMode !== 'unit') return undefined
  const { cam, view, mapSize } = scene
  const w = overviewOf(scene.world, scene.selected, scene.city).land
  const [tx, ty] = screenToTile(cam, view, mapSize, p.x, p.y).map(Math.floor) as [number, number]
  return tapChoice(pickUnder(scene, p), tilePick(tx, ty, pickWorldOf(w, mapSize)))
}

/**
 * The city whose emblem a point on screen falls on, if any; a city only
 * remembered too (`CONTEXT.md`: Last seen).
 */
export function cityAt(scene: PickScene, p: Point): CityEmblem | undefined {
  const { cam, view, mapSize, world, city } = scene
  const emblems = [...emblemsOf(world), ...lastSeenEmblemsOf(world)].filter((e) => e.id !== city)
  return emblemAt(emblems, cam, view, mapSize, p.x, p.y, artStyle() === 'pixel')
}

/**
 * What a click at a screen point picks while picking (`CONTEXT.md`: Picking a target): a
 * waypoint's tile (`pickedTile`); else, where a city is drawn as its emblem, on the emblem or its
 * ground, that city (`cityId`; `ground` when on its ground, a tile a place to go can take);
 * else the tile under it.
 */
export function pickedPlace(
  scene: PickScene,
  sx: number,
  sy: number,
  tx: number,
  ty: number,
): { x: number; y: number; cityId?: string; ground?: boolean } {
  const { world, mapSize } = scene
  if (pinAt(world.waypoints ?? [], scene.cam, scene.view, mapSize, sx, sy) || world.admin)
    return pickedTile(scene, sx, sy, tx, ty)
  const [x, y] = [wrap(tx, mapSize), wrap(ty, mapSize)]
  const emblem = cityAt(scene, { x: sx, y: sy })
  if (emblem) return { x, y, cityId: emblem.id }
  const overview = overviewOf(world, scene.selected, scene.city)
  for (const [id, ground] of overview.grounds) {
    if (!overview.shut.has(id)) continue
    for (let i = 0; i < ground.tiles.length; i += 2) {
      if (ground.tiles[i] === x && ground.tiles[i + 1] === y)
        return { x, y, cityId: id, ground: true }
    }
  }
  return { x, y }
}

/**
 * The tile a click at a screen point picks while picking: the waypoint's whose pin it falls on
 * (`CONTEXT.md`: Waypoint, a place like a tile), else the tile under it.
 */
function pickedTile(
  { cam, view, mapSize, world }: PickScene,
  sx: number,
  sy: number,
  tx: number,
  ty: number,
) {
  const pinned = pinAt(world.waypoints ?? [], cam, view, mapSize, sx, sy)
  return pinned ? { x: pinned.x, y: pinned.y } : { x: wrap(tx, mapSize), y: wrap(ty, mapSize) }
}

/** What a `TapChoice`'s two buttons say: the building's kind, then who stands there. */
export function tapChoiceLabels(
  choice: TapChoice,
  residents: readonly { id: string; name: string }[],
): [string, string] {
  const { people } = choice
  const name = (id: string) => residents.find((r) => r.id === id)?.name ?? 'Resident'
  const who = people.kind === 'resident' ? name(people.id) : `${people.ids.length} residents`
  return [BUILDING_NAMES[choice.building.kind], who]
}
