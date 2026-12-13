import type { Camera, Size } from './camera.js'
import {
  MINIMAP_SIDE,
  minimapChunks,
  minimapDots,
  minimapFrame,
  minimapLevel,
  minimapPixels,
  minimapRes,
  minimapToTile,
  minimapView,
  terrainAtLevel,
  tileToMinimap,
  type MinimapDot,
  type MinimapFrame,
} from './minimap.js'
import { INK_COLOR, WAYPOINT_COLOR, css } from './palette.js'
import { relationshipColor } from './tokens.js'
import type { MapWorld } from './map-world.js'
import { LAST_SEEN_FADE, viewerOf } from './viewer.js'

/** Dot radii on the minimap, in CSS pixels. */
const MINIMAP_DOT_RADIUS: Record<MinimapDot['kind'], number> = {
  resident: 1.5,
  carriage: 2.5,
  city: 3,
  home: 4.5,
  waypoint: 3.5,
}

/**
 * The minimap's picture (`map/minimap.ts`): explored terrain, dots and the view's rectangle. Its
 * frame, the level its terrain is drawn from and that level's chunks it needs (ADR 0034) are
 * worked out again when explored terrain grew; the terrain is a picture made again when its
 * chunks load.
 */
export class MinimapPainter {
  private frame: MinimapFrame | undefined
  private level = 0
  private chunks: number[] = []
  private explored: ReadonlySet<number> | undefined
  private terrain: HTMLCanvasElement | undefined
  private dots: { world: MapWorld; dots: MinimapDot[] } | undefined

  constructor(
    private readonly mapSize: number,
    /** A loaded chunk of explored terrain at a level. */
    private readonly chunkAt: (index: number, level: number) => { tiles: Uint8Array } | undefined,
  ) {}

  /** A chunk of `level` loaded: the terrain is drawn again if it is the minimap's level. */
  loaded(level: number) {
    if (level === this.level) this.terrain = undefined
  }

  /** The minimap's frame, level and chunks, worked out again when explored terrain grew. */
  plan(world: MapWorld): { level: number; indices: number[]; frame: MinimapFrame } {
    const { mapSize } = this
    if (world.exploredChunks !== this.explored || !this.frame) {
      this.explored = world.exploredChunks
      this.frame = minimapFrame(this.explored, world.home, mapSize)
      this.level = minimapLevel(this.frame, mapSize)
      this.chunks = minimapChunks(this.frame, mapSize, this.level)
      this.terrain = undefined
    }
    return { level: this.level, indices: this.chunks, frame: this.frame }
  }

  /** Draws the minimap on `canvas`, if it shows; the admin map has none. */
  draw(canvas: HTMLCanvasElement | null, world: MapWorld, cam: Camera, view: Size) {
    const { mapSize } = this
    const ctx = canvas?.getContext('2d')
    if (!canvas || !ctx || world.admin) return
    const { frame, level } = this.plan(world)
    if (!this.terrain) {
      const res = minimapRes(frame)
      this.terrain = document.createElement('canvas')
      this.terrain.width = this.terrain.height = res
      const pixels = minimapPixels(
        frame,
        mapSize,
        res,
        terrainAtLevel(mapSize, level, this.chunkAt),
      )
      this.terrain.getContext('2d')?.putImageData(new ImageData(pixels, res, res), 0, 0)
    }
    if (this.dots?.world !== world) this.dots = { world, dots: minimapDots(world, viewerOf(world)) }
    const dpr = window.devicePixelRatio || 1
    const px = Math.round(MINIMAP_SIDE * dpr)
    if (canvas.width !== px) canvas.width = canvas.height = px
    ctx.setTransform(1, 0, 0, 1, 0, 0)
    ctx.clearRect(0, 0, px, px)
    ctx.imageSmoothingEnabled = false
    ctx.drawImage(this.terrain, 0, 0, px, px)
    ctx.scale(dpr, dpr)
    const side = MINIMAP_SIDE
    for (const d of this.dots.dots) {
      const [x, y] = tileToMinimap(frame, mapSize, side, d.x + 0.5, d.y + 0.5)
      const r = MINIMAP_DOT_RADIUS[d.kind]
      ctx.globalAlpha = d.remembered ? LAST_SEEN_FADE + 0.2 : 1
      ctx.beginPath()
      if (d.kind === 'carriage') ctx.rect(x - r, y - r, 2 * r, 2 * r)
      else if (d.kind === 'waypoint') {
        ctx.moveTo(x, y - r - 1)
        ctx.lineTo(x + r, y)
        ctx.lineTo(x, y + r + 1)
        ctx.lineTo(x - r, y)
        ctx.closePath()
      } else ctx.arc(x, y, r, 0, Math.PI * 2)
      ctx.fillStyle = css(d.kind === 'waypoint' ? WAYPOINT_COLOR : relationshipColor(d.rel))
      ctx.fill()
      if (d.kind !== 'resident') {
        ctx.lineWidth = d.kind === 'home' || d.kind === 'waypoint' ? 2 : 1
        ctx.strokeStyle = d.kind === 'home' || d.kind === 'waypoint' ? '#ffffff' : css(INK_COLOR)
        ctx.stroke()
      }
    }
    ctx.globalAlpha = 1
    const rect = minimapView(frame, mapSize, side, cam, view)
    ctx.lineWidth = 1.5
    ctx.strokeStyle = '#ffffff'
    ctx.strokeRect(rect.x, rect.y, rect.width, rect.height)
  }

  /** The tile at a spot on the minimap, in pixels from its top left corner; none before drawn. */
  tileAt(px: number, py: number): { x: number; y: number } | undefined {
    if (!this.frame) return undefined
    return minimapToTile(this.frame, this.mapSize, MINIMAP_SIDE, px, py)
  }
}
