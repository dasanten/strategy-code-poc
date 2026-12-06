import { Container, Graphics, Sprite, Texture } from 'pixi.js'
import { CHUNK_SIZE } from '@csp/shared-types'
import { chunksAcross } from '../world/terrain.js'
import { CLOSE_SCALE, chunkToScreen, type Camera, type Size } from './camera.js'
import {
  regionBorders,
  regionChunkPixels,
  regionChunks,
  type BorderRun,
  type RegionState,
} from './region.js'

/**
 * The Region map's layers (`CONTEXT.md`: Region map): territory over the terrain, one small
 * texture per chunk like the terrain (`fill`); nearer in, only territory borders (`regionLook`),
 * worked out per chunk when first on screen.
 */
export class RegionLayer {
  readonly fill = new Container()
  readonly borders = new Graphics()
  private readonly sprites = new Map<number, Sprite>()
  private readonly runs = new Map<number, Map<number, BorderRun[]>>()
  private readonly across: number

  constructor(private readonly mapSize: number) {
    this.across = chunksAcross(mapSize)
  }

  /** Draws the chunks that changed again, or all of them. */
  update(region: RegionState | null) {
    const { across, mapSize, sprites } = this
    this.runs.clear()
    const redo = region?.changed ?? [
      ...new Set([...sprites.keys(), ...(region ? regionChunks(region, mapSize) : [])]),
    ]
    for (const i of redo) {
      const old = sprites.get(i)
      const pixels =
        region && regionChunkPixels(region, mapSize, i % across, Math.floor(i / across))
      if (old) {
        old.texture.destroy(true)
        if (!pixels) {
          old.destroy()
          sprites.delete(i)
          continue
        }
        old.texture = pixelTexture(pixels)
      } else if (pixels) {
        const sprite = new Sprite(pixelTexture(pixels))
        this.fill.addChild(sprite)
        sprites.set(i, sprite)
      }
    }
  }

  /** Territory borders over the chunks given, each holder's line on its own side of the edge. */
  drawBorders(region: RegionState | null, chunks: readonly number[], cam: Camera, view: Size) {
    const { across, mapSize, borders } = this
    borders.clear()
    if (!region) return
    const width = cam.scale >= CLOSE_SCALE ? 3 : 2
    const inset = width / 2
    for (const i of chunks) {
      const [cx, cy] = [i % across, Math.floor(i / across)]
      let runs = this.runs.get(i)
      if (!runs) this.runs.set(i, (runs = regionBorders(region, mapSize, cx, cy)))
      if (runs.size === 0) continue
      const [ox, oy] = chunkToScreen(cam, view, mapSize, cx, cy)
      const s = cam.scale
      for (const [colour, list] of runs) {
        for (const r of list) {
          borders
            .moveTo(ox + r.x0 * s + r.nx * inset, oy + r.y0 * s + r.ny * inset)
            .lineTo(ox + r.x1 * s + r.nx * inset, oy + r.y1 * s + r.ny * inset)
        }
        borders.stroke({ width, color: colour, cap: 'square' })
      }
    }
  }

  /** Puts the territory's chunks on screen where they show. */
  placeFill(cam: Camera, view: Size) {
    const { across, mapSize } = this
    const side = CHUNK_SIZE * cam.scale
    for (const [i, sprite] of this.sprites) {
      const [sx, sy] = chunkToScreen(cam, view, mapSize, i % across, Math.floor(i / across))
      sprite.visible = sx < view.width && sy < view.height && sx + side > 0 && sy + side > 0
      if (!sprite.visible) continue
      sprite.position.set(sx, sy)
      sprite.scale.set(cam.scale)
    }
  }

  destroy() {
    for (const sprite of this.sprites.values()) sprite.texture.destroy(true)
  }
}

/** A chunk's RGBA pixels (or another square's, `side` across) as a texture, one pixel per tile, scaled up crisp. */
export function pixelTexture(pixels: Uint8ClampedArray, side = CHUNK_SIZE): Texture {
  const canvas = document.createElement('canvas')
  canvas.width = side
  canvas.height = side
  const image = new ImageData(side, side)
  image.data.set(pixels)
  canvas.getContext('2d')!.putImageData(image, 0, 0)
  const texture = Texture.from(canvas)
  texture.source.scaleMode = 'nearest'
  return texture
}
