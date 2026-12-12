import { describe, expect, it } from 'vitest'
import { FAR_SCALE } from './camera.js'
import { CityHold, ENTER_SCALE, REACH_MARGIN, cityMinScale, inReachBox } from './city-hold.js'

const SIZE = 640
const view = { width: 1400, height: 900 }
const box = { x: 100, y: 100, left: 20, right: 30, up: 10, down: 10 }

describe('cityMinScale', () => {
  it('shows a small city whole, no nearer than the view opens at', () => {
    expect(cityMinScale(box, view)).toBe(ENTER_SCALE)
  })

  it('never goes into the far tier, however large the reach', () => {
    const large = { ...box, left: 200, right: 200 }
    expect(cityMinScale(large, view)).toBe(FAR_SCALE)
  })
})

describe('inReachBox', () => {
  it('ends with the last tile of the margin, as far on every side', () => {
    const inside = (x: number, y: number) => inReachBox(box, SIZE, { x, y })
    // The reach is 80..130 by 90..110, the margin 8 tiles more.
    for (const [x, y] of [
      [72, 100],
      [138, 100],
      [138.5, 100],
      [100, 82],
      [100, 118],
    ] as const) {
      expect(inside(x, y), `${x}, ${y}`).toBe(true)
    }
    for (const [x, y] of [
      [71, 100],
      [139, 100],
      [100, 81],
      [100, 119],
    ] as const) {
      expect(inside(x, y), `${x}, ${y}`).toBe(false)
    }
  })

  it('goes across the map’s edge', () => {
    const edge = { ...box, x: 5 }
    expect(inReachBox(edge, SIZE, { x: 620, y: 100 })).toBe(true)
    expect(inReachBox(edge, SIZE, { x: 600, y: 100 })).toBe(false)
  })
})

/** The map held to `box`, or in the overview with none. */
const holdTo = (held: typeof box | undefined) =>
  new CityHold({ size: SIZE, view: () => view, box: () => held })

describe('CityHold', () => {
  const cam = { x: 100, y: 100, scale: 20 }

  it('keeps the middle of the screen in the reach and its margin', () => {
    const hold = holdTo(box)
    const inside = { ...cam, x: 125 }
    expect(hold.move(cam, inside)).toEqual(inside)
    expect(hold.move(cam, { ...cam, x: 200, y: 20 })).toEqual({
      x: 131 + REACH_MARGIN,
      y: 90 - REACH_MARGIN,
      scale: 20,
    })
  })

  it('holds a city across the sides of the map, where they join', () => {
    const edge = { ...box, x: 5 }
    expect(inReachBox(edge, SIZE, { x: 630, y: 100 })).toBe(true)
    expect(inReachBox(edge, SIZE, { x: 600, y: 100 })).toBe(false)
    const held = holdTo(edge).move(cam, { ...cam, x: 600 })
    expect(held).toMatchObject({ x: SIZE + 5 - 20 - REACH_MARGIN })
  })

  it('stops at the far edge and leaves when the Player goes on zooming out', () => {
    const hold = holdTo(box)
    const out = (from: typeof cam, factor: number) =>
      hold.move(from, { ...from, scale: from.scale * factor })
    const atEdge = { ...cam, scale: ENTER_SCALE }
    expect(out(cam, 0.55)).toMatchObject({ scale: ENTER_SCALE })
    // Three notches of the wheel more, or one press of the button.
    expect(out(atEdge, 0.86)).toEqual(atEdge)
    expect(out(atEdge, 0.86)).toBe('leave')
    expect(out(atEdge, 1 / 1.5)).toBe('leave')
  })

  it('forgets a push against the edge once the Player moves the map', () => {
    const hold = holdTo(box)
    const atEdge = { ...cam, scale: ENTER_SCALE }
    hold.move(atEdge, { ...atEdge, scale: ENTER_SCALE * 0.8 })
    hold.move(atEdge, { ...atEdge, x: 101 })
    expect(hold.move(atEdge, { ...atEdge, scale: ENTER_SCALE * 0.8 })).toEqual(atEdge)
  })

  it('comes back over the city left at the overview’s zoom, or to the land picked on the minimap', () => {
    let held: typeof box | undefined
    const hold = new CityHold({ size: SIZE, view: () => view, box: () => held })
    const land = { x: 300, y: 300, scale: 3 }
    held = box
    const inside = hold.change(land, true)
    // Going in from further out is no zooming out of it.
    expect(inside).toMatchObject({ scale: ENTER_SCALE })
    expect(hold.lookAt(inside, { x: 110, y: 100 })).toMatchObject({ x: 110, y: 100 })
    // Out over the city, not back where the overview was before going in (play test, 2026-12-12).
    held = undefined
    expect(hold.change(inside, false)).toEqual({ x: 100.5, y: 100.5, scale: 3 })
    held = box

    hold.change(land, true)
    expect(hold.lookAt(inside, { x: 400, y: 50 })).toBe('leave')
    held = undefined
    expect(hold.change(inside, false)).toEqual({ x: 400, y: 50, scale: 3 })
    expect(hold.move(land, { ...land, scale: 1 })).toEqual({ ...land, scale: 1 })
  })
})
