import type { Graphics } from 'pixi.js'
import type { Building, ResourceKind } from '@csp/shared-types'
import { PATCH_SIZE } from '@csp/balance'
import { patchLeft } from '../building/patch.js'
import { FOOTPRINT } from '../building/footprint.js'
import { isRuin } from '../building/decay.js'
import { isStone } from '../building/building.js'
import { structuresOf } from './structures.js'
import { tileToScreen, zoomTier, type Camera, type Size } from './camera.js'
import {
  CITY_AREA_COLOR,
  INK_COLOR,
  PICKED_OVER_COLOR,
  PILE_COLOR,
  ROAD_COLOR,
  RUIN_TINT,
} from './palette.js'
import { BASE_ART, BUILDING_ART, NODE_ART, paintedBuildingArt } from './art.js'
import {
  GLYPH_COLOR,
  NODE_GLYPH_COLORS,
  cityRelationship,
  realmRelationship,
  relationshipColor,
  type TokenLayer,
  type Tone,
} from './tokens.js'
import type { MapWorld } from './map-world.js'
import { viewerOf } from './viewer.js'
import { roadJoins, roadWidth } from './roads.js'
import {
  drawStoneFrames,
  drawStoneMarks,
  drawWallTiles,
  wallSides,
  type WallTile,
} from './wall-tile.js'
import { artStyle } from './art-style.js'
import {
  PIXEL_PILE,
  ROAD_PIECES,
  pixelBuilding,
  pixelGate,
  pixelNode,
  pixelRoad,
  pixelTint,
  pixelWall,
} from './pixel-art.js'

// What stands on the land at the middle and close tiers (`MapView`): resource nodes, the patches
// gathered bare, city areas, roads, walls, buildings and piles.

/** The band between roads that join corner to corner in pixel art, in the road pieces' colour. */
const PIXEL_ROAD_COLOR = 0xc28569
/** How strongly the owner's colour washes the tile under a wall or gate drawn in pixel art. */
const PIXEL_WALL_WASH = 0.3

/**
 * Token radius at a zoom: up close a building's hex fills its tile (ADR 0008: close tier), further
 * out a little less, but never smaller than readable.
 */
export const tokenRadius = (scale: number) =>
  zoomTier(scale) === 'close' ? scale * 0.48 : Math.max(6.5, scale * 0.42)

/**
 * A building as a token (ADR 0008): a dark hex badge, its ring in the owner's relationship colour
 * and a light glyph. The art's hex has a radius of 11 in its 24-unit box.
 */
function drawBuilding(
  tokens: TokenLayer,
  file: string,
  x: number,
  y: number,
  r: number,
  rel: Tone | undefined,
  alpha = 1,
  glyph = GLYPH_COLOR,
) {
  const base = (r * 1.08 * 24) / 11
  tokens.place(BASE_ART.hex, x, y, base, 0xffffff, alpha)
  tokens.place(BASE_ART.hexRing, x, y, base, relationshipColor(rel), alpha)
  tokens.place(file, x, y, r * 1.2, glyph, alpha)
}
/**
 * A resource node as a token: a dark diamond with the glyph in the node's colour; in the Pixel
 * art style its image over the whole tile, `tile` pixels across.
 */
export function drawNode(
  tokens: TokenLayer,
  kind: ResourceKind,
  x: number,
  y: number,
  r: number,
  tile: number,
) {
  const art = pixelNode(kind)
  if (artStyle() === 'pixel' && tokens.has(art)) {
    tokens.place(art, x, y, tile)
    return
  }
  tokens.place(BASE_ART.diamond, x, y, (r * 24) / 11)
  tokens.place(NODE_ART[kind], x, y, r * 1.15, NODE_GLYPH_COLORS[kind])
}

/**
 * The tiles in sight gathered bare, up close (`CONTEXT.md`: Patch): a wash of bare soil over the
 * tile, the stronger the emptier its patch, so a picked-over tile looks thinned out and one
 * growing back fills in again.
 */
export function drawPatches(under: Graphics, cam: Camera, view: Size, world: MapWorld) {
  const { patches, tick } = world
  if (!patches || patches.length === 0 || tick === undefined) return
  const size = world.map.size
  const tile = cam.scale
  let any = false
  for (const p of patches) {
    const empty = 1 - patchLeft(p, tick) / PATCH_SIZE
    if (empty <= 0) continue
    const [sx, sy] = tileToScreen(cam, view, size, p.x, p.y)
    if (sx < -tile || sy < -tile || sx > view.width || sy > view.height) continue
    under.rect(sx, sy, tile, tile).fill({ color: PICKED_OVER_COLOR, alpha: 0.55 * empty })
    any = true
  }
  if (any) under.stroke({ width: 0, alpha: 0 })
}

/**
 * City areas, roads, walls, buildings and piles, at mid zoom and closer.
 * `under` lies below the tokens, `over` above them. `fade` thins it all out, for what the Player
 * only remembers (`CONTEXT.md`: Last seen). A city in `shut` is drawn as an emblem over its own
 * ground (`map/cities-draw.ts`), so its area is left out.
 */
export function drawStructures(
  under: Graphics,
  over: Graphics,
  tokens: TokenLayer,
  cam: Camera,
  view: Size,
  world: MapWorld,
  fade = 1,
  shut: ReadonlySet<string> = new Set(),
) {
  const { cities, buildings, piles } = world
  const tile = cam.scale
  const size = world.map.size
  const box = (x: number, y: number, inset = 0) => {
    const [sx, sy] = tileToScreen(cam, view, size, x, y)
    return [
      sx + inset * tile,
      sy + inset * tile,
      tile * (1 - 2 * inset),
      tile * (1 - 2 * inset),
    ] as const
  }
  // A fill or stroke with nothing drawn since the last one paints the last one's shapes again
  // (Pixi), so each below only runs when it has shapes of its own.
  // Each city's area, faintly, from the buildings in sight (`CONTEXT.md`: City area).
  const onScreen = ([sx, sy]: readonly number[]) =>
    sx! > -tile && sy! > -tile && sx! < view.width && sy! < view.height
  const structures = structuresOf(buildings, size)
  for (const c of cities) {
    const area = shut.has(c.id) ? undefined : structures.areas.get(c.id)
    if (!area) continue
    // An area off screen is not looked at tile by tile.
    const [ax, ay] = tileToScreen(cam, view, size, area.x, area.y)
    const reach = (area.reach + 1) * tile
    if (ax + reach < 0 || ay + reach < 0 || ax - reach > view.width || ay - reach > view.height)
      continue
    let any = false
    const { tiles } = area
    for (let i = 0; i < tiles.length; i += 2) {
      const b = box(tiles[i]!, tiles[i + 1]!)
      if (onScreen(b)) {
        under.rect(...b)
        any = true
      }
    }
    if (any) under.fill({ color: CITY_AREA_COLOR, alpha: 0.18 * fade })
  }
  // Roads under the buildings, as a wide light band through the middle of the tile joined to the
  // roads next to it (`CONTEXT.md`: Road, ADR 0008); a road site or ruin, and the step onto it,
  // are faint.
  const roads = structures.roads
  const faintRoad = (r: Building) => !!r.site || isRuin(r)
  const roadAt = (x: number, y: number) => roads.get(`${(x + size) % size},${(y + size) % size}`)
  const w = roadWidth(tile)
  const inSight = ([sx, sy]: readonly number[]) =>
    sx! > -tile && sy! > -tile && sx! < view.width + tile && sy! < view.height + tile
  // The Pixel art style (`CONTEXT.md`: Art style) draws what has pixel art with it, and the rest
  // as the Painted style does; Tokens leaves the painted sprites out too.
  const pixel = artStyle() === 'pixel'
  const paintedToo = artStyle() !== 'tokens'
  const has = tokens.has
  // Roads in pixel art are a piece per tile, turned to its neighbours (`pixelRoad`); only joins
  // corner to corner, which the pieces don't have, stay a band.
  const pixelRoads = pixel && ROAD_PIECES.every(has)
  for (const site of [false, true]) {
    const style = {
      color: pixelRoads ? PIXEL_ROAD_COLOR : ROAD_COLOR,
      alpha: (site ? 0.4 : 1) * fade,
    }
    let dots = false
    for (const r of pixelRoads ? [] : roads.values()) {
      const c = centre(cam, view, size, r)
      if (faintRoad(r) === site && inSight(c)) {
        under.circle(c[0], c[1], w / 2)
        dots = true
      }
    }
    if (dots) under.fill(style)
    // Each join once, straight or corner to corner (`roadJoins`); faint if either end is a site.
    let joins = false
    for (const r of roads.values()) {
      const [sx, sy] = centre(cam, view, size, r)
      if (!inSight([sx, sy])) continue
      for (const [dx, dy] of roadJoins(r.x, r.y, (x, y) => !!roadAt(x, y))) {
        if (pixelRoads && (dx === 0 || dy === 0)) continue
        const next = roadAt(r.x + dx, r.y + dy)
        if (next && (faintRoad(r) || faintRoad(next)) === site) {
          under.moveTo(sx, sy).lineTo(sx + dx * tile, sy + dy * tile)
          joins = true
        }
      }
    }
    if (joins) under.stroke({ ...style, width: w })
  }
  for (const r of pixelRoads ? roads.values() : []) {
    const [sx, sy] = centre(cam, view, size, r)
    if (!inSight([sx, sy])) continue
    const art = pixelRoad({
      left: !!roadAt(r.x - 1, r.y),
      right: !!roadAt(r.x + 1, r.y),
      up: !!roadAt(r.x, r.y - 1),
      down: !!roadAt(r.x, r.y + 1),
    })
    tokens.place(art.key, sx, sy, tile, 0xffffff, (faintRoad(r) ? 0.4 : 1) * fade, art.rotation)
  }

  const cityById = new Map(cities.map((c) => [c.id, c]))
  const viewer = viewerOf(world)
  const relOf = (b: Building) =>
    cityRelationship(b.cityId === null ? undefined : cityById.get(b.cityId), viewer)
  const near = (sx: number, sy: number) =>
    sx > -tile * 2 && sy > -tile * 2 && sx < view.width + tile * 2 && sy < view.height + tile * 2

  // Walls and gates as the whole tile in the owner's colour with a darker edge (`CONTEXT.md`:
  // Wall / Gate), drawn in `wall-tile.ts`; a wall site shows faintly.
  const walls = structures.walls
  const wallAt = (x: number, y: number) => walls.has(`${(x + size) % size},${(y + size) % size}`)
  const wallTiles = new Map<string, WallTile[]>()
  const pixelGates = new Set<Building>()
  for (const b of buildings) {
    if (b.kind !== 'wall' && b.kind !== 'gate') continue
    const [sx, sy] = tileToScreen(cam, view, size, b.x, b.y)
    if (!near(sx + tile / 2, sy + tile / 2)) continue
    const sides = wallSides(b.x, b.y, wallAt)
    const ofStone = isStone(b.kind, b.material)
    // A ruined wall or gate is a gap (`CONTEXT.md`: Ruin): only its trace shows.
    const alpha = (b.site ? 0.35 : isRuin(b) ? 0.15 : 1) * fade
    // In pixel art a wall is a piece turned to its neighbours, a gate its image open or closed.
    const art = !pixel
      ? undefined
      : b.kind === 'gate'
        ? { key: pixelGate(ofStone, Boolean(b.closed), sides), rotation: 0 }
        : pixelWall(ofStone, sides)
    const drawn = art !== undefined && has(art.key)
    if (drawn) {
      tokens.place(art.key, sx + tile / 2, sy + tile / 2, tile, 0xffffff, alpha, art.rotation)
      if (b.kind === 'gate') pixelGates.add(b)
    }
    // 1: a stone wall, 2: a stone gate, whose token covers the middle of its tile, 3: drawn in
    // pixel art, with only a wash of the owner's colour under it.
    const look = drawn ? 3 : ofStone ? (b.kind === 'gate' ? 2 : 1) : 0
    const key = `${relationshipColor(relOf(b))},${alpha},${look}`
    const list = wallTiles.get(key) ?? []
    wallTiles.set(key, list)
    list.push({ sx, sy, ...sides })
  }
  for (const [key, list] of wallTiles) {
    const [color, alpha, look] = key.split(',').map(Number) as [number, number, number]
    if (look === 3) {
      drawWallTiles(under, list, tile, color, alpha * PIXEL_WALL_WASH, 0)
      continue
    }
    drawWallTiles(under, list, tile, color, alpha)
    if (look === 1) drawStoneMarks(under, list, tile, alpha)
    if (look === 2) drawStoneFrames(under, list, tile, alpha)
  }

  // Buildings as icon tokens over their footprint (`CONTEXT.md`: Footprint): a plate in the
  // owner's colour under a bigger token in its middle; a gate sits on its wall, smaller, its
  // glyph in the owner's colour while closed. A construction site shows faintly, a ruin faded and
  // greyed (`CONTEXT.md`: Ruin).
  const r = tokenRadius(tile)
  for (const b of buildings) {
    if (b.kind === 'road' || b.kind === 'wall' || pixelGates.has(b)) continue
    const side = FOOTPRINT[b.kind]
    const [sx, sy] = tileToScreen(cam, view, size, b.x, b.y)
    const [cx, cy] = [sx + (side * tile) / 2, sy + (side * tile) / 2]
    if (!near(cx - (side - 1) * tile, cy - (side - 1) * tile) && !near(cx, cy)) continue
    const rel = relOf(b)
    const ruin = isRuin(b)
    const pixelKey = pixel
      ? pixelBuilding(b.kind, Boolean(b.site), isStone(b.kind, b.material))
      : undefined
    const inPixel = pixelKey !== undefined && has(pixelKey)
    const painted = inPixel
      ? pixelKey
      : paintedToo
        ? paintedBuildingArt(b.kind, Boolean(b.site))
        : undefined
    if (painted !== undefined) {
      // Painted or pixel art (`docs/art.md`): the building, or its site, filling its whole
      // footprint over a plate in the owner's colour; in pixel art, what is on the tint layer in
      // that colour too.
      under
        .rect(sx, sy, side * tile, side * tile)
        .fill({ color: relationshipColor(rel), alpha: 0.18 * fade })
        .stroke({ width: 1.5, color: relationshipColor(rel), alpha: 0.8 * fade })
      const alpha = (ruin ? 0.6 : 1) * fade
      tokens.place(painted, cx, cy, side * tile, ruin ? RUIN_TINT : 0xffffff, alpha)
      if (inPixel)
        tokens.place(pixelTint(painted), cx, cy, side * tile, relationshipColor(rel), alpha)
      continue
    }
    const alpha = (b.site ? 0.45 : ruin ? 0.3 : 1) * fade
    if (side > 1) {
      const inset = tile * 0.08
      under
        .rect(sx + inset, sy + inset, side * tile - 2 * inset, side * tile - 2 * inset)
        .fill({ color: relationshipColor(rel), alpha: 0.14 * alpha })
        .stroke({ width: 1, color: relationshipColor(rel), alpha: 0.5 * alpha })
      drawBuilding(tokens, BUILDING_ART[b.kind], cx, cy, tokenRadius(tile * 2), rel, alpha)
      continue
    }
    if (b.kind === 'gate')
      drawBuilding(
        tokens,
        BUILDING_ART.gate,
        cx,
        cy,
        r * 0.75,
        rel,
        alpha,
        b.closed ? relationshipColor(rel) : GLYPH_COLOR,
      )
    else drawBuilding(tokens, BUILDING_ART[b.kind], cx, cy, r, rel, alpha)
  }
  // An occupied town hall flies a small flag in the occupier's colour in its top right corner
  // (`CONTEXT.md`: Occupying a town hall), so it shows without opening its card. Only while the
  // hall is in sight: the server sends no occupation otherwise.
  for (const b of buildings) {
    if (b.kind !== 'townHall' || b.cityId === null) continue
    const occupier = cityById.get(b.cityId)?.occupation?.realmId
    if (!occupier) continue
    const side = FOOTPRINT[b.kind]
    const [sx, sy] = tileToScreen(cam, view, size, b.x, b.y)
    const h = Math.max(14, tile * 0.7)
    const inset = Math.max(2, tile * 0.1)
    const [px, py] = [sx + side * tile - h * 0.6 - inset, sy + inset]
    if (!near(px, py)) continue
    const occupierCity = cityById.get(occupier)
    const color = relationshipColor(
      occupierCity ? cityRelationship(occupierCity, viewer) : realmRelationship(occupier, viewer),
    )
    drawFlag(over, px, py, h, color, fade)
  }
  for (const p of piles) {
    // A small heap in the tile's lower corner, so a building on the tile still shows.
    const [sx, sy] = tileToScreen(cam, view, size, p.x, p.y)
    if (pixel && has(PIXEL_PILE)) {
      tokens.place(PIXEL_PILE, sx + tile * 0.72, sy + tile * 0.72, tile * 0.55)
      continue
    }
    over
      .poly([
        sx + tile * 0.55,
        sy + tile * 0.92,
        sx + tile * 0.92,
        sy + tile * 0.92,
        sx + tile * 0.735,
        sy + tile * 0.6,
      ])
      .fill(PILE_COLOR)
      .stroke({ width: 1, color: 0x4f3a22 })
  }
}

/** An occupier's flag `h` pixels high, the foot of its pole `h` below (x, y). */
export function drawFlag(g: Graphics, x: number, y: number, h: number, color: number, fade = 1) {
  g.moveTo(x, y)
    .lineTo(x, y + h)
    .stroke({ width: Math.max(1.5, h * 0.085), color: INK_COLOR, alpha: fade })
  g.poly([x, y, x + h * 0.6, y + h * 0.22, x, y + h * 0.44])
    .fill({ color, alpha: fade })
    .stroke({ width: 1, color: INK_COLOR, alpha: fade })
}

const centre = (cam: Camera, view: Size, size: number, e: { x: number; y: number }) =>
  tileToScreen(cam, view, size, e.x + 0.5, e.y + 0.5)
