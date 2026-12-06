import type { Graphics } from 'pixi.js'
import type { KnownNode, SeenResident } from '@csp/shared-types'
import { FOOTPRINT } from '../building/footprint.js'
import type { PickPreview } from '../pick/pick-preview.js'
import {
  CLOSE_SCALE,
  tileToScreen,
  visibleTiles,
  zoomTier,
  type Camera,
  type Size,
} from './camera.js'
import { artStyle } from './art-style.js'
import { MARKER_RADIUS, emblemRadius, farMarkers, type CityEmblem } from './far.js'
import { pixelCity, pixelTint } from './pixel-art.js'
import type { LabelLayer } from './labels.js'
import type { LandLabel } from './land.js'
import { workSway, type Motion } from './motion.js'
import { BASE_ART, CITY_ART } from './art.js'
import { INK_COLOR, LEADER_COLOR, PAPER_COLOR, ROAD_COLOR, WAYPOINT_COLOR } from './palette.js'
import { PIN_HEIGHT, PIN_RADIUS } from './pins.js'
import { drawPlaces, pickedPlaces } from './places.js'
import { drawPlans, plannedBuilding } from './plans.js'
import { drawMarks, drawPickPreview, type MapMark } from './preview-draw.js'
import { FAR_ROAD_WIDTH, farRoadRuns, type RoadRun } from './roads.js'
import { pickKey, type Point } from './selection.js'
import { shots, type Shot } from './shots.js'
import { structuresOf } from './structures.js'
import { drawNode, drawPatches, drawStructures, tokenRadius } from './structures-draw.js'
import {
  GLYPH_COLOR,
  cityRelationship,
  relationshipColor,
  type BadgeLayer,
  type TokenLayer,
} from './tokens.js'
import { drawUnits, type Spot } from './unit-tokens.js'
import { cityAt, pickUnder, type PickScene } from './map-picks.js'
import { LAST_SEEN_FADE, emblemsOf, lastSeenEmblemsOf, leadersOf, viewerOf } from './viewer.js'
import { selectedWay, wayInView, wayLine } from './way.js'

/** How strongly the hover outline tints what a click would pick, so it shows on its own colour. */
const HOVER_FILL = 0.18

/** The layers over the terrain the overlay draws on (`MapView`), bottom to top. */
export interface OverlayLayers {
  /** Under the tokens: grid, city areas, roads and walls. */
  under: Graphics
  regionNames: LabelLayer
  tokens: TokenLayer
  /** Over the tokens: rings, ways, shots, piles, marks and the hover outline. */
  over: Graphics
  labels: LabelLayer
  badges: BadgeLayer
}

/** What one frame of the overlay is drawn from, besides what a click sees (`PickScene`). */
export interface OverlayFrame extends PickScene {
  /** The residents shown with a ring and their ways. */
  selected: readonly string[]
  /** The city whose emblem shows with a ring in the far tier. */
  selectedCity: string | undefined
  /** What the pick waiting for a tile would do under the pointer. */
  preview: PickPreview | undefined
  marks: readonly MapMark[] | undefined
  land: { labels: readonly LandLabel[]; marks: readonly MapMark[] } | undefined
  /** Where a mouse or pen hovers, to outline what a click there would pick; none while picking. */
  pointer: Point | undefined
  /** The box being dragged to select residents, from where it started to the pointer. */
  box: { from: Point; to: Point } | undefined
  /** The chunks of explored terrain on screen. */
  onScreen: readonly number[]
  /** The known resource nodes of a chunk. */
  nodes: (chunk: number) => readonly KnownNode[] | undefined
  /** A node the Player saw had run dry is gone from their map (`CONTEXT.md`: Running dry). */
  gone: (x: number, y: number) => boolean
  /** Where the tokens are between ticks (`CONTEXT.md`: Motion on the map). */
  motion: Motion
  /** The far tier's road lines, kept while the buildings they were found from stay the same. */
  farRoads: FarRoads
}

/** The far tier's road lines, for the buildings in sight and last seen they were found from. */
export interface FarRoads {
  last?: { buildings: unknown; seen: unknown; runs: RoadRun[] }
}

/**
 * Draws the overlay for the zoom tier of the frame. Returns where each resident's token was drawn
 * (none in the far tier), and whether tokens still on their way ask for another frame.
 */
export function drawOverlay(
  layers: OverlayLayers,
  frame: OverlayFrame,
): { spots?: Map<string, Spot>; again: boolean } {
  const { under, tokens, badges, labels, regionNames, over: g } = layers
  g.clear()
  under.clear()
  tokens.begin()
  badges.begin()
  labels.begin()
  regionNames.begin()
  const tier = zoomTier(frame.cam.scale)
  let drawn: { spots?: Map<string, Spot>; again: boolean } = { again: false }
  if (tier === 'far') drawFar(layers, frame)
  else drawn = drawMiddle(layers, frame)
  if (tier !== 'close') drawLand(layers, frame)
  drawWaypoints(layers, frame)
  if (frame.marks) drawMarks(g, frame.cam, frame.view, frame.mapSize, frame.marks)
  regionNames.end()
  labels.end()
  tokens.end()
  badges.end()
  if (frame.box) {
    const { from, to } = frame.box
    const [x, y] = [Math.min(from.x, to.x), Math.min(from.y, to.y)]
    g.rect(x, y, Math.abs(to.x - from.x), Math.abs(to.y - from.y))
      .fill({ color: LEADER_COLOR, alpha: 0.12 })
      .stroke({ width: 1.5, color: LEADER_COLOR })
  }
  return drawn
}

/**
 * What a click under the hovering pointer would pick, as a key that changes when it does: the
 * city in the far tier, else the pick (`pickKey`). Empty with no pointer.
 */
export function hoverKey(scene: PickScene, pointer: Point | undefined): string {
  if (!pointer) return ''
  return zoomTier(scene.cam.scale) === 'far'
    ? `c:${cityAt(scene, pointer)?.id ?? ''}`
    : pickKey(pickUnder(scene, pointer))
}

/**
 * Far out: the known roads as thin lines, an emblem with a name per city, armies and caravans
 * as small markers, and the picked residents' ways.
 */
function drawFar({ under, tokens, labels, over: g }: OverlayLayers, frame: OverlayFrame) {
  const { cam, view, mapSize, world } = frame
  const seen = world.lastSeen?.buildings
  let farRoads = frame.farRoads.last
  if (farRoads?.buildings !== world.buildings || farRoads.seen !== seen) {
    const known = [...world.buildings, ...(seen ?? [])]
    farRoads = { buildings: world.buildings, seen, runs: farRoadRuns(known, mapSize) }
    frame.farRoads.last = farRoads
  }
  drawFarRoads(under, cam, view, mapSize, farRoads.runs)
  for (const id of frame.selected) {
    const r = world.residents.find((u) => u.id === id)
    if (r) drawPath(g, cam, view, mapSize, r, world.residents)
  }
  for (const m of world.admin?.markers ?? farMarkers(world)) {
    const [sx, sy] = tileToScreen(cam, view, mapSize, m.x + 0.5, m.y + 0.5)
    g.circle(sx, sy, MARKER_RADIUS)
      .fill(relationshipColor(m.rel))
      .stroke({ width: 1.5, color: INK_COLOR })
  }
  // Cities remembered out of sight first, faded, under those in sight.
  const emblems = [
    ...lastSeenEmblemsOf(world).map((e) => ({ ...e, fade: LAST_SEEN_FADE })),
    ...emblemsOf(world).map((e) => ({ ...e, fade: 1 })),
  ]
  const pixel = artStyle() === 'pixel'
  for (const e of emblems) {
    const [sx, sy] = tileToScreen(cam, view, mapSize, e.x + 0.5, e.y + 0.5)
    const r = emblemRadius(e.size, pixel)
    if (sx < -r * 8 || sy < -r * 4 || sx > view.width + r * 8 || sy > view.height + r * 4) continue
    drawEmblem(tokens, sx, sy, r, e, e.fade, pixel)
    labels.place(e.name, sx, sy + r + 12)
    if (e.id === frame.selectedCity)
      g.circle(sx, sy, r + 6).stroke({ width: 2.5, color: PAPER_COLOR })
  }
  // The city a click would pick, outlined in its relationship colour.
  const hovered = frame.pointer && cityAt(frame, frame.pointer)
  if (hovered) {
    const [sx, sy] = tileToScreen(cam, view, mapSize, hovered.x + 0.5, hovered.y + 0.5)
    g.circle(sx, sy, emblemRadius(hovered.size, pixel) + 10).stroke({
      width: 2,
      color: relationshipColor(hovered.rel),
    })
  }
}

/**
 * The land the Player knows (`CONTEXT.md`: Region) at the middle and far tiers: each region's
 * name over a tile of it they explored, and a mark on each pass and land bridge.
 */
function drawLand(
  { regionNames, over: g }: OverlayLayers,
  { cam, view, mapSize, land }: OverlayFrame,
) {
  if (!land) return
  for (const l of land.labels) {
    const [sx, sy] = tileToScreen(cam, view, mapSize, l.x + 0.5, l.y + 0.5)
    if (sx < -200 || sy < -20 || sx > view.width + 200 || sy > view.height + 20) continue
    regionNames.place(l.name, sx, sy)
  }
  drawMarks(g, cam, view, mapSize, land.marks)
}

/**
 * The Player's waypoints (`CONTEXT.md`: Waypoint) at every tier: a pin whose point is on the
 * tile's centre, with the name above it.
 */
function drawWaypoints(
  { labels, over: g }: OverlayLayers,
  { cam, view, mapSize, world }: OverlayFrame,
) {
  for (const w of world.waypoints ?? []) {
    const [sx, sy] = tileToScreen(cam, view, mapSize, w.x + 0.5, w.y + 0.5)
    if (sx < -80 || sy < -8 || sx > view.width + 80 || sy > view.height + 40) continue
    const head = sy - PIN_HEIGHT
    g.poly([sx, sy, sx - PIN_RADIUS * 0.8, head + 2, sx + PIN_RADIUS * 0.8, head + 2])
      .fill(WAYPOINT_COLOR)
      .stroke({ width: 1.5, color: INK_COLOR })
    g.circle(sx, head, PIN_RADIUS).fill(WAYPOINT_COLOR).stroke({ width: 1.5, color: INK_COLOR })
    g.circle(sx, head, PIN_RADIUS * 0.35).fill(INK_COLOR)
    labels.place(w.name, sx, head - PIN_RADIUS - 10)
  }
}

/**
 * Outlines what a click under the hovering pointer would pick (`CONTEXT.md`: Picking on the
 * map), in its relationship colour: the resident's token, each token of a stack, a building's
 * footprint, a carriage's or horse's token, or else the tile. Nothing while a target is picked.
 */
function drawHover(g: Graphics, frame: OverlayFrame) {
  const { pointer, world, cam, view, mapSize, spots: drawnSpots } = frame
  if (!pointer) return
  const pick = pickUnder(frame, pointer)
  const own = relationshipColor('own')
  const ring = (spots: Iterable<Spot | undefined>, color: number) => {
    let any = false
    for (const s of new Set(spots)) {
      if (!s) continue
      g.circle(s.x, s.y, s.r * 1.55)
      any = true
    }
    // A stroke with nothing drawn since the last one paints the last one's shapes again.
    if (any) g.fill({ color, alpha: HOVER_FILL }).stroke({ width: 2, color })
  }
  if (pick.kind !== 'tile') {
    const ids = pick.kind === 'resident' ? [pick.id] : pick.ids
    return ring(
      ids.map((id) => drawnSpots.get(id)),
      own,
    )
  }
  const on = pick.on
  if (on && on.kind !== 'building') return ring([drawnSpots.get(on.id)], own)
  let [x, y, side, color] = [pick.x, pick.y, 1, GLYPH_COLOR]
  if (on) {
    const b = on.building
    const cities = [...world.cities, ...(world.lastSeen?.cities ?? [])]
    const city = cities.find((c) => c.id === b.cityId)
    ;[x, y, side] = [b.x, b.y, FOOTPRINT[b.kind]]
    color = relationshipColor(cityRelationship(city, viewerOf(world)))
  }
  const [sx, sy] = tileToScreen(cam, view, mapSize, x, y)
  const out = Math.max(2, cam.scale * 0.08)
  const w = side * cam.scale
  g.roundRect(sx - out, sy - out, w + 2 * out, w + 2 * out, out)
    .fill({ color, alpha: HOVER_FILL })
    .stroke({ width: 2, color, join: 'round' })
}

/**
 * The middle and close tiers: up close the grid and patches, then nodes, what stands on the land,
 * plans, residents and what is picked.
 */
function drawMiddle(
  { under, tokens, badges, over: g }: OverlayLayers,
  frame: OverlayFrame,
): { spots: Map<string, Spot>; again: boolean } {
  const { cam, view, mapSize, world, motion } = frame
  if (cam.scale >= CLOSE_SCALE) {
    const { x0, y0, x1, y1 } = visibleTiles(cam, view)
    for (let x = x0; x <= x1 + 1; x++) {
      const sx = (x - cam.x) * cam.scale + view.width / 2
      under.moveTo(sx, 0).lineTo(sx, view.height)
    }
    for (let y = y0; y <= y1 + 1; y++) {
      const sy = (y - cam.y) * cam.scale + view.height / 2
      under.moveTo(0, sy).lineTo(view.width, sy)
    }
    under.stroke({ width: 1, color: 0x000000, alpha: 0.12 })
    drawPatches(under, cam, view, world)
  }

  // A node under a building's footprint shows as the building.
  const inSight = structuresOf(world.buildings, mapSize).built
  const seen = world.lastSeen
  const seenBuilt = seen && structuresOf(seen.buildings, mapSize).built
  const built = { has: (key: string) => inSight.has(key) || !!seenBuilt?.has(key) }
  const r = tokenRadius(cam.scale)
  for (const i of frame.onScreen) {
    for (const n of frame.nodes(i) ?? []) {
      if (built.has(`${n.x},${n.y}`) || frame.gone(n.x, n.y)) continue
      const [sx, sy] = tileToScreen(cam, view, mapSize, n.x + 0.5, n.y + 0.5)
      drawNode(tokens, n.kind, sx, sy, r, cam.scale)
    }
  }

  const remembered = world.lastSeen
  if (remembered) {
    const past = { ...world, ...remembered, piles: [] }
    drawStructures(under, g, tokens, cam, view, past, LAST_SEEN_FADE)
  }
  drawStructures(under, g, tokens, cam, view, world)

  // The Player's planned roads, walls and buildings, as ghosts (`CONTEXT.md`: Planned building).
  if (!world.admin) {
    const plans = plannedBuilding(world, frame.selected)
    drawPlans(under, cam, view, mapSize, plans, world.buildings, relationshipColor('own'))
  }
  const now = performance.now()
  // Residents at work sway on their tile; one gliding to the next tile does not.
  const sways = new Map<string, readonly [number, number]>()
  for (const r of world.residents) {
    const sway = workSway(r, now)
    if (sway[0] !== 0 || sway[1] !== 0) sways.set(r.id, sway)
  }
  const spots = drawUnits(
    tokens,
    badges,
    cam,
    view,
    world,
    viewerOf(world),
    leadersOf(world),
    (id, x, y) => {
      const [px, py] = motion.at(id, x, y, now)
      const sway = sways.get(id)
      if (!sway || motion.gliding(id, now)) return [px, py]
      return [px + sway[0], py + sway[1]]
    },
  )
  // Tokens still on their way, and residents at work, ask for another frame.
  const again = motion.moving(now) || sways.size > 0
  // A ring round each selected resident, and the way ahead of each.
  const ids = frame.selected
  let rings = false
  for (const id of ids) {
    const spot = spots.get(id)
    if (!spot) continue
    g.circle(spot.x, spot.y, spot.r * 1.3)
    rings = true
  }
  if (rings) g.stroke({ width: 2.5, color: LEADER_COLOR })
  // Archers shooting, a thin line to whom they shoot at (`CONTEXT.md`: Ranged combat).
  drawShots(g, shots(world.residents, mapSize), spots)
  // What their params and orders point at (`CONTEXT.md`: Places of the picked).
  drawPlaces(g, cam, view, mapSize, pickedPlaces(world, ids), spots)
  for (const id of ids) {
    const selected = world.residents.find((u) => u.id === id)
    if (selected) drawPath(g, cam, view, mapSize, selected, world.residents)
  }
  // What the pick waiting for a tile would do under the pointer (`CONTEXT.md`: Picking a target).
  if (frame.preview) drawPickPreview(g, cam, view, mapSize, frame.preview)
  drawHover(g, { ...frame, spots })
  return { spots, again }
}

/**
 * The selected resident's way ahead, as a line to the target (design: Main Game Screen); a
 * passenger's is the carriage's they are aboard (`selectedWay`). Far out the line is thin and its
 * end a ringed dot, so it reads over the terrain (`CONTEXT.md`: Way on the map).
 */
function drawPath(
  g: Graphics,
  cam: Camera,
  view: Size,
  size: number,
  r: SeenResident,
  residents: readonly SeenResident[],
) {
  const way = selectedWay(r, residents)
  // Drawn wherever the resident is, as long as some of the way shows (they may be off screen).
  if (!way || !wayInView(cam, view, size, r, way)) return
  const { lines, end } = wayLine(cam, view, size, r, way)
  const far = zoomTier(cam.scale) === 'far'
  for (const line of lines) {
    g.moveTo(...line[0]!)
    for (const p of line.slice(1)) g.lineTo(...p)
  }
  if (lines.length > 0)
    g.stroke({ width: far ? 1.5 : 2.5, color: LEADER_COLOR, cap: 'round', join: 'round' })
  if (far)
    g.circle(...end, FAR_WAY_END_RADIUS)
      .fill(LEADER_COLOR)
      .stroke({ width: 1.5, color: PAPER_COLOR })
  else g.circle(...end, 5).fill(LEADER_COLOR)
}

/** The colour of a shot's line: pale, as an arrow in flight. */
const SHOT_COLOR = 0xf2e6c9

/**
 * Each shot as a thin line from the archer to whom they shoot at, both where they stand on screen
 * (`spots`); a shot with either out of view is skipped.
 */
function drawShots(
  g: Graphics,
  list: readonly Shot[],
  spots: ReadonlyMap<string, { x: number; y: number }>,
) {
  let any = false
  for (const s of list) {
    const from = spots.get(s.from)
    const to = spots.get(s.to)
    if (!from || !to) continue
    g.moveTo(from.x, from.y).lineTo(to.x, to.y)
    any = true
  }
  if (any) g.stroke({ width: 1.5, color: SHOT_COLOR, alpha: 0.8, cap: 'round' })
}

/** The end of a way far out: a dot in the way's colour with a white ring, in screen pixels. */
const FAR_WAY_END_RADIUS = 4

/**
 * The far tier's road lines (`CONTEXT.md`: Roads far out): thin, the same width at every far zoom,
 * under the emblems and markers. Runs wholly off screen are skipped.
 */
function drawFarRoads(
  under: Graphics,
  cam: Camera,
  view: Size,
  size: number,
  runs: readonly RoadRun[],
) {
  const pad = FAR_ROAD_WIDTH
  const off = (x0: number, y0: number, x1: number, y1: number) =>
    Math.max(x0, x1) < -pad ||
    Math.max(y0, y1) < -pad ||
    Math.min(x0, x1) > view.width + pad ||
    Math.min(y0, y1) > view.height + pad
  let lines = false
  let dots = false
  for (const r of runs) {
    const [sx, sy] = tileToScreen(cam, view, size, r.x + 0.5, r.y + 0.5)
    const [ex, ey] = [sx + r.dx * r.n * cam.scale, sy + r.dy * r.n * cam.scale]
    if (off(sx, sy, ex, ey)) continue
    if (r.n === 0) {
      under.circle(sx, sy, FAR_ROAD_WIDTH / 2)
      dots = true
    } else {
      under.moveTo(sx, sy).lineTo(ex, ey)
      lines = true
    }
  }
  if (dots) under.fill(ROAD_COLOR)
  if (lines) under.stroke({ width: FAR_ROAD_WIDTH, color: ROAD_COLOR, cap: 'round' })
}
/**
 * A city's emblem in the far tier (ADR 0008): a castle on a dark hex badge with a wide ring, or
 * in the Pixel art style its picture, the frame on its tint layer in the relationship colour.
 */
function drawEmblem(
  tokens: TokenLayer,
  x: number,
  y: number,
  r: number,
  { size, hq, rel }: Pick<CityEmblem, 'size' | 'hq' | 'rel'>,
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
