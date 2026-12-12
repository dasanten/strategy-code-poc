import type { Graphics } from 'pixi.js'
import { THEME, hex } from '../ui/theme.js'
import { BASE_ART, CITY_ART } from './art.js'
import { artStyle } from './art-style.js'
import { tileToScreen, type Camera, type Size } from './camera.js'
import { cityAlarms, type CityAlarm } from './city-alarm.js'
import { EDGE, type CityGround, type Overview } from './city-reach.js'
import { emblemCentre, emblemRadius, viewedCityName, type CityEmblem } from './far.js'
import { cityAt, type PickScene } from './map-picks.js'
import type { MapWorld } from './map-world.js'
import type { OverlayFrame, OverlayLayers } from './overlay-draw.js'
import { INK_COLOR, PAPER_COLOR } from './palette.js'
import { pixelCity, pixelTint } from './pixel-art.js'
import type { Point } from './selection.js'
import { drawFlag } from './structures-draw.js'
import {
  GLYPH_COLOR,
  cityRelationship,
  realmRelationship,
  relationshipColor,
  type TokenLayer,
  type Tone,
} from './tokens.js'
import { LAST_SEEN_FADE, emblemsOf, lastSeenEmblemsOf, viewerOf } from './viewer.js'

// The cities of the overview (`CONTEXT.md`: Overview): at every zoom an emblem with the city's
// name, nearer in over its plain ground.

/** How strongly a city's ground is washed in its owner's colour. */
const GROUND_ALPHA = 0.22

/** The colours of an alarm's mark: a fight in the city, or only someone there who shouldn't be. */
const ALARM_COLORS: Record<CityAlarm, number> = {
  attack: hex(THEME.palette.red),
  alarm: hex(THEME.palette.sun),
}

/**
 * Each city's ground as a plain shape in its relationship colour, with its outline: where the
 * city is, not what it holds.
 */
export function drawCityGrounds(
  under: Graphics,
  cam: Camera,
  view: Size,
  world: MapWorld,
  { shut, grounds }: Overview,
) {
  const size = world.map.size
  for (const { e, fade } of shownEmblems(world)) {
    const ground = shut.has(e.id) ? grounds.get(e.id) : undefined
    if (!ground || !onScreen(ground, cam, view, size)) continue
    const color = relationshipColor(e.rel)
    const tile = cam.scale
    const at = (x: number, y: number) => tileToScreen(cam, view, size, x, y)
    const shows = ([sx, sy]: readonly [number, number]) =>
      sx > -tile && sy > -tile && sx < view.width && sy < view.height
    let any = false
    for (let i = 0; i < ground.tiles.length; i += 2) {
      const p = at(ground.tiles[i]!, ground.tiles[i + 1]!)
      if (!shows(p)) continue
      under.rect(...p, tile, tile)
      any = true
    }
    if (any) under.fill({ color, alpha: GROUND_ALPHA * fade })
    any = false
    for (let i = 0; i < ground.edges.length; i += 3) {
      const p = at(ground.edges[i]!, ground.edges[i + 1]!)
      if (!shows(p)) continue
      const [dx, dy] = EDGE[ground.edges[i + 2]!]!
      // From one corner of the tile to the next along that side.
      const [x, y] = [p[0] + (dx === 1 ? tile : 0), p[1] + (dy === 1 ? tile : 0)]
      under.moveTo(x, y).lineTo(x + (dx === 0 ? tile : 0), y + (dy === 0 ? tile : 0))
      any = true
    }
    if (any) under.stroke({ width: 2, color, alpha: 0.8 * fade, cap: 'square' })
  }
}

function onScreen(ground: CityGround, cam: Camera, view: Size, size: number) {
  const [x, y] = tileToScreen(cam, view, size, ground.x, ground.y)
  const reach = (ground.reach + 1) * cam.scale
  return x + reach >= 0 && y + reach >= 0 && x - reach <= view.width && y - reach <= view.height
}

/**
 * Every emblem the map shows, those remembered out of sight first and faded, under the others. The
 * city whose view the Player is in (`open`) has none.
 */
const shownEmblems = (world: MapWorld, open?: string) =>
  [
    ...lastSeenEmblemsOf(world).map((e) => ({ e, fade: LAST_SEEN_FADE })),
    ...emblemsOf(world).map((e) => ({ e, fade: 1 })),
  ].filter(({ e }) => e.id !== open)

/**
 * An emblem with its name per city, a ring round the one picked, a flag on one whose town hall is
 * occupied and a mark on one with an alarm.
 */
export function drawCities({ tokens, labels, over: g }: OverlayLayers, frame: OverlayFrame) {
  const { cam, view, mapSize, world } = frame
  const pixel = artStyle() === 'pixel'
  const alarms = world.admin ? undefined : cityAlarms(world)
  const cities = new Map(world.cities.map((c) => [c.id, c]))
  for (const { e, fade } of shownEmblems(world, frame.city)) {
    const [sx, sy] = tileToScreen(cam, view, mapSize, ...emblemCentre(e))
    const r = emblemRadius(e.size, pixel, cam.scale)
    if (sx < -r * 8 || sy < -r * 4 || sx > view.width + r * 8 || sy > view.height + r * 4) continue
    drawEmblem(tokens, sx, sy, r, e, fade, pixel)
    labels.place(e.name, sx, sy + r + 12)
    if (e.id === frame.selectedCity)
      g.circle(sx, sy, r + 6).stroke({ width: 2.5, color: PAPER_COLOR })
    // The occupier's flag (`CONTEXT.md`: Occupying a town hall); the server says who occupies it
    // only with the hall in sight.
    const occupier = cities.get(e.id)?.occupation?.realmId
    if (occupier) {
      const viewer = viewerOf(world)
      const theirs = cities.get(occupier)
      const rel = theirs ? cityRelationship(theirs, viewer) : realmRelationship(occupier, viewer)
      drawFlag(g, sx + r * 0.5, sy - r * 1.4, Math.max(14, r), relationshipColor(rel))
    }
    const alarm = alarms?.get(e.id)
    if (alarm) drawAlarm(g, sx - r * 0.9, sy - r * 0.8, Math.max(8, r * 0.5), alarm)
  }
  // The city whose view the Player is in: its name under its town hall.
  const viewed = viewedCityName(emblemsOf(world), frame.city)
  if (viewed) {
    const [sx, sy] = tileToScreen(cam, view, mapSize, viewed.x, viewed.y)
    labels.place(viewed.name, sx, sy + 12)
  }
}

/** A warning triangle with its exclamation mark, centred at a point. */
function drawAlarm(g: Graphics, x: number, y: number, r: number, alarm: CityAlarm) {
  g.poly([x, y - r, x + r, y + r * 0.8, x - r, y + r * 0.8])
    .fill(ALARM_COLORS[alarm])
    .stroke({ width: 1.5, color: INK_COLOR, join: 'round' })
  g.rect(x - r * 0.1, y - r * 0.4, r * 0.2, r * 0.6)
    .rect(x - r * 0.1, y + r * 0.35, r * 0.2, r * 0.2)
    .fill(INK_COLOR)
}

/** A ring round the emblem of the city a click there would pick, in its relationship colour. */
export function drawCityHover(g: Graphics, scene: PickScene, pointer: Point) {
  const city = cityAt(scene, pointer)
  if (city) ringCity(g, scene, city)
}

/** The same for a city picked by its ground (`MapPick`). */
export function drawCityPick(g: Graphics, scene: PickScene, id: string) {
  const emblem = shownEmblems(scene.world).find(({ e }) => e.id === id)
  if (emblem) ringCity(g, scene, emblem.e)
}

function ringCity(g: Graphics, { cam, view, mapSize }: PickScene, e: CityEmblem) {
  const [sx, sy] = tileToScreen(cam, view, mapSize, ...emblemCentre(e))
  g.circle(sx, sy, emblemRadius(e.size, artStyle() === 'pixel', cam.scale) + 10).stroke({
    width: 2,
    color: relationshipColor(e.rel),
  })
}

/**
 * A city's emblem (ADR 0008): a castle on a dark hex badge with a wide ring, or in the Pixel art
 * style its picture, the frame on its tint layer in the relationship colour.
 */
function drawEmblem(
  tokens: TokenLayer,
  x: number,
  y: number,
  r: number,
  { size, hq, rel }: { size: CityEmblem['size']; hq?: boolean; rel: Tone },
  alpha: number,
  pixel: boolean,
) {
  const art = pixelCity(size, hq ?? false)
  if (pixel && tokens.has(art)) {
    tokens.place(art, x, y, r * 2, 0xffffff, alpha)
    tokens.place(pixelTint(art), x, y, r * 2, relationshipColor(rel), alpha)
    return
  }
  const base = (r * 1.08 * 24) / 11
  tokens.place(BASE_ART.hex, x, y, base, 0xffffff, alpha)
  tokens.place(CITY_ART.ring, x, y, base, relationshipColor(rel), alpha)
  tokens.place(CITY_ART.glyph, x, y, r * 1.2, GLYPH_COLOR, alpha)
}
