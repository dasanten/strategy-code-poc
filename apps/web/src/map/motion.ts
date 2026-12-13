import { TICK_MS } from '@csp/balance'
import { drivenCarriageId } from '../transport/carriages.js'
import type { Resident, ResidentOrder } from '@csp/shared-types'
import { residentActivity } from './figures.js'
import type { MapWorld } from './map-world.js'
import { drawnAt, follow, inPlace, movesUntil, type Going, type Track } from './track.js'

/**
 * How long a token whose way isn't known takes to glide from one tile to the next (`CONTEXT.md`:
 * Motion on the map): the tick, so it arrives about when the next state does.
 */
export const GLIDE_MS = TICK_MS

/** A token in a state the map was given: a resident, horse or carriage, its tile and its way. */
export interface Token {
  id: string
  x: number
  y: number
  way?: Going
}

/**
 * Where the tokens are between ticks (`CONTEXT.md`: Motion on the map). The world moves once a
 * tick, by several tiles for the fastest, but a token on its way (`Token.way`) is drawn moving
 * steadily along it at the pace seen over the last states, across tile edges and round corners.
 * When the next state disagrees (it stopped, turned, went faster or slower) the token makes up for
 * it along the tiles it went (`follow`). A token with no way that moved glides to its new tile over
 * the tick. A token that moved further than anybody can in a tick, wrapped around the map edge or
 * just appeared is drawn in place. Pure drawing: the world and what it sends change nothing. Times
 * are in ms on one clock (`performance.now()`).
 */
export class Motion {
  /** Every token's line in the latest state, by id. */
  private tracks = new Map<string, Track>()
  /** Until when something moves: the map wants frames until then. */
  private until = -Infinity

  /** Takes the state that arrived at `now`. */
  update(tokens: Iterable<Token>, now: number): void {
    const tracks = new Map<string, Track>()
    this.until = -Infinity
    for (const t of tokens) {
      const old = this.tracks.get(t.id)
      const track = old ? follow(old, t, now) : inPlace(t, now)
      tracks.set(t.id, track)
      this.until = Math.max(this.until, movesUntil(track))
    }
    this.tracks = tracks
  }

  /**
   * Where the token `id`, on tile (x, y) in the latest state, is drawn at `now`: in tile units,
   * along its way, on its way from the tile it left, or in place.
   */
  at(id: string, x: number, y: number, now: number): readonly [number, number] {
    const track = this.tracks.get(id)
    return track ? drawnAt(track, now).at : [x, y]
  }

  /** Whether the token `id` is on its way at `now`: moving along it, gliding or catching up. */
  gliding(id: string, now: number): boolean {
    const track = this.tracks.get(id)
    return track !== undefined && now < movesUntil(track)
  }

  /** Whether a token is still on its way at `now`: the map wants another frame. */
  moving(now: number): boolean {
    return now < this.until
  }
}

/** The orders that go along a path. */
type WithPath = Extract<ResidentOrder, { path: unknown }>

/**
 * Whether an order that goes along a path goes along it now: each such kind says, so a new one
 * fails typecheck until it does (T121.8).
 */
const MOVES_NOW: { [K in WithPath['kind']]: (o: Extract<WithPath, { kind: K }>) => boolean } = {
  walkTo: () => true,
  drive: () => true,
  relocate: () => true,
  attack: () => true,
  row: () => true,
  sail: () => true,
  crew: () => true,
  push: () => true,
  haul: (o) => o.phase === 'driving',
  haulByWater: (o) => o.phase === 'driving',
  store: (o) => o.phase === 'walking',
  fetch: (o) => o.phase === 'walking',
  roadLine: (o) => o.phase === 'walking',
  wallLine: (o) => o.phase === 'walking',
}

/**
 * The way a resident's order goes along while they walk or drive it (`CONTEXT.md`: Motion on the
 * map): walk to, drive, haul, Store, Fetch, a road or wall line, going after someone.
 */
function goingOf(order: ResidentOrder | null | undefined): Going | undefined {
  const o = order
  if (!o || !('path' in o) || !o.path || o.path.length === 0) return undefined
  const now = MOVES_NOW[o.kind] as (o: WithPath) => boolean
  return now(o) ? { path: o.path, progress: o.progress } : undefined
}

/**
 * The tokens of a state, each with the way it goes (`CONTEXT.md`: Motion on the map): a resident's
 * own, a carriage's and its passengers' its driver's, a hitched horse's its carriage's, a ridden
 * horse's its rider's, a boat's and everyone's aboard it its rower's (`CONTEXT.md`: Rowing). So
 * riders and passengers move with their horse, carriage or boat.
 */
export function motionTokens(
  world: Pick<MapWorld, 'residents' | 'horses' | 'carriages' | 'vessels'>,
): Token[] {
  const byCarriage = new Map<string, Going | undefined>()
  const byHorse = new Map<string, Going | undefined>()
  for (const r of world.residents) {
    const carriage = drivenCarriageId(r)
    if (carriage !== undefined) byCarriage.set(carriage, goingOf(r.order))
    // A boat goes the way its rower rows (on a haul route too), a ship the way its captain sails
    // (`CONTEXT.md`: Rowing, Haul route by water, Sailing).
    if (r.order?.kind === 'row' || r.order?.kind === 'haulByWater' || r.order?.kind === 'sail') {
      byCarriage.set(r.order.vesselId, goingOf(r.order))
    }
    if (r.riding !== undefined) byHorse.set(r.riding, goingOf(r.order))
  }
  for (const k of world.carriages) {
    if (k.horseId !== null && byCarriage.has(k.id)) byHorse.set(k.horseId, byCarriage.get(k.id))
  }
  const token = (id: string, x: number, y: number, way: Going | undefined): Token =>
    way ? { id, x, y, way } : { id, x, y }
  return [
    ...world.residents.map((r) =>
      token(r.id, r.x, r.y, r.aboard !== undefined ? byCarriage.get(r.aboard) : goingOf(r.order)),
    ),
    ...world.horses.map((h) => token(h.id, h.x, h.y, byHorse.get(h.id))),
    ...world.carriages.map((k) => token(k.id, k.x, k.y, byCarriage.get(k.id))),
    ...(world.vessels ?? []).map((v) => token(v.id, v.x, v.y, byCarriage.get(v.id))),
  ]
}

/** How far a resident at work sways on their tile, in tiles: a few pixels. */
export const WORK_SWAY = 0.06

/** How long one sway of a resident at work takes, in ms. */
export const WORK_SWAY_MS = 1400

/** A phase from 0 to 1 out of a token's id, so a crew does not sway in lockstep. */
function phaseOf(id: string): number {
  let h = 0
  for (let i = 0; i < id.length; i++) h = (h * 31 + id.charCodeAt(i)) >>> 0
  return (h % 1000) / 1000
}

/**
 * How far a resident is drawn off their spot at `now` (`CONTEXT.md`: Motion on the map), in
 * tiles: one at work (`residentActivity`) sways side to side and bobs, from the animation clock
 * and seeded by their id; anyone else keeps still. One sine per token.
 */
export function workSway(
  r: Pick<Resident, 'id' | 'order' | 'carried' | 'x' | 'y' | 'riding'>,
  now: number,
): readonly [number, number] {
  if (residentActivity(r) !== 'working') return [0, 0]
  const s = Math.sin(2 * Math.PI * (now / WORK_SWAY_MS + phaseOf(r.id)))
  return [WORK_SWAY * s, -WORK_SWAY * 0.6 * s * s]
}
