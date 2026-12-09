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

describe('CityHold', () => {
  const cam = { x: 100, y: 100, scale: 20 }

  it('keeps the middle of the screen in the reach and its margin', () => {
    const hold = new CityHold()
    const inside = { ...cam, x: 125 }
    expect(hold.move(cam, inside, box, view, SIZE)).toEqual(inside)
    expect(hold.move(cam, { ...cam, x: 200, y: 20 }, box, view, SIZE)).toEqual({
      x: 131 + REACH_MARGIN,
      y: 90 - REACH_MARGIN,
      scale: 20,
    })
  })

  it('holds a city across the sides of the map, where they join', () => {
    const edge = { ...box, x: 5 }
    expect(inReachBox(edge, SIZE, { x: 630, y: 100 })).toBe(true)
    expect(inReachBox(edge, SIZE, { x: 600, y: 100 })).toBe(false)
    const held = new CityHold().move(cam, { ...cam, x: 600 }, edge, view, SIZE)
    expect(held).toMatchObject({ x: SIZE + 5 - 20 - REACH_MARGIN })
  })

  it('stops at the far edge and leaves when the Player goes on zooming out', () => {
    const hold = new CityHold()
    const out = (from: typeof cam, factor: number) =>
      hold.move(from, { ...from, scale: from.scale * factor }, box, view, SIZE)
    const atEdge = { ...cam, scale: ENTER_SCALE }
    expect(out(cam, 0.55)).toMatchObject({ scale: ENTER_SCALE })
    // Three notches of the wheel more, or one press of the button.
    expect(out(atEdge, 0.86)).toEqual(atEdge)
    expect(out(atEdge, 0.86)).toBe('leave')
    expect(out(atEdge, 1 / 1.5)).toBe('leave')
  })

  it('forgets a push against the edge once the Player moves the map', () => {
    const hold = new CityHold()
    const atEdge = { ...cam, scale: ENTER_SCALE }
    hold.move(atEdge, { ...atEdge, scale: ENTER_SCALE * 0.8 }, box, view, SIZE)
    hold.move(atEdge, { ...atEdge, x: 101 }, box, view, SIZE)
    expect(hold.move(atEdge, { ...atEdge, scale: ENTER_SCALE * 0.8 }, box, view, SIZE)).toEqual(
      atEdge,
    )
  })
})
