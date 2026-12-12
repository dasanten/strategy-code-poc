import { panBy, screenToTile, zoomAt, zoomTier, type Camera, type Size } from './camera.js'
import { LONG_PRESS_MS, TAP_SLOP, longPresses, pressKind } from './gestures.js'
import { inBox, toggled, type Point } from './selection.js'
import {
  cityAt,
  ownOnScreen,
  pickUnder,
  pickedPlace,
  tapChoiceAt,
  type PickScene,
  type TapChoice,
} from './map-picks.js'

/** What the map's clicks call (`MapView`'s props of the same names). */
export interface MapInputProps {
  onSelect?: (id: string) => void
  onSelectMany?: (ids: string[]) => void
  onSelectTile?: (x: number, y: number) => void
  onSelectCity?: (id: string) => void
  onPickTile?: (
    x: number,
    y: number,
    tap?: { touch: boolean },
    pressed?: { x: number; y: number },
  ) => void
  /**
   * A phone's tap on a tile holding both a building and the Player's residents: which is meant is
   * asked (`at`: where, in the window). Without it the residents are picked.
   */
  onChoose?: (choice: TapChoice, at: { x: number; y: number }) => void
  /** While picking, a city drawn as its emblem clicked: on the emblem or its ground. */
  onPickCity?: (cityId: string, tap: { touch: boolean }, ground?: { x: number; y: number }) => void
}

/** What the map's pointer input reads and moves (`MapView`). */
export interface MapInputHost {
  mapSize: number
  /** The map's canvas, once it is set up. */
  canvas(): HTMLCanvasElement
  cam(): Camera
  setCam(cam: Camera): void
  size(): Size
  redraw(): void
  scene(): PickScene
  /** A pointer hovers there with no button down. */
  hoverAt(x: number, y: number): void
  /** A pointer pressed: no hover outline until a pointer next hovers. */
  unhover(): void
  /** Waiting for a tile: the next click picks one instead of selecting. */
  picking(): boolean
  /** Box mode: a drag boxes residents instead of panning. */
  boxMode(): boolean
  selected(): readonly string[]
  props(): MapInputProps
}

/**
 * The map's pointer input: one pointer pans, two pinch-zoom; works for mouse, pen and touch alike.
 * With Shift held, or in box mode, one pointer drags a box to select residents instead of
 * panning. A touch or pen press held still is a long-press: it picks the tile, as right-click
 * does. `box` is the box being dragged, from where it started to the pointer.
 */
export function mapInput(host: MapInputHost) {
  const { mapSize } = host
  let box: { from: Point; to: Point } | undefined
  const pointers = new Map<number, { x: number; y: number }>()
  let pressedAt = { x: 0, y: 0 }
  let pressedTime = 0
  let dragged = 0
  // The most pointers down at once in this gesture: two or more make it a pinch, never a tap.
  let fingers = 0
  let longPressTimer: ReturnType<typeof setTimeout> | undefined
  // A long-press already acted; the rest of the gesture does nothing more.
  let longPressed = false
  const press = () => ({ moved: dragged, heldMs: performance.now() - pressedTime, fingers })
  const stopLongPress = () => {
    clearTimeout(longPressTimer)
    longPressTimer = undefined
  }
  const longPress = (at: Point) => {
    stopLongPress()
    longPressed = true
    if (box) {
      box = undefined
      host.redraw()
    }
    const [tx, ty] = screenToTile(host.cam(), host.size(), mapSize, at.x, at.y).map(Math.floor) as [
      number,
      number,
    ]
    const rect = host.canvas().getBoundingClientRect()
    host.props().onPickTile?.(tx, ty, undefined, { x: at.x + rect.left, y: at.y + rect.top })
  }
  const local = (e: PointerEvent | WheelEvent) => {
    const rect = host.canvas().getBoundingClientRect()
    return { x: e.clientX - rect.left, y: e.clientY - rect.top }
  }
  const onDown = (e: PointerEvent) => {
    // Keep getting moves when the drag leaves the canvas; not every pointer can be captured.
    try {
      host.canvas().setPointerCapture(e.pointerId)
    } catch {
      // dragging still works while over the canvas
    }
    if (pointers.size === 0) {
      fingers = 0
      longPressed = false
    }
    pointers.set(e.pointerId, local(e))
    // No hover outline while pressed: it comes back when the pointer next hovers.
    host.unhover()
    pressedAt = local(e)
    pressedTime = performance.now()
    dragged = 0
    fingers = Math.max(fingers, pointers.size)
    stopLongPress()
    if (pointers.size === 1 && longPresses(e.pointerType)) {
      const at = pressedAt
      longPressTimer = setTimeout(() => {
        if (pressKind(press(), true) === 'long-press') longPress(at)
      }, LONG_PRESS_MS)
    }
    const boxes =
      host.props().onSelectMany !== undefined &&
      (e.shiftKey || host.boxMode()) &&
      e.button === 0 &&
      !host.picking() &&
      zoomTier(host.cam().scale) !== 'far'
    box = pointers.size === 1 && boxes ? { from: pressedAt, to: pressedAt } : undefined
  }
  const onMove = (e: PointerEvent) => {
    const p = local(e)
    // A pointer with no button down is hovering, whatever we last heard from it.
    if (e.buttons === 0) pointers.delete(e.pointerId)
    const prev = pointers.get(e.pointerId)
    if (!prev) return host.hoverAt(p.x, p.y)
    dragged = Math.max(dragged, Math.hypot(p.x - pressedAt.x, p.y - pressedAt.y))
    if (dragged >= TAP_SLOP) stopLongPress()
    // A second finger turns a box drag back into a pinch.
    if (box && pointers.size > 1) box = undefined
    if (box) {
      box = { ...box, to: p }
      host.redraw()
    } else if (pointers.size === 1) {
      host.setCam(panBy(host.cam(), mapSize, p.x - prev.x, p.y - prev.y))
    } else if (pointers.size === 2) {
      const other = [...pointers].find(([id]) => id !== e.pointerId)![1]
      const before = Math.hypot(prev.x - other.x, prev.y - other.y)
      const after = Math.hypot(p.x - other.x, p.y - other.y)
      const mid = { x: (p.x + other.x) / 2, y: (p.y + other.y) / 2 }
      const prevMid = { x: (prev.x + other.x) / 2, y: (prev.y + other.y) / 2 }
      const zoomed = zoomAt(
        host.cam(),
        host.size(),
        mapSize,
        after / Math.max(1, before),
        mid.x,
        mid.y,
      )
      host.setCam(panBy(zoomed, mapSize, (mid.x - prevMid.x) / 2, (mid.y - prevMid.y) / 2))
    }
    pointers.set(e.pointerId, p)
  }
  const onUp = (e: PointerEvent) => {
    const wasPressed = pointers.delete(e.pointerId)
    stopLongPress()
    if (longPressed) return
    // A box dragged far enough selects the own residents in it, replacing the selection.
    const boxed = box
    box = undefined
    if (boxed && wasPressed && dragged >= TAP_SLOP) {
      host.redraw()
      if (e.type === 'pointerup') {
        host.props().onSelectMany?.(inBox(ownOnScreen(host.scene()), boxed.from, boxed.to))
      }
      return
    }
    // A press that hardly moved is a click: while picking it picks the tile, otherwise what the
    // picking rule says is under it (`pickUnder`). A right-click always picks the tile.
    // A touch held still picks the tile when let go, should the long-press timer not have fired.
    const kind = pressKind(press(), longPresses(e.pointerType))
    if (wasPressed && e.type === 'pointerup' && pointers.size === 0 && kind === 'long-press') {
      return longPress(local(e))
    }
    if (wasPressed && e.type === 'pointerup' && pointers.size === 0 && kind === 'tap') {
      const p = local(e)
      const [tx, ty] = screenToTile(host.cam(), host.size(), mapSize, p.x, p.y).map(Math.floor) as [
        number,
        number,
      ]
      if (e.button === 2)
        return host.props().onPickTile?.(tx, ty, undefined, { x: e.clientX, y: e.clientY })
      if (host.picking()) {
        const tap = { touch: e.pointerType === 'touch' }
        const at = pickedPlace(host.scene(), p.x, p.y, tx, ty)
        const { onPickCity, onPickTile } = host.props()
        if (at.cityId !== undefined && onPickCity)
          return onPickCity(at.cityId, tap, at.ground ? at : undefined)
        return onPickTile?.(at.x, at.y, tap)
      }
      // Far out, a click picks the city whose emblem it falls on.
      if (zoomTier(host.cam().scale) === 'far') {
        // A city only remembered can be picked too (`CONTEXT.md`: Last seen).
        const city = cityAt(host.scene(), p)
        if (city) host.props().onSelectCity?.(city.id)
        return
      }
      const choose = host.props().onChoose
      const choice = choose && !e.shiftKey ? tapChoiceAt(host.scene(), p) : undefined
      if (choice) return choose!(choice, { x: e.clientX, y: e.clientY })
      const pick = pickUnder(host.scene(), p)
      const many = host.props().onSelectMany
      // Shift-click adds an own resident (or stack) to the selection or takes them out, and
      // does nothing elsewhere. A plain click on a tile opens its card, which drops a group.
      if (e.shiftKey && many) {
        if (pick.kind === 'resident') many(toggled(host.selected(), pick.id))
        if (pick.kind === 'group') many(toggled(host.selected(), pick.ids))
      } else if (pick.kind === 'city') host.props().onSelectCity?.(pick.id)
      else if (pick.kind === 'resident') host.props().onSelect?.(pick.id)
      else if (pick.kind === 'group') {
        if (many) many(pick.ids)
        else host.props().onSelect?.(pick.ids[0]!)
      } else host.props().onSelectTile?.(pick.x, pick.y)
    }
  }
  const onWheel = (e: WheelEvent) => {
    e.preventDefault()
    const p = local(e)
    host.setCam(zoomAt(host.cam(), host.size(), mapSize, Math.exp(-e.deltaY * 0.0015), p.x, p.y))
  }

  return {
    onDown,
    onMove,
    onUp,
    onWheel,
    stopLongPress,
    get box() {
      return box
    },
  }
}
