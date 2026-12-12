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

/** Whether the tile of a place lies in the reach or its margin. */
export function inReachBox(box: ReachBox, size: number, at: { x: number; y: number }): boolean {
  const within = (from: number, v: number, before: number, after: number) => {
    const d = wrapDelta(from, Math.floor(v), size)
    return d >= -before - REACH_MARGIN && d <= after + REACH_MARGIN
  }
  return within(box.x, at.x, box.left, box.right) && within(box.y, at.y, box.up, box.down)
}

/** The middle of the screen, or the nearest place for it in the reach and its margin. */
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

/** The map a city view is held on (`MapView`). */
interface HeldMap {
  /** Tiles along each side of the map. */
  size: number
  view(): Size
  /** The reach of the city whose view the Player is in; undefined in the overview. */
  box(): ReachBox | undefined
}

/**
 * Holds the map to a city in its view: the middle of the screen stays in the reach and its margin,
 * so whatever the sidebar or a card covers can be moved out from under it, and the zoom stops
 * where the whole reach shows. Zooming out further against that edge leaves, back to the overview
 * over the city left, at the zoom the overview had. In the overview it holds nothing.
 */
export class CityHold {
  readonly #map: HeldMap
  /** Where the overview was when the Player went into a city view: its zoom is kept. */
  #overview: Camera | undefined
  /** The middle of the city whose view the Player is in, where the overview comes back. */
  #city: { x: number; y: number } | undefined
  /** Land picked on the minimap beyond the reach, where the overview comes back instead. */
  #to: { x: number; y: number } | undefined
  #push = 1

  constructor(map: HeldMap) {
    this.#map = map
  }

  /** The camera after `cam` in place of `next`, or `leave` when the Player zooms out of the view. */
  move(cam: Camera, next: Camera): Camera | 'leave' {
    const box = this.#map.box()
    if (!box) return next
    const least = cityMinScale(box, this.#map.view())
    // A hair under it is the edge itself: zooming by a factor and back isn't exact.
    if (next.scale < least * 0.999) {
      this.#push *= next.scale / least
      if (this.#push <= LEAVE_PUSH) {
        this.#push = 1
        return 'leave'
      }
      // Against the edge the map stands still, whatever the pointer is over.
      if (cam.scale <= least * 1.001) return this.held(cam)
    } else this.#push = 1
    return this.held(next)
  }

  /** A camera moved into the city's view, which is no zooming out of it. */
  held(cam: Camera): Camera {
    const box = this.#map.box()
    if (!box) return cam
    const least = cityMinScale(box, this.#map.view())
    return { ...nearestIn(box, this.#map.size, cam), scale: Math.max(least, cam.scale) }
  }

  /** The camera once the Player has gone into a city's view (`inCity`), or back to the overview. */
  change(cam: Camera, inCity: boolean): Camera {
    if (inCity) {
      this.#overview ??= cam
      this.#city = this.centre() ?? this.#city
      this.#to = undefined
      return this.held(cam)
    }
    // Over the city left (or the land picked), not where the overview was before going in.
    const back = { ...cam, scale: this.#overview?.scale ?? cam.scale, ...(this.#to ?? this.#city) }
    this.#overview = this.#city = this.#to = undefined
    return back
  }

  /**
   * The camera centred on a place picked on the minimap, or `leave` for one beyond the city's
   * reach: the overview then comes back there.
   */
  lookAt(cam: Camera, at: { x: number; y: number }): Camera | 'leave' {
    const box = this.#map.box()
    if (!box || inReachBox(box, this.#map.size, at)) return { ...cam, ...at }
    this.#to = at
    return 'leave'
  }

  /** The middle of the city whose view the Player is in. */
  centre(): { x: number; y: number } | undefined {
    const box = this.#map.box()
    return box && { x: box.x + 0.5, y: box.y + 0.5 }
  }
}
