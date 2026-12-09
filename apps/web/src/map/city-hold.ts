import { wrap, wrapDelta } from '../world/terrain.js'
import { FAR_SCALE, type Camera, type Size } from './camera.js'

// How the map is held to a city and its reach in a city view (`CONTEXT.md`: City view).

/** What a city view is held to: how far the reach goes from a place of the city, in tiles. */
export interface ReachBox {
  x: number
  y: number
  left: number
  right: number
  up: number
  down: number
}

/** Tiles of land round a city's reach that its city view is held to as well. */
export const REACH_MARGIN = 8

/** The zoom a city view opens at, if the map isn't nearer already, in screen pixels per tile. */
export const ENTER_SCALE = 12

/** How much further than its far edge the Player zooms out, as a factor, to leave a city view. */
const LEAVE_PUSH = 0.7

/** The furthest zoom of a city view: the whole reach with its margin, but never the far tier. */
export function cityMinScale(box: ReachBox, view: Size): number {
  const across = box.left + box.right + 1 + 2 * REACH_MARGIN
  const down = box.up + box.down + 1 + 2 * REACH_MARGIN
  const whole = Math.min(view.width / across, view.height / down)
  return Math.max(FAR_SCALE, Math.min(ENTER_SCALE, whole))
}

/** Whether a place lies in the reach or its margin. */
export function inReachBox(box: ReachBox, size: number, at: { x: number; y: number }): boolean {
  const held = nearestIn(box, size, at)
  return held.x === wrap(at.x, size) && held.y === wrap(at.y, size)
}

/** The place itself, or the nearest one in the reach and its margin. */
function nearestIn(box: ReachBox, size: number, at: { x: number; y: number }) {
  const hold = (from: number, v: number, before: number, after: number) => {
    const d = wrapDelta(from, v, size)
    const held = Math.min(after + REACH_MARGIN + 1, Math.max(-before - REACH_MARGIN, d))
    return held === d ? wrap(v, size) : wrap(from + held, size)
  }
  return {
    x: hold(box.x, at.x, box.left, box.right),
    y: hold(box.y, at.y, box.up, box.down),
  }
}

/**
 * Holds the map to a city in its view: the middle of the screen stays in the reach and its margin,
 * so whatever the sidebar or a card covers can be moved out from under it, and the zoom stops
 * where the whole reach shows. Zooming out further against that edge leaves.
 */
export class CityHold {
  #push = 1

  /** The camera after `cam` in place of `next`, or `leave` when the Player zooms out of the view. */
  move(cam: Camera, next: Camera, box: ReachBox, view: Size, size: number): Camera | 'leave' {
    const least = cityMinScale(box, view)
    // A hair under it is the edge itself: zooming by a factor and back isn't exact.
    if (next.scale < least * 0.999) {
      this.#push *= next.scale / least
      if (this.#push <= LEAVE_PUSH) {
        this.#push = 1
        return 'leave'
      }
      // Against the edge the map stands still, whatever the pointer is over.
      if (cam.scale <= least * 1.001) return this.held(cam, box, view, size)
    } else this.#push = 1
    return this.held(next, box, view, size)
  }

  /** A camera moved into the city's view. */
  held(next: Camera, box: ReachBox, view: Size, size: number): Camera {
    return { ...nearestIn(box, size, next), scale: Math.max(cityMinScale(box, view), next.scale) }
  }
}
