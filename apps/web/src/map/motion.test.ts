import { describe, expect, it } from 'vitest'
import { DIAGONAL_STEP, FINE_STEPS, TICK_MS } from '@csp/balance'
import type { ResidentOrder } from '@csp/shared-types'
import {
  GLIDE_MS,
  Motion,
  motionTokens,
  WORK_SWAY,
  WORK_SWAY_MS,
  workSway,
  type Token,
} from './motion.js'
import { AHEAD_TICKS, EASE_MS } from './track.js'

const token = (id: string, x: number, y: number): Token => ({ id, x, y })

/** A motion given a token at (5, 5) at time 0 and at `to` at time `at`. */
function stepped(to: [number, number], at = 1000) {
  const m = new Motion()
  m.update([token('a', 5, 5)], 0)
  m.update([token('a', ...to)], at)
  return m
}

describe('Motion (CONTEXT.md: Motion on the map)', () => {
  it('glides a token that stepped one tile over one tick: at 0, half and one tick', () => {
    const m = stepped([6, 5])
    expect(m.at('a', 6, 5, 1000)).toEqual([5, 5])
    expect(m.at('a', 6, 5, 1000 + GLIDE_MS / 2)).toEqual([5.5, 5])
    expect(m.at('a', 6, 5, 1000 + GLIDE_MS)).toEqual([6, 5])
    expect(m.at('a', 6, 5, 1000 + GLIDE_MS * 2)).toEqual([6, 5])
  })

  it('glides a diagonal step the same way', () => {
    const m = stepped([4, 6])
    expect(m.at('a', 4, 6, 1000 + GLIDE_MS / 4)).toEqual([4.75, 5.25])
  })

  it('wants frames while a token is on its way, and none after', () => {
    const m = stepped([6, 5])
    expect(m.moving(1000)).toBe(true)
    expect(m.moving(1000 + GLIDE_MS - 1)).toBe(true)
    expect(m.moving(1000 + GLIDE_MS)).toBe(false)
  })

  it('wants no frame for a state nobody moved in', () => {
    const m = new Motion()
    m.update([token('a', 5, 5)], 0)
    m.update([token('a', 5, 5)], 1000)
    expect(m.moving(1000)).toBe(false)
  })

  it('glides a token that moved several tiles in a tick over all of them', () => {
    const m = stepped([8, 5])
    expect(m.at('a', 8, 5, 1000)).toEqual([5, 5])
    expect(m.at('a', 8, 5, 1000 + GLIDE_MS / 2)).toEqual([6.5, 5])
    expect(m.at('a', 8, 5, 1000 + GLIDE_MS)).toEqual([8, 5])
  })

  it('draws a token that moved further than anybody can in a tick in place', () => {
    const x = 5 + FINE_STEPS + 1
    const m = stepped([x, 5])
    expect(m.at('a', x, 5, 1000 + GLIDE_MS / 2)).toEqual([x, 5])
    expect(m.moving(1000)).toBe(false)
  })

  it('draws a token that wrapped around the map edge in place', () => {
    const m = new Motion()
    m.update([token('a', 0, 5)], 0)
    m.update([token('a', 63, 5)], 1000)
    expect(m.at('a', 63, 5, 1000 + GLIDE_MS / 2)).toEqual([63, 5])
  })

  it('draws a token that just appeared in place', () => {
    const m = new Motion()
    m.update([token('a', 5, 5)], 0)
    m.update([token('a', 5, 5), token('b', 6, 5)], 1000)
    expect(m.at('b', 6, 5, 1000 + GLIDE_MS / 2)).toEqual([6, 5])
  })

  it('draws a token that was out of sight and came back in place', () => {
    const m = new Motion()
    m.update([token('a', 5, 5)], 0)
    m.update([], 1000)
    m.update([token('a', 6, 5)], 2000)
    expect(m.at('a', 6, 5, 2000 + GLIDE_MS / 2)).toEqual([6, 5])
  })

  it('leaves tokens that stood still in place while another glides', () => {
    const m = new Motion()
    m.update([token('a', 5, 5), token('b', 8, 8)], 0)
    m.update([token('a', 6, 5), token('b', 8, 8)], 1000)
    expect(m.at('b', 8, 8, 1000 + GLIDE_MS / 2)).toEqual([8, 8])
    expect(m.at('a', 6, 5, 1000 + GLIDE_MS / 2)).toEqual([5.5, 5])
  })

  it('starts the next step from the tile the last one ended on', () => {
    const m = stepped([6, 5])
    m.update([token('a', 7, 5)], 2000)
    expect(m.at('a', 7, 5, 2000)).toEqual([6, 5])
    expect(m.at('a', 7, 5, 2000 + GLIDE_MS / 2)).toEqual([6.5, 5])
  })

  it('a jump forgets a step still under way', () => {
    const m = stepped([6, 5])
    m.update([token('a', 20, 20)], 1500)
    expect(m.at('a', 20, 20, 1600)).toEqual([20, 20])
  })
})

describe('workSway (CONTEXT.md: Motion on the map)', () => {
  const at = { x: 5, y: 5 }
  const resident = (id: string, order: ResidentOrder | null) => ({
    id,
    order,
    carried: {},
    x: 5,
    y: 5,
    riding: undefined,
  })
  const working = (id: string) =>
    resident(id, { kind: 'workAt', buildingId: 'mine', at, progress: 0 })

  it('sways a resident at work over time, no more than a few pixels', () => {
    const r = working('r1')
    const seen = new Set<string>()
    for (let t = 0; t < WORK_SWAY_MS; t += WORK_SWAY_MS / 8) {
      const [dx, dy] = workSway(r, t)
      expect(Math.abs(dx)).toBeLessThanOrEqual(WORK_SWAY)
      expect(Math.abs(dy)).toBeLessThanOrEqual(WORK_SWAY)
      seen.add(`${dx.toFixed(4)},${dy.toFixed(4)}`)
    }
    expect(seen.size).toBeGreaterThan(1)
  })

  it('sways two residents of a crew out of step', () => {
    expect(workSway(working('r1'), 300)).not.toEqual(workSway(working('r2'), 300))
  })

  it('comes round again after one sway', () => {
    const [dx, dy] = workSway(working('r1'), 300)
    const [ex, ey] = workSway(working('r1'), 300 + WORK_SWAY_MS)
    expect(ex).toBeCloseTo(dx)
    expect(ey).toBeCloseTo(dy)
  })

  it('keeps a resident standing about still', () => {
    expect(workSway(resident('r1', null), 300)).toEqual([0, 0])
  })

  it('keeps a walking resident still: they glide instead', () => {
    const walk: ResidentOrder = { kind: 'walkTo', target: { x: 9, y: 9 }, path: [], progress: 0 }
    expect(workSway(resident('r1', walk), 300)).toEqual([0, 0])
  })
})

describe('Motion.gliding', () => {
  it('tells a token on its way from one standing still', () => {
    const m = new Motion()
    m.update([token('a', 5, 5), token('b', 8, 8)], 0)
    m.update([token('a', 6, 5), token('b', 8, 8)], 1000)
    expect(m.gliding('a', 1000 + GLIDE_MS / 2)).toBe(true)
    expect(m.gliding('a', 1000 + GLIDE_MS)).toBe(false)
    expect(m.gliding('b', 1000 + GLIDE_MS / 2)).toBe(false)
  })
})

/** A token at (x, y) on its way along `path`, `progress` tiles into the first step. */
const going = (
  id: string,
  x: number,
  y: number,
  path: [number, number][],
  progress: number,
): Token => ({ id, x, y, way: { path, progress } })

/** States 0..ticks, one a tick, of a walker going east from (5, 5) at `pace` tiles a tick. */
function walkEast(ticks: number, pace = 0.25) {
  const m = new Motion()
  for (let i = 0; i <= ticks; i++) {
    const d = (i + 1) * pace
    const x = 5 + Math.floor(d)
    const path: [number, number][] = [
      [x + 1, 5],
      [x + 2, 5],
      [x + 3, 5],
    ]
    m.update([going('a', x, 5, path, d - Math.floor(d))], i * TICK_MS)
  }
  return m
}

describe('Motion along the way (CONTEXT.md: Motion on the map)', () => {
  it('keeps a walker on slow ground moving between ticks, a step taking four', () => {
    const m = walkEast(2)
    // At tick 2 the walker is 0.75 into the step from (5, 5), going a quarter tile a tick.
    for (const f of [0, 0.25, 0.5, 0.75]) {
      expect(m.at('a', 5, 5, (2 + f) * TICK_MS)[0]).toBeCloseTo(5.75 + 0.25 * f)
    }
    expect(m.moving(2.5 * TICK_MS)).toBe(true)
    expect(m.gliding('a', 2.5 * TICK_MS)).toBe(true)
  })

  it('goes on at an even pace when the next state arrives on time', () => {
    const m = walkEast(2)
    const drawn = m.at('a', 5, 5, 3 * TICK_MS)
    // Tick 3: the step is done, the walker on (6, 5) at the start of the next.
    m.update([going('a', 6, 5, [[7, 5]], 0)], 3 * TICK_MS)
    expect(m.at('a', 6, 5, 3 * TICK_MS)).toEqual(drawn)
    expect(m.at('a', 6, 5, 3.5 * TICK_MS)[0]).toBeCloseTo(6.125)
  })

  it('carries on across a tile edge between ticks', () => {
    const m = walkEast(2, 0.75)
    // At tick 2 it is a quarter into the step from (7, 5); half a tick later 0.375 further.
    expect(m.at('a', 7, 5, 2.5 * TICK_MS)[0]).toBeCloseTo(7.625)
    expect(m.at('a', 7, 5, 3 * TICK_MS)[0]).toBeCloseTo(8)
    expect(m.at('a', 7, 5, 3.2 * TICK_MS)[0]).toBeGreaterThan(8)
  })

  it('goes a diagonal step at its length', () => {
    const m = new Motion()
    m.update([going('a', 5, 5, [[6, 6]], 0)], 0)
    m.update([going('a', 5, 5, [[6, 6]], 0.5)], TICK_MS)
    // Eased by then: half a tile into a step of DIAGONAL_STEP, and half a tile a tick since.
    const [x, y] = m.at('a', 5, 5, TICK_MS + EASE_MS)
    const f = (0.5 + 0.5 * (EASE_MS / TICK_MS)) / DIAGONAL_STEP
    expect(x).toBeCloseTo(5 + f)
    expect(y).toBeCloseTo(5 + f)
  })

  it('waits for the next state a little past the tick, and wants no frames after', () => {
    const m = walkEast(2)
    const far = m.at('a', 5, 5, (2 + AHEAD_TICKS) * TICK_MS)
    expect(m.at('a', 5, 5, (2 + AHEAD_TICKS + 3) * TICK_MS)).toEqual(far)
    expect(m.moving((2 + AHEAD_TICKS) * TICK_MS)).toBe(false)
  })

  it('stops at the end of its way', () => {
    const m = new Motion()
    m.update([going('a', 5, 5, [[6, 5]], 0.5)], 0)
    m.update([going('a', 6, 5, [[7, 5]], 0.5)], TICK_MS)
    expect(m.at('a', 6, 5, 2.4 * TICK_MS)[0]).toBeCloseTo(7)
  })

  it('eases a token that stopped back to its tile', () => {
    const m = walkEast(2)
    const ahead = m.at('a', 5, 5, 3 * TICK_MS)[0]
    // Tick 3: still on (5, 5), its order ended.
    m.update([token('a', 5, 5)], 3 * TICK_MS)
    expect(m.at('a', 5, 5, 3 * TICK_MS)[0]).toBeCloseTo(ahead)
    const mid = m.at('a', 5, 5, 3 * TICK_MS + EASE_MS / 2)[0]
    expect(mid).toBeGreaterThan(5)
    expect(mid).toBeLessThan(ahead)
    expect(m.at('a', 5, 5, 3 * TICK_MS + EASE_MS)).toEqual([5, 5])
    expect(m.moving(3 * TICK_MS + EASE_MS)).toBe(false)
  })

  it('eases a token that turned onto its new way, keeping its pace', () => {
    const m = walkEast(2)
    const [ax, ay] = m.at('a', 5, 5, 3 * TICK_MS)
    // Tick 3: it turned south on (5, 5), its new way just found.
    m.update([going('a', 5, 5, [[5, 6]], 0)], 3 * TICK_MS)
    const [bx, by] = m.at('a', 5, 5, 3 * TICK_MS)
    expect(bx).toBeCloseTo(ax)
    expect(by).toBeCloseTo(ay)
    const [x, y] = m.at('a', 5, 5, 3 * TICK_MS + EASE_MS)
    expect(x).toBeCloseTo(5)
    expect(y).toBeCloseTo(5 + 0.25 * (EASE_MS / TICK_MS))
  })

  it('draws a token that jumped off its way in place', () => {
    const m = walkEast(2)
    m.update([going('a', 20, 20, [[21, 20]], 0)], 3 * TICK_MS)
    expect(m.at('a', 20, 20, 3 * TICK_MS)).toEqual([20, 20])
  })

  it('waits at the map edge rather than run across the map, and is in place over it', () => {
    const m = new Motion()
    m.update([going('a', 63, 5, [[0, 5]], 0.5)], 0)
    expect(m.at('a', 63, 5, TICK_MS / 2)).toEqual([63, 5])
    m.update([going('a', 0, 5, [[1, 5]], 0.5)], TICK_MS)
    expect(m.at('a', 0, 5, TICK_MS)).toEqual([0.5, 5])
  })
})

/** A way with corners: five east, four south, then diagonally on, as a rider's round a wall. */
const CORNERS: [number, number][] = [
  [5, 5],
  ...[6, 7, 8, 9, 10].map((x): [number, number] => [x, 5]),
  ...[6, 7, 8, 9].map((y): [number, number] => [10, y]),
  ...[1, 2, 3, 4, 5, 6].map((i): [number, number] => [10 + i, 9 + i]),
]

/** The state of a token `d` tiles along `way`. */
function along(way: [number, number][], d: number): Token {
  let i = 0
  for (; i < way.length - 1; i++) {
    const [a, b] = [way[i]!, way[i + 1]!]
    const len = a[0] !== b[0] && a[1] !== b[1] ? DIAGONAL_STEP : 1
    if (d < len) break
    d -= len
  }
  const [x, y] = way[i]!
  return i === way.length - 1 ? token('a', x, y) : going('a', x, y, way.slice(i + 1), d)
}

/** How far (x, y) is from the nearest point of the line over `way`. */
function offWay(way: [number, number][], [x, y]: readonly [number, number]): number {
  let least = Infinity
  for (let i = 1; i < way.length; i++) {
    const [[ax, ay], [bx, by]] = [way[i - 1]!, way[i]!]
    const f = ((x - ax) * (bx - ax) + (y - ay) * (by - ay)) / ((bx - ax) ** 2 + (by - ay) ** 2)
    const u = Math.min(1, Math.max(0, f))
    least = Math.min(least, Math.hypot(x - ax - u * (bx - ax), y - ay - u * (by - ay)))
  }
  return least
}

/** The drawn places of a token whose states are `shown`, one a tick, frame by frame. */
function frames(shown: Token[], each = 20): (readonly [number, number])[] {
  const m = new Motion()
  return shown.flatMap((t, i) => {
    m.update([t], i * TICK_MS)
    return Array.from({ length: each }, (_, f) => m.at('a', t.x, t.y, (i + f / each) * TICK_MS))
  })
}

/** The longest way drawn between two frames, in tiles. */
const longestHop = (drawn: (readonly [number, number])[]) =>
  Math.max(...drawn.slice(1).map(([x, y], i) => Math.hypot(x - drawn[i]![0], y - drawn[i]![1])))

describe('Motion of a token faster than a tile a tick (CONTEXT.md: Motion on the map)', () => {
  it.each([0.53, 1.39, 2.4, 3.12])('keeps to its way round corners at %s tiles a tick', (pace) => {
    const states = Array.from({ length: 14 }, (_, i) => along(CORNERS, i * pace))
    const drawn = frames([token('a', 5, 5), ...states])
    for (const at of drawn) expect(offWay(CORNERS, at)).toBeLessThan(1e-6)
    // Never a jump: no frame of a twentieth of a tick goes further than setting off in a hurry.
    expect(longestHop(drawn)).toBeLessThan((4 * pace) / 20 + 0.01)
  })

  it('moves at an even pace once on its way', () => {
    const states = Array.from({ length: 6 }, (_, i) => along(CORNERS, i * 2.4))
    const drawn = frames(states).slice(40, 80)
    const hops = drawn.slice(1).map(([x, y], i) => Math.hypot(x - drawn[i]![0], y - drawn[i]![1]))
    // Straight stretches, so a frame across a corner is a little shorter as the crow flies.
    for (const hop of hops) expect(hop).toBeLessThanOrEqual(2.4 / 20 + 1e-6)
    expect(hops.filter((h) => Math.abs(h - 2.4 / 20) < 1e-6).length).toBeGreaterThan(30)
  })

  it('keeps to its way when the ground slows it down or it stops at a corner', () => {
    const at = [0, 2.4, 4.8, 5.2, 5.6, 6]
    const drawn = frames(at.map((d) => along(CORNERS, d)))
    for (const p of drawn) expect(offWay(CORNERS, p)).toBeLessThan(1e-6)
    const stopped = frames([along(CORNERS, 1.9), along(CORNERS, 4.3), token('a', 10, 5)])
    for (const p of stopped) expect(offWay(CORNERS, p)).toBeLessThan(1e-6)
    expect(stopped.at(-1)![0]).toBeCloseTo(10, 1)
  })

  it('goes back to where it turned rather than across, when it was drawn too far', () => {
    // East at 2.4 a tick, drawn on to (9.8, 5); the next state has it turned south at (8, 5).
    const south: [number, number][] = [
      [8, 5],
      [8, 6],
      [8, 7],
      [8, 8],
      [8, 9],
    ]
    const drawn = frames([
      along(CORNERS, 0),
      along(CORNERS, 2.4),
      going('a', 8, 6, south.slice(2), 0),
    ])
    for (const p of drawn) {
      expect(Math.min(offWay(CORNERS, p), offWay(south, p))).toBeLessThan(1e-6)
    }
  })

  it('arrives and sets off again on a new way in one tick without a jump', () => {
    const next: [number, number][] = [
      [10, 9],
      [10, 10],
      [10, 11],
      [10, 12],
      [10, 13],
      [10, 14],
    ]
    const first = CORNERS.slice(0, 10)
    const drawn = frames([along(first, 6), along(first, 8.4), along(next, 1.8), along(next, 4.2)])
    for (const p of drawn) expect(Math.min(offWay(first, p), offWay(next, p))).toBeLessThan(1e-6)
    expect(longestHop(drawn)).toBeLessThan(0.5)
  })
})

describe('motionTokens', () => {
  const walk = (path: [number, number][] | null): ResidentOrder => ({
    kind: 'walkTo',
    target: { x: 9, y: 9 },
    path,
    progress: 0.5,
  })
  const resident = (id: string, order: ResidentOrder | null, more: object = {}) =>
    ({ id, x: 5, y: 5, order, ...more }) as never

  it('gives a walker their way and one standing none', () => {
    const [a, b] = motionTokens({
      residents: [resident('a', walk([[6, 5]])), resident('b', null)],
      horses: [],
      carriages: [],
    })
    expect(a!.way).toEqual({ path: [[6, 5]], progress: 0.5 })
    expect(b!.way).toBeUndefined()
  })

  it('gives no way to a fetch order taking goods, nor while the path is being found', () => {
    const fetch: ResidentOrder = {
      kind: 'fetch',
      goods: {},
      from: { kind: 'storage', storageId: 's' },
      phase: 'taking',
      path: [[6, 5]],
      progress: 0,
    }
    const [a, b] = motionTokens({
      residents: [resident('a', fetch), resident('b', walk(null))],
      horses: [],
      carriages: [],
    })
    expect(a!.way).toBeUndefined()
    expect(b!.way).toBeUndefined()
  })

  it('moves a carriage, its horse and its passengers along the way its driver drives', () => {
    const drive: ResidentOrder = {
      kind: 'drive',
      carriageId: 'k',
      target: { x: 9, y: 9 },
      path: [[6, 5]],
      progress: 0.2,
    }
    const tokens = motionTokens({
      residents: [resident('d', drive), resident('p', null, { aboard: 'k' })],
      horses: [{ id: 'h', x: 5, y: 5 } as never],
      carriages: [{ id: 'k', x: 5, y: 5, horseId: 'h' } as never],
    })
    expect(tokens).toHaveLength(4)
    for (const t of tokens) expect(t.way, t.id).toEqual({ path: [[6, 5]], progress: 0.2 })
  })

  it('moves a boat and everyone aboard along the way its rower rows (CONTEXT.md: Rowing)', () => {
    const row: ResidentOrder = {
      kind: 'row',
      vesselId: 'boat1',
      target: { x: 9, y: 9 },
      path: [[6, 5]],
      progress: 0.3,
    }
    const tokens = motionTokens({
      residents: [
        resident('r', row, { aboard: 'boat1' }),
        resident('p', null, { aboard: 'boat1' }),
      ],
      horses: [],
      carriages: [],
      vessels: [{ id: 'boat1', x: 5, y: 5 } as never],
    })
    expect(tokens).toHaveLength(3)
    for (const t of tokens) expect(t.way, t.id).toEqual({ path: [[6, 5]], progress: 0.3 })
  })

  it('moves a ship and everyone aboard along the way its captain sails (CONTEXT.md: Sailing)', () => {
    const sail: ResidentOrder = {
      kind: 'sail',
      vesselId: 'ship1',
      target: { x: 9, y: 9 },
      path: [[6, 5]],
      progress: 0.4,
    }
    const tokens = motionTokens({
      residents: [
        resident('c', sail, { aboard: 'ship1' }),
        resident('h', null, { aboard: 'ship1' }),
      ],
      horses: [],
      carriages: [],
      vessels: [{ id: 'ship1', x: 5, y: 5 } as never],
    })
    expect(tokens).toHaveLength(3)
    for (const t of tokens) expect(t.way, t.id).toEqual({ path: [[6, 5]], progress: 0.4 })
  })

  it('moves a ridden horse along the way of its rider', () => {
    const tokens = motionTokens({
      residents: [resident('r', walk([[6, 5]]), { riding: 'h' })],
      horses: [{ id: 'h', x: 5, y: 5 } as never],
      carriages: [],
    })
    expect(tokens.find((t) => t.id === 'h')!.way).toEqual({ path: [[6, 5]], progress: 0.5 })
  })
})
