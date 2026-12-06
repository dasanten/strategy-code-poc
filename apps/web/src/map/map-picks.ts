import { wrap } from '../world/terrain.js'
import { controlPickAt, type ControlMode } from '../realm/control-mode.js'
import { screenToTile, tileToScreen, zoomTier, type Camera, type Size } from './camera.js'
import { artStyle } from './art-style.js'
import { emblemAt, type CityEmblem } from './far.js'
import type { MapWorld } from './map-world.js'
import { pinAt } from './pins.js'
import { pickables, type MapPick, type Point } from './selection.js'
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
}

/** The Player's residents where they show on screen, to click or box. */
export function ownOnScreen({ cam, view, mapSize, world, spots }: PickScene) {
  const { home, residents, machines } = world
  const place = (x: number, y: number) => tileToScreen(cam, view, mapSize, x, y)
  const close = zoomTier(cam.scale) === 'close'
  // A siege machine's crew is inside it, as passengers in a cart: a click there is the machine's.
  const crew = new Set((machines ?? []).flatMap((m) => m.crewIds))
  return pickables(residents, home.realmId, spots, place, cam.scale, close, crew)
}

/** What a click at a point on screen picks below the far tier (`map/selection.ts`). */
export function pickUnder(scene: PickScene, p: Point): MapPick {
  const { cam, view, mapSize, world: w } = scene
  const [tx, ty] = screenToTile(cam, view, mapSize, p.x, p.y).map(Math.floor) as [number, number]
  return controlPickAt(scene.controlMode, ownOnScreen(scene), p.x, p.y, tx, ty, {
    realmId: w.home.realmId,
    size: mapSize,
    residents: w.residents,
    buildings: [...w.buildings, ...(w.lastSeen?.buildings ?? [])],
    carriages: w.carriages,
    horses: w.horses,
    machines: w.machines ?? [],
  })
}

/**
 * The city whose emblem a point on screen falls on in the far tier, if any; a city only
 * remembered too (`CONTEXT.md`: Last seen).
 */
export function cityAt({ cam, view, mapSize, world }: PickScene, p: Point): CityEmblem | undefined {
  const emblems = [...emblemsOf(world), ...lastSeenEmblemsOf(world)]
  return emblemAt(emblems, cam, view, mapSize, p.x, p.y, artStyle() === 'pixel')
}

/**
 * The tile a click at a screen point picks while picking: the waypoint's whose pin it falls on
 * (`CONTEXT.md`: Waypoint, a place like a tile), else the tile under it.
 */
export function pickedTile(
  { cam, view, mapSize, world }: PickScene,
  sx: number,
  sy: number,
  tx: number,
  ty: number,
) {
  const pinned = pinAt(world.waypoints ?? [], cam, view, mapSize, sx, sy)
  return pinned ? { x: pinned.x, y: pinned.y } : { x: wrap(tx, mapSize), y: wrap(ty, mapSize) }
}
