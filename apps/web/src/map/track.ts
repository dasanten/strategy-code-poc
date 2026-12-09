// The line a token is drawn along between ticks (`CONTEXT.md`: Motion on the map): the tiles it
// comes from, the tile it is on and the tiles of its way ahead. Lengths are in tiles, as an order's
// `progress`: a diagonal step is `DIAGONAL_STEP` long.

import { DIAGONAL_STEP, FINE_STEPS, TICK_MS } from '@csp/balance'

type Point = readonly [number, number]

/**
 * How many ticks past the latest state a token goes on along its way: a state a little late keeps
 * it moving, a world that stopped sending does not run it to the end of its way.
 */
export const AHEAD_TICKS = 1.5

/**
 * How long a token a tile or less from where the world says it is takes to get there. One further
 * off takes as much longer, up to a tick, so it hurries rather than darts.
 */
export const EASE_MS = TICK_MS / 2

/** The most ticks between two states a token is still followed over: one state may be missed. */
const MISSED_TICKS = 2

/** A step further than this, in tiles, is one across the map edge: nobody goes as far in a tick. */
const FURTHEST = FINE_STEPS * MISSED_TICKS

/** The way a token is going along: the tiles still to go, and how far into the first step it is. */
export interface Going {
  path: readonly Point[]
  progress: number
}

/** How far a token is drawn from where the world says it is, along its line, getting less. */
interface Lag {
  tiles: number
  ms: number
  /** At an even pace, for a token whose way isn't known; otherwise slowing down into its place. */
  even: boolean
}

export interface Track {
  points: Point[]
  lengths: number[]
  /** For each step, whether it crosses the map edge: the token waits at its start. */
  wraps: boolean[]
  /** Which of `points` is the tile the state shows it on; those after it are its way. */
  tile: number
  /** How far along the line the state that arrived at `since` shows it. */
  along: number
  /** In tiles a tick, as seen over the last states. */
  pace: number
  since: number
  lag: Lag
}

/** Where a token is drawn: past `points[step]` by `rest` tiles. */
interface Spot {
  at: Point
  step: number
  rest: number
}

/** A token's tile and way in a state. */
interface Shown {
  x: number
  y: number
  way?: Going
}

const same = (a: Point, b: Point) => a[0] === b[0] && a[1] === b[1]

/** Tiles between two points, steps along the edges and diagonals. */
function tilesBetween([ax, ay]: Point, [bx, by]: Point): number {
  const [dx, dy] = [Math.abs(ax - bx), Math.abs(ay - by)]
  return Math.max(dx, dy) + (DIAGONAL_STEP - 1) * Math.min(dx, dy)
}

/** Whether a step crosses the map edge, to the neighbour on the far side. */
const crossesEdge = ([ax, ay]: Point, [bx, by]: Point) =>
  Math.max(Math.abs(ax - bx), Math.abs(ay - by)) > FURTHEST

const NO_LAG: Lag = { tiles: 0, ms: 0, even: false }

/** The line from `behind` over the tile a state shows the token on and along its way. */
function line(behind: readonly Point[], { x, y, way }: Shown, pace: number, now: number): Track {
  const points: Point[] = [...behind, [x, y], ...(way?.path ?? [])]
  const lengths: number[] = []
  const wraps: boolean[] = []
  for (let i = 1; i < points.length; i++) {
    const wrap = crossesEdge(points[i - 1]!, points[i]!)
    wraps.push(wrap)
    // Across the edge it is one step too, its length read the short way round.
    lengths.push(
      wrap ? edgeStep(points[i - 1]!, points[i]!) : tilesBetween(points[i - 1]!, points[i]!),
    )
  }
  let along = way ? Math.max(0, way.progress) : 0
  for (let i = 0; i < behind.length; i++) along += lengths[i]!
  return { points, lengths, wraps, tile: behind.length, along, pace, since: now, lag: NO_LAG }
}

/** The length of a step across the map edge: diagonal when it changes both ways. */
const edgeStep = ([ax, ay]: Point, [bx, by]: Point) => (ax !== bx && ay !== by ? DIAGONAL_STEP : 1)

/** How much of a lag is left `u` of the way through it, from 1 down to 0. */
function lagLeft(u: number, even: boolean): number {
  if (u >= 1) return 0
  const v = Math.max(0, u)
  return even ? 1 - v : 1 - v * v * (3 - 2 * v)
}

/** Where a token on `t` is drawn at `now`. */
export function drawnAt(t: Track, now: number): Spot {
  const since = Math.max(0, now - t.since)
  const ahead = t.pace * Math.min(AHEAD_TICKS, since / TICK_MS)
  const lag = t.lag.tiles === 0 ? 0 : t.lag.tiles * lagLeft(since / t.lag.ms, t.lag.even)
  let rest = Math.max(0, t.along + ahead + lag)
  for (let i = 0; i < t.lengths.length; i++) {
    const [ax, ay] = t.points[i]!
    if (t.wraps[i]) return { at: [ax, ay], step: i, rest: 0 }
    const len = t.lengths[i]!
    if (rest < len) {
      const [bx, by] = t.points[i + 1]!
      const f = rest / len
      return { at: [ax + (bx - ax) * f, ay + (by - ay) * f], step: i, rest }
    }
    rest -= len
  }
  return { at: t.points.at(-1)!, step: t.points.length - 1, rest: 0 }
}

/** Until when a token on `t` is moving. */
export function movesUntil(t: Track): number {
  const going = t.pace > 0 ? t.since + AHEAD_TICKS * TICK_MS : -Infinity
  return t.lag.tiles === 0 ? going : Math.max(going, t.since + t.lag.ms)
}

/** A token on its tile, its way ahead: just appeared, jumped, or standing. */
export const inPlace = (shown: Shown, now: number): Track => line([], shown, 0, now)

/**
 * The line of a token drawn along `old` until the state that arrived at `now` shows it as `shown`.
 * It is followed along the tiles it went, so it stays on them while it makes up for what the
 * drawing had wrong: one that went further hurries after, one drawn too far goes back, one that
 * turned goes back to the turn. Only where it left its old way does it go straight to its new tile.
 * In place when it went further than anybody can, or over the map edge.
 */
export function follow(old: Track, shown: Shown, now: number): Track {
  const tile: Point = [shown.x, shown.y]
  const ticks = Math.min(MISSED_TICKS, Math.max(1, Math.round((now - old.since) / TICK_MS)))
  const furthest = FINE_STEPS * ticks

  // The tile of the old way nearest its new one: the one it is on, or where it turned off.
  let left = old.tile
  let gap = Infinity
  const last = Math.min(old.points.length - 1, old.tile + furthest)
  for (let i = old.tile; i <= last && gap > 0; i++) {
    const tiles = tilesBetween(old.points[i]!, tile)
    if (tiles < gap) [left, gap] = [i, tiles]
  }
  if (
    crossesEdge(old.points[left]!, tile) ||
    Math.max(...apart(old.points[left]!, tile)) > furthest
  ) {
    return inPlace(shown, now)
  }

  let toTurn = 0
  for (let i = 0; i < left; i++) toTurn += old.lengths[i]!
  const went = toTurn + gap + Math.max(0, shown.way?.progress ?? 0) - old.along
  // One that found a new way starts its step afresh, and keeps the pace it had.
  const pace = shown.way ? (went >= 0 ? went / ticks : old.pace) : 0

  const drawn = drawnAt(old, now)
  const onNewWay =
    gap === 0 &&
    drawn.step >= left &&
    old.points
      .slice(left + 1, drawn.rest > 0 ? drawn.step + 2 : drawn.step + 1)
      .every((p, i) => shown.way?.path[i] !== undefined && same(p, shown.way.path[i]))
  let track: Track
  let lag: number
  if (onNewWay) {
    track = line([], shown, pace, now)
    lag = drawn.rest - track.along
    for (let i = left; i < drawn.step; i++) lag += old.lengths[i]!
  } else {
    // From where it is drawn, on or back along the old way to where it left it.
    const between =
      drawn.step < left
        ? old.points.slice(drawn.step + 1, left + 1)
        : old.points.slice(left, drawn.rest > 0 ? drawn.step + 1 : drawn.step).reverse()
    if (gap === 0) between.pop()
    track = line([drawn.at, ...between], shown, pace, now)
    lag = -track.along
  }
  if (track.wraps.slice(0, track.tile).some(Boolean)) return { ...inPlace(shown, now), pace }
  if (Math.abs(lag) < 1e-3) return track
  // With no way then or now nobody knows its pace: it takes the tick, as the world did.
  const even = !shown.way && old.tile === old.points.length - 1 && gap > 0
  const ms = even ? TICK_MS : Math.min(TICK_MS, EASE_MS * Math.max(1, Math.abs(lag)))
  return { ...track, lag: { tiles: lag, ms, even } }
}

/** How far two tiles are apart along each direction. */
const apart = ([ax, ay]: Point, [bx, by]: Point) => [Math.abs(ax - bx), Math.abs(ay - by)]
