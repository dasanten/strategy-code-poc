import { useEffect, useRef, useState } from 'react'
import { Application, Graphics, TilingSprite } from 'pixi.js'
import { CHUNK_SIZE, UNEXPLORED } from '@csp/shared-types'
import type { KnownNode } from '@csp/shared-types'
import { chunksAcross, wrap } from '../world/terrain.js'
import {
  centreBeside,
  clampScale,
  screenToTile,
  tileToScreen,
  visibleChunks,
  zoomAt,
  zoomTier,
  type Camera,
  type Covered,
  type Size,
} from '../map/camera.js'
import { ChunkStore, chunkByChunk, exploredChunkBatches, type ChunkSource } from '../map/chunks.js'
import { cachedSource, countsAt, openTerrainCache } from '../map/terrain-cache.js'
import { TerrainLayer } from '../map/terrain-layer.js'
import { CoarseLayer, type LevelChunk } from '../map/coarse-layer.js'
import {
  coarserCover,
  levelChunkToScreen,
  levelForScale,
  visibleLevelChunks,
} from '../map/levels.js'
import { holderAt, holderLabel, regionLook, type RegionState } from '../map/region.js'
import { RegionLayer, pixelTexture } from '../map/region-layer.js'
import { minimapOpenAtStart, rememberMinimapOpen } from '../map/minimap.js'
import { MinimapPainter } from '../map/minimap-draw.js'
import type { Hover } from '../map/legend.js'
import { PHONE_QUERY } from './sheet-view.js'
import { LOADING_COLOR, NODE_NAMES, TERRAIN_NAMES, VOID_COLOR } from '../map/palette.js'
import { LabelLayer } from '../map/labels.js'
import type { LandLabel } from '../map/land.js'
import { destroyAtlas, loadAtlas, type Atlas } from '../map/atlas.js'
import { BadgeLayer, TokenLayer } from '../map/tokens.js'
import type { MapWorld } from '../map/map-world.js'
import { Motion, motionTokens } from '../map/motion.js'
import { overviewPixels, overviewSide, overviewTerrainAt } from '../map/overview.js'
import { caravanAt, caravanParts } from '../trade/caravans.js'
import type { Spot } from '../map/unit-tokens.js'
import { onArtStyle } from '../map/art-style.js'
import type { MapMark } from '../map/preview-draw.js'
import type { PickPreview } from '../pick/pick-preview.js'
import type { Point } from '../map/selection.js'
import type { ControlMode } from '../realm/control-mode.js'
import { drawOverlay, hoverKey, type FarRoads, type OverlayLayers } from '../map/overlay-draw.js'
import { pickedTile, type PickScene } from '../map/map-picks.js'
import { mapInput, type MapInputProps } from '../map/map-input.js'
import { homeCentre } from '../map/viewer.js'
import { CityHold, inReachBox } from '../map/city-hold.js'
import { overviewOf } from '../map/city-reach.js'
import { MapDock, type MapMode } from './MapDock.js'

/** No residents selected. */
const NONE: readonly string[] = []

/** Region names' text size in pixels, larger than a city's name; they keep it at every zoom. */
const REGION_LABEL_SIZE = 16

/** Starting zoom, in screen pixels per tile. */
const START_SCALE = 12

/**
 * The world map (T1.5): explored terrain loaded in chunks as the view needs them, painted per
 * chunk with its terrain marks (`map/terrain-layer.ts`) and drawn only while on screen. Zoomed out
 * it draws only terrain; closer in it adds resource nodes and residents, and up close the tile
 * grid.
 * Drag or swipe to pan; wheel, pinch or the buttons to zoom. A long-press does what right-click
 * does, and the Select button makes a drag box residents (T33.5).
 * The admin map (`world.admin`) draws the whole world the same way, coloured by Organization, with
 * its far tier from the terrain overview and territory only when toggled on.
 * Territory fills the far tier and shows as borders nearer in (`regionLook`). Bottom right a
 * minimap shows the Player's explored terrain; the legend and the minimap fold to buttons. The
 * Player's waypoints show at every tier and on the minimap (`CONTEXT.md`: Waypoint).
 */
export function MapView({
  world,
  selectedIds = NONE,
  onSelect,
  onSelectMany,
  onSelectTile,
  selectedCityId,
  onSelectCity,
  cityView,
  onLeaveCity,
  picking = false,
  onPickTile,
  preview,
  marks,
  land,
  onPointerTile,
  onNodesLoaded,
  onTerrainLoaded,
  focus,
  terrainPath,
  keepTerrainFor,
  start,
  onView,
  newRealm = false,
  controlMode = 'unit',
}: {
  world: MapWorld
  /** The residents shown with a ring; the way ahead shows when there is just one. */
  selectedIds?: readonly string[]
  /** Called with a resident of the Player's realm clicked on the map. */
  onSelect?: (id: string) => void
  /**
   * Called with several of the Player's residents picked at once: the ones boxed by a drag with
   * Shift held (or in box mode), or the selection with one Shift-clicked added or taken out.
   * Without it the map selects one at a time.
   */
  onSelectMany?: (ids: string[]) => void
  /** Called with a tile clicked where there is no resident of the Player's realm. */
  onSelectTile?: (x: number, y: number) => void
  /** The city whose emblem shows with a ring, if any. */
  selectedCityId?: string
  /** Called with a city clicked: its emblem, or nearer in anywhere in its reach. */
  onSelectCity?: (id: string) => void
  /**
   * The city whose view the Player is in (`CONTEXT.md`: City view): drawn in full, and the map is
   * held to its reach. None is the overview, which comes back to where it was.
   */
  cityView?: string
  /** Called when the Player zooms out of the city view, or picks land beyond it on the minimap. */
  onLeaveCity?: () => void
  /** Waiting for a tile: the next click picks one instead of selecting. */
  picking?: boolean
  /**
   * Called with a tile picked by click (while `picking`) or by right-click or long-press; a click
   * while picking says whether it was a finger's tap, a right-click or long-press where in the
   * window it was pressed (`pressed`), for a menu there.
   */
  onPickTile?: (
    x: number,
    y: number,
    tap?: { touch: boolean },
    pressed?: { x: number; y: number },
  ) => void
  /** What the pick waiting for a tile would do there, drawn while `picking` (`pickPreview`). */
  preview?: PickPreview
  /** Spots marked on the map at every zoom, such as the admin map's passes and land bridges. */
  marks?: readonly MapMark[]
  /**
   * The land the Player knows (`CONTEXT.md`: Region), shown at the middle and far zoom: the names
   * of the regions they explored part of, and a mark on each pass and land bridge they explored.
   */
  land?: { labels: readonly LandLabel[]; marks: readonly MapMark[] }
  /** Called while `picking` with the tile a mouse or pen hovers over, undefined once off the map. */
  onPointerTile?: (tile: { x: number; y: number } | undefined) => void
  /** Called with a lookup of known resource nodes by tile, and again whenever more load. */
  onNodesLoaded?: (nodeAt: (x: number, y: number) => KnownNode | undefined) => void
  /** Called as terrain chunks load, with a lookup of a tile's explored terrain. */
  onTerrainLoaded?: (terrainAt: (x: number, y: number) => number | undefined) => void
  /**
   * A tile to centre the view on, such as a place named in the realm log, and the zoom to show it
   * at (the zoom in place if none); a new object each time. `cover` is how much of the map the
   * open sidebar tab and the dock cover, to centre the tile between them. `zoom` picks the
   * zoom from the one now, in place of `scale`.
   */
  focus?: {
    x: number
    y: number
    scale?: number
    zoom?: (scale: number) => number
    cover?: Covered
  }
  /** Where terrain chunks load from; the Player's explored terrain by default. */
  terrainPath?: (cx: number, cy: number) => string
  /**
   * Whose explored terrain the browser keeps between visits (ADR 0034): the Player in the world
   * of that seed. None keeps nothing (the admin map).
   */
  keepTerrainFor?: { seed: number; player: string }
  /** Where the view starts, instead of the home city at the starting zoom. */
  start?: Camera
  /** Called with the camera and the screen's size whenever the view moves or resizes. */
  onView?: (cam: Camera, view: Size) => void
  /** The Player's realm is new (`isNewRealm`): the legend opens unless they folded it here. */
  newRealm?: boolean
  /**
   * The control mode (`CONTEXT.md`: Control mode): in realm control mode a click picks a
   * building or the tile, never a resident (`controlPickAt`). Leave `onSelectMany` out there too,
   * so a drag picks no group.
   */
  controlMode?: ControlMode
}) {
  const hostRef = useRef<HTMLDivElement>(null)
  const worldRef = useRef(world)
  const selectedRef = useRef(selectedIds)
  // What a click calls (`map/map-input.ts`).
  const inputPropsRef = useRef<MapInputProps>({})
  inputPropsRef.current = { onSelect, onSelectMany, onSelectTile, onSelectCity, onPickTile }
  const selectedCityRef = useRef(selectedCityId)
  const cityViewRef = useRef(cityView)
  const onLeaveCityRef = useRef(onLeaveCity)
  onLeaveCityRef.current = onLeaveCity
  const controlModeRef = useRef(controlMode)
  controlModeRef.current = controlMode
  const pickingRef = useRef(picking)
  pickingRef.current = picking
  const previewRef = useRef(preview)
  const marksRef = useRef(marks)
  const landRef = useRef(land)
  const onPointerTileRef = useRef(onPointerTile)
  onPointerTileRef.current = onPointerTile
  const onNodesLoadedRef = useRef(onNodesLoaded)
  onNodesLoadedRef.current = onNodesLoaded
  const onTerrainLoadedRef = useRef(onTerrainLoaded)
  onTerrainLoadedRef.current = onTerrainLoaded
  const onViewRef = useRef(onView)
  onViewRef.current = onView
  const startRef = useRef(start)
  const terrainPathRef = useRef(terrainPath)
  const keepTerrainForRef = useRef(keepTerrainFor)
  const overviewRef = useRef<(overview: Uint8Array | null) => void>(() => {})
  const redrawRef = useRef<() => void>(() => {})
  // The art style (`CONTEXT.md`: Art style): picked in the legend, the map drawn again at once.
  useEffect(() => onArtStyle(() => redrawRef.current()), [])
  const motionRef = useRef<(world: MapWorld) => void>(() => {})
  const forgetRef = useRef<(chunks: readonly number[]) => void>(() => {})
  /** Hands the known nodes to `onNodesLoaded` again, once the Player learns some are gone. */
  const nodesAgainRef = useRef<() => void>(() => {})
  const regionRef = useRef<(region: RegionState | null) => void>(() => {})
  const controlsRef = useRef<{
    zoom(factor: number): void
    centre(): void
    /** Goes into the city view of `cityViewRef`, or back out to the overview. */
    changeView(): void
    goTo(x: number, y: number, scale?: number | ((now: number) => number), cover?: Covered): void
  } | null>(null)
  const [hover, setHover] = useState<Hover | null>(null)
  const [scale, setScale] = useState(START_SCALE)
  const [mode, setMode] = useState<MapMode>('terrain')
  const modeRef = useRef(mode)
  // Box mode: a drag boxes residents instead of panning, for pointers with no Shift key.
  const [boxMode, setBoxMode] = useState(false)
  const boxModeRef = useRef(boxMode)
  boxModeRef.current = boxMode
  // Explored terrain on screen is still on its way: the readout says so in its place.
  const [loading, setLoading] = useState(false)
  const mapSize = world.map.size
  const admin = world.admin !== undefined
  // The minimap starts folded on a phone; the admin map, the whole world at once, has none.
  const [minimapOpen, setMinimapOpen] = useState(() =>
    minimapOpenAtStart(window.matchMedia?.(PHONE_QUERY).matches ?? false),
  )
  const minimapRef = useRef<HTMLCanvasElement>(null)
  const minimapOpenRef = useRef(minimapOpen)
  const minimapAtRef = useRef<(px: number, py: number) => void>(() => {})

  useEffect(() => {
    modeRef.current = mode
    redrawRef.current()
  }, [mode])

  useEffect(() => {
    minimapOpenRef.current = minimapOpen
    redrawRef.current()
  }, [minimapOpen])

  // Before the focus, which is a place in the view gone to.
  useEffect(() => {
    if (cityViewRef.current === cityView) return
    cityViewRef.current = cityView
    controlsRef.current?.changeView()
  }, [cityView])

  useEffect(() => {
    if (focus) controlsRef.current?.goTo(focus.x, focus.y, focus.zoom ?? focus.scale, focus.cover)
  }, [focus])

  // The Region map changes once a game hour, and where explored terrain grows.
  useEffect(() => regionRef.current(world.region), [world.region])

  // The admin map's far terrain, once it has loaded.
  const overview = world.admin?.overview ?? null
  useEffect(() => overviewRef.current(overview), [overview])

  // What is in sight changes every tick; the scene reads the latest through the ref.
  useEffect(() => {
    selectedRef.current = selectedIds
    redrawRef.current()
  }, [selectedIds])

  useEffect(() => {
    selectedCityRef.current = selectedCityId
    redrawRef.current()
  }, [selectedCityId])

  useEffect(() => {
    previewRef.current = picking ? preview : undefined
    redrawRef.current()
  }, [preview, picking])

  useEffect(() => {
    marksRef.current = marks
    redrawRef.current()
  }, [marks])

  useEffect(() => {
    landRef.current = land
    redrawRef.current()
  }, [land])

  useEffect(() => {
    const goneBefore = worldRef.current.goneNodes
    worldRef.current = world
    if (world.goneNodes !== goneBefore) nodesAgainRef.current()
    if (world.grownChunks.length > 0) forgetRef.current(world.grownChunks)
    motionRef.current(world)
    redrawRef.current()
  }, [world])

  useEffect(() => {
    const host = hostRef.current!
    const across = chunksAcross(mapSize)
    const app = new Application()
    const nodes: KnownNode[][] = []
    // A node the Player saw had run dry is gone from their map (`CONTEXT.md`: Running dry).
    const gone = (x: number, y: number) => !!worldRef.current.goneNodes?.has(`${x},${y}`)
    const nodeAt = (x: number, y: number) =>
      gone(x, y)
        ? undefined
        : nodes[Math.floor(y / CHUNK_SIZE) * across + Math.floor(x / CHUNK_SIZE)]?.find(
            (n) => n.x === x && n.y === y,
          )
    nodesAgainRef.current = () => onNodesLoadedRef.current?.((x, y) => nodeAt(x, y))
    const terrainLayer = new TerrainLayer(mapSize, (i) => worldRef.current.exploredChunks.has(i))
    // Explored chunks on screen that haven't loaded yet, a neutral grey so they don't read as
    // unexplored.
    const waiting = new Graphics()
    // The Region map: territory over the terrain, or nearer in only its borders.
    const region = new RegionLayer(mapSize)
    // The admin map's far terrain: the overview, repeated so the map's sides join.
    let overviewSprite: TilingSprite | undefined
    // The far tier's road lines, for the buildings in sight and last seen they were found from.
    const farRoads: FarRoads = {}
    // Under the tokens: grid, city areas, roads and walls; over them: piles, carts and residents.
    const layers: OverlayLayers = {
      under: new Graphics(),
      // The names of the regions the Player knows, under the tokens and the other labels.
      regionNames: new LabelLayer({ size: REGION_LABEL_SIZE, pill: false, italic: true }),
      tokens: new TokenLayer(),
      over: new Graphics(),
      labels: new LabelLayer(),
      badges: new BadgeLayer(),
    }
    let atlas: Atlas | undefined
    // Where each resident's token was drawn last frame; up close each has its own figure.
    let drawnSpots = new Map<string, Spot>()
    // Where the tokens are between ticks (`CONTEXT.md`: Motion on the map).
    const motion = new Motion()
    // Where a mouse or pen hovers, to outline what a click there would pick (a touch never hovers),
    // and what that was when last drawn.
    let pointer: Point | undefined
    let hovered = ''
    // Until the canvas is set up, a city view entered at once is sized by what will hold it.
    const size = (): Size => {
      const { width, height } = ready ? app.screen : host.getBoundingClientRect()
      return { width, height }
    }
    let cam: Camera = startRef.current ?? { ...homeCentre(worldRef.current), scale: START_SCALE }
    // Where the overview was when the Player went into a city view, to come back to.
    let overviewCam: Camera | undefined
    const hold = new CityHold()
    /** What the map is held to while in a city view. */
    const heldTo = () => {
      const city = cityViewRef.current
      if (city === undefined) return undefined
      return overviewOf(worldRef.current, selectedRef.current, city).reachBox(city)
    }
    let disposed = false
    let ready = false
    let frame = 0

    // The terrain this browser kept for the Player, used where it is at the count of explored
    // tiles the chunk has now (ADR 0034). The counts of a level are worked out again when the
    // Player's counts change.
    let counts: {
      from?: ReadonlyMap<number, number>
      levels: Map<number, ReadonlyMap<number, number>>
    } = { levels: new Map() }
    const countOf = (i: number, level: number) => {
      const all = worldRef.current.exploredCounts
      if (!all) return undefined
      if (counts.from !== all) counts = { from: all, levels: new Map() }
      let at = counts.levels.get(level)
      if (!at) counts.levels.set(level, (at = countsAt(all, across, level)))
      return at.get(i)
    }
    const keptTerrain = (source: ChunkSource): ChunkSource => {
      const keep = keepTerrainForRef.current
      if (!keep) return source
      return cachedSource(source, openTerrainCache(keep.seed, keep.player), countOf)
    }

    const store = new ChunkStore(
      () => worldRef.current.exploredChunks,
      across,
      (chunk, level) => {
        // Coarse chunks are drawn zoomed out (ADR 0034) and on the minimap.
        minimap.loaded(level)
        if (level !== 0) {
          coarseLayer.set(chunk, level)
          redraw()
          return
        }
        terrainLayer.set(chunk)
        nodes[chunk.cy * across + chunk.cx] = chunk.nodes
        onNodesLoadedRef.current?.((x, y) => nodeAt(x, y))
        onTerrainLoadedRef.current?.(
          (x, y) =>
            store.get(Math.floor(y / CHUNK_SIZE) * across + Math.floor(x / CHUNK_SIZE))?.tiles[
              (y % CHUNK_SIZE) * CHUNK_SIZE + (x % CHUNK_SIZE)
            ],
        )
        redraw()
      },
      terrainPathRef.current
        ? chunkByChunk(terrainPathRef.current, across)
        : keptTerrain(exploredChunkBatches()),
    )
    // Zoomed out, the coarse levels of explored terrain, under the full-detail chunks (ADR 0034).
    const coarseLayer = new CoarseLayer(mapSize, (i, level) => store.get(i, level))
    // The minimap's picture, from the level of explored terrain that fits its frame.
    const minimap = new MinimapPainter(mapSize, (i, level) => store.get(i, level))

    function redraw() {
      if (!ready || frame) return
      frame = requestAnimationFrame(() => {
        frame = 0
        if (!disposed) draw()
      })
    }
    redrawRef.current = redraw
    forgetRef.current = (chunks) => store.forget(chunks)
    motionRef.current = (w) => motion.update(motionTokens(w), performance.now())
    motionRef.current(worldRef.current)

    /** Redraws the Region map's chunks that changed, or all of them. */
    function updateRegion(state: RegionState | null) {
      if (!ready) return
      region.update(state)
      redraw()
    }
    regionRef.current = updateRegion

    /** Shows the admin map's overview, or drops it. */
    function updateOverview(overview: Uint8Array | null) {
      if (!ready) return
      if (overviewSprite) {
        overviewSprite.texture.destroy(true)
        overviewSprite.destroy()
        overviewSprite = undefined
      }
      if (overview) {
        const side = overviewSide(overview)
        const texture = pixelTexture(overviewPixels(overview), side)
        texture.source.scaleMode = 'linear'
        overviewSprite = new TilingSprite({ texture })
        app.stage.addChildAt(overviewSprite, app.stage.getChildIndex(terrainLayer.container))
      }
      redraw()
    }
    overviewRef.current = updateOverview

    function draw() {
      const view = size()
      const far = zoomTier(cam.scale) === 'far'
      const admin = worldRef.current.admin
      // Only chunks on screen are drawn, each at its copy nearest the view's centre (the map's
      // sides join); nearer chunks are loaded first. Zoomed out, a coarse level of explored
      // terrain is drawn instead (ADR 0034), so a frame costs about the same at any zoom. The
      // admin map's far tier draws the overview instead, and it loads level 0 only.
      const fromOverview = far && admin !== undefined
      const level = admin ? 0 : levelForScale(cam.scale)
      const onScreen = fromOverview || level > 0 ? [] : visibleChunks(cam, view, mapSize)
      const coarseOnScreen = level > 0 ? visibleLevelChunks(cam, view, mapSize, level) : []
      const shown = new Set(onScreen)
      // Far out, territory fills (ADR 0008: far tier), nearer in only its borders show; on the
      // admin map only when toggled.
      const look = regionLook(
        zoomTier(cam.scale),
        modeRef.current === 'region',
        admin !== undefined,
      )
      region.fill.visible = look === 'fill'
      region.drawBorders(worldRef.current.region, look === 'borders' ? onScreen : [], cam, view)
      terrainLayer.container.visible = !fromOverview
      coarseLayer.container.visible = !fromOverview
      if (overviewSprite) {
        overviewSprite.visible = fromOverview
        if (fromOverview) placeOverview(overviewSprite, view)
      }
      // Terrain whose edges still wait to be redone asks for another frame.
      if (!fromOverview && terrainLayer.draw(cam, view, shown)) redraw()
      region.placeFill(cam, view)
      // The minimap's chunks load after those on screen, at the level that fits its frame
      // (ADR 0034): about one request, however much is explored.
      const forMinimap = minimapOpenRef.current && !admin ? [minimap.plan(worldRef.current)] : []
      const here = level > 0 ? [{ level, indices: coarseOnScreen }] : []
      store.want(onScreen, { cx: cam.x / CHUNK_SIZE, cy: cam.y / CHUNK_SIZE }, [
        ...here,
        ...forMinimap,
      ])
      // Chunks on screen still loading, or loaded and still to be painted (ADR 0034): a coarser
      // chunk already loaded shows under them, so there is no hole; failing that, grey.
      const notHere = level > 0 ? store.waiting(coarseOnScreen, level) : store.waiting(onScreen)
      const unpainted =
        level > 0
          ? coarseLayer
              .unpainted(coarseOnScreen.map((index) => ({ level, index })))
              .map((c) => c.index)
          : terrainLayer.unpainted(onScreen)
      const covers = new Map<string, LevelChunk>()
      const grey: number[] = []
      for (const i of [...notHere, ...unpainted]) {
        const cover = coarserCover(mapSize, level, i, (j, k) => store.get(j, k) !== undefined)
        if (cover) covers.set(`${cover.level}:${cover.index}`, cover)
        else grey.push(i)
      }
      const coarse: LevelChunk[] = [
        ...covers.values(),
        ...coarseOnScreen.map((index) => ({ level, index })),
      ]
      if (coarseLayer.draw(cam, view, fromOverview ? [] : coarse)) redraw()
      waiting.clear()
      for (const i of grey) {
        const r = levelChunkToScreen(cam, view, mapSize, level, i)
        waiting.rect(r.x, r.y, r.width, r.height)
      }
      if (grey.length > 0) waiting.fill(LOADING_COLOR)
      setLoading(notHere.length > 0)
      const drawn = drawOverlay(layers, {
        ...scene(view),
        onScreen,
        selectedCity: selectedCityRef.current,
        preview: previewRef.current,
        marks: marksRef.current,
        land: landRef.current,
        pointer: pickingRef.current ? undefined : pointer,
        box: input.box,
        nodes: (i) => nodes[i],
        gone,
        motion,
        farRoads,
      })
      if (drawn.spots) drawnSpots = drawn.spots
      if (drawn.again) redraw()
      minimap.draw(minimapRef.current, worldRef.current, cam, view)
    }

    minimapAtRef.current = (px, py) => {
      const t = minimap.tileAt(px, py)
      if (!t) return
      const at = { x: t.x + 0.5, y: t.y + 0.5 }
      const box = heldTo()
      if (!box || inReachBox(box, mapSize, at)) return setCam({ ...cam, ...at })
      overviewCam = { ...(overviewCam ?? cam), ...at }
      onLeaveCityRef.current?.()
    }

    /** The overview fills the screen, its map's top left corner where tile (0, 0) appears. */
    function placeOverview(sprite: TilingSprite, view: Size) {
      const side = sprite.texture.width
      sprite.width = view.width
      sprite.height = view.height
      // Stretched to the map, so a map whose size isn't a multiple of the scale still joins.
      sprite.tileScale.set((cam.scale * mapSize) / side)
      const [ox, oy] = tileToScreen(cam, view, mapSize, 0, 0)
      sprite.tilePosition.set(ox, oy)
    }

    /** The map as a click on it sees it now (`map/map-picks.ts`). */
    const scene = (view = size()): PickScene => ({
      cam,
      view,
      mapSize,
      world: worldRef.current,
      spots: drawnSpots,
      controlMode: controlModeRef.current,
      selected: selectedRef.current,
      city: cityViewRef.current,
    })

    function setCam(next: Camera) {
      const box = heldTo()
      const to = box ? hold.move(cam, next, box, size(), mapSize) : next
      if (to === 'leave') return onLeaveCityRef.current?.()
      cam = to
      setScale(to.scale)
      onViewRef.current?.(cam, size())
      redraw()
    }

    function hoverAt(sx: number, sy: number) {
      const [tx, ty] = screenToTile(cam, size(), mapSize, sx, sy).map(Math.floor) as [
        number,
        number,
      ]
      const chunk = store.get(Math.floor(ty / CHUNK_SIZE) * across + Math.floor(tx / CHUNK_SIZE))
      const byte = chunk?.tiles[(ty % CHUNK_SIZE) * CHUNK_SIZE + (tx % CHUNK_SIZE)]
      const node = gone(tx, ty) ? undefined : chunk?.nodes.find((n) => n.x === tx && n.y === ty)
      const [wx, wy] = [wrap(tx, mapSize), wrap(ty, mapSize)]
      // On the admin map, where far out no chunks load, the overview tells the terrain.
      const overview = worldRef.current.admin?.overview
      const terrain = byte ?? (overview ? overviewTerrainAt(overview, wx, wy) : undefined)
      const explored = terrain !== undefined && terrain !== UNEXPLORED
      setHover({
        x: tx,
        y: ty,
        terrain: terrain === undefined ? 'Unexplored' : (TERRAIN_NAMES[terrain] ?? '?'),
        node: node && NODE_NAMES[node.kind],
        holder: explored
          ? holderLabel(holderAt(worldRef.current.region, mapSize, wx, wy))
          : undefined,
        caravan: caravanAt(caravanParts(worldRef.current.caravans), worldRef.current, wx, wy),
        trader: caravanAt(caravanParts(worldRef.current.traders), worldRef.current, wx, wy),
      })
      pointer = { x: sx, y: sy }
      updateHover()
      pointTo(pickingRef.current ? pickedTile(scene(), sx, sy, wx, wy) : undefined)
    }

    // The tile last said to be under the hovering pointer while picking (`onPointerTile`).
    let pointedAt = ''
    function pointTo(tile: { x: number; y: number } | undefined) {
      const key = tile ? `${tile.x},${tile.y}` : ''
      if (key === pointedAt) return
      pointedAt = key
      onPointerTileRef.current?.(tile)
    }

    /** Redraws the hover outline when what a click under the pointer would pick changed. */
    function updateHover() {
      const key = hoverKey(scene(), pickingRef.current ? undefined : pointer)
      if (key === hovered) return
      hovered = key
      redraw()
    }

    const input = mapInput({
      mapSize,
      canvas: () => app.canvas,
      cam: () => cam,
      setCam,
      size,
      redraw,
      scene: () => scene(),
      hoverAt,
      unhover: () => {
        pointer = undefined
        updateHover()
      },
      picking: () => pickingRef.current,
      boxMode: () => boxModeRef.current,
      selected: () => selectedRef.current,
      props: () => inputPropsRef.current,
    })

    controlsRef.current = {
      zoom: (factor) => {
        const view = size()
        setCam(zoomAt(cam, view, mapSize, factor, view.width / 2, view.height / 2))
      },
      centre: () => {
        const box = heldTo()
        setCam({
          ...cam,
          ...(box ? { x: box.x + 0.5, y: box.y + 0.5 } : homeCentre(worldRef.current)),
        })
      },
      changeView: () => {
        if (cityViewRef.current !== undefined) {
          overviewCam ??= cam
          const box = heldTo()
          // Going in from further out is no zooming out of it.
          return setCam(box ? hold.held(cam, box, size(), mapSize) : cam)
        }
        setCam(overviewCam ?? cam)
        overviewCam = undefined
      },
      goTo: (x, y, scale, cover = { left: 0, right: 0 }) =>
        setCam(
          centreBeside(
            x,
            y,
            cover,
            scale === undefined
              ? cam.scale
              : clampScale(typeof scale === 'function' ? scale(cam.scale) : scale, mapSize, size()),
            mapSize,
          ),
        ),
    }

    void app.init({ resizeTo: host, background: VOID_COLOR, antialias: true }).then(() => {
      if (disposed) {
        app.destroy(true)
        return
      }
      host.appendChild(app.canvas)
      app.canvas.style.touchAction = 'none'
      app.canvas.addEventListener('pointerdown', input.onDown)
      app.canvas.addEventListener('pointermove', input.onMove)
      app.canvas.addEventListener('pointerup', input.onUp)
      app.canvas.addEventListener('pointercancel', input.onUp)
      app.canvas.addEventListener('lostpointercapture', input.onUp)
      app.canvas.addEventListener('pointerleave', () => {
        setHover(null)
        pointTo(undefined)
        pointer = undefined
        updateHover()
      })
      app.canvas.addEventListener('wheel', input.onWheel, { passive: false })
      app.canvas.addEventListener('contextmenu', (e) => e.preventDefault())
      app.renderer.on('resize', () => {
        const box = heldTo()
        if (box) cam = hold.held(cam, box, size(), mapSize)
        onViewRef.current?.(cam, size())
        redraw()
      })
      app.stage.addChild(
        waiting,
        coarseLayer.container,
        terrainLayer.container,
        region.fill,
        region.borders,
        layers.under,
        layers.regionNames.container,
        layers.tokens.container,
        layers.over,
        layers.labels.container,
        layers.badges.container,
      )
      ready = true
      void loadAtlas().then((loaded) => {
        if (disposed) return destroyAtlas(loaded)
        atlas = loaded
        layers.tokens.atlas = loaded
        redraw()
      })
      updateRegion(worldRef.current.region)
      updateOverview(worldRef.current.admin?.overview ?? null)
      setCam({ ...cam, scale: clampScale(cam.scale, mapSize, size()) })
    })

    return () => {
      disposed = true
      input.stopLongPress()
      store.stop()
      cancelAnimationFrame(frame)
      redrawRef.current = () => {}
      forgetRef.current = () => {}
      nodesAgainRef.current = () => {}
      regionRef.current = () => {}
      overviewRef.current = () => {}
      controlsRef.current = null
      if (ready) {
        terrainLayer.destroy()
        coarseLayer.destroy()
        overviewSprite?.texture.destroy(true)
        region.destroy()
        app.destroy(true, { children: true })
      }
      if (atlas) destroyAtlas(atlas)
    }
  }, [mapSize])

  const tier = zoomTier(scale)
  return (
    <div className="map-view">
      <div ref={hostRef} className="map" aria-label="World map" role="img" />
      <MapDock
        admin={admin}
        inCity={cityView !== undefined}
        realmId={world.home.realmId}
        newRealm={newRealm}
        region={world.region}
        tier={tier}
        look={regionLook(tier, mode === 'region', admin)}
        hover={hover}
        loading={loading}
        minimapOpen={minimapOpen}
        onMinimapOpen={(open) => {
          setMinimapOpen(open)
          rememberMinimapOpen(open)
        }}
        minimapRef={minimapRef}
        onMinimapAt={(px, py) => minimapAtRef.current(px, py)}
        onZoom={(factor) => controlsRef.current?.zoom(factor)}
        onCentre={() => controlsRef.current?.centre()}
        canBox={onSelectMany !== undefined}
        boxMode={boxMode}
        onBoxMode={setBoxMode}
        mode={mode}
        onMode={setMode}
      />
    </div>
  )
}
