import { describe, expect, it } from 'vitest'
import {
  DIAGONAL_STEP,
  FAR_FROM_STORAGE_GAME_HOURS,
  TERRAIN_SPEED,
  TICKS_PER_GAME_HOUR,
  WALK_TICKS_PER_TILE,
} from '@csp/balance'
import { Terrain } from '../world/terrain.js'
import { tripHomeLines } from '../screen/selection/building-lines.js'
import { tripHomeTicks } from './trip-home.js'

const plains = { ground: () => Terrain.Plains, blocked: () => false }

describe('the trip from a workplace to the nearest storage (CONTEXT.md: Storage)', () => {
  it('walks to the nearest storage at an average walker’s pace on the ground it crosses', () => {
    const far = { x: 50, y: 10 }
    const near = { x: 10, y: 20 }
    expect(tripHomeTicks(200, { x: 10, y: 10 }, [far, near], plains)).toBeCloseTo(
      10 * WALK_TICKS_PER_TILE,
    )
    const hills = { ground: () => Terrain.Hills, blocked: () => false }
    expect(tripHomeTicks(200, { x: 0, y: 0 }, [{ x: 3, y: 3 }], hills)).toBeCloseTo(
      (3 * DIAGONAL_STEP * WALK_TICKS_PER_TILE) / TERRAIN_SPEED[Terrain.Hills]!,
    )
  })

  it('is unknown without a storage', () => {
    expect(tripHomeTicks(200, { x: 0, y: 0 }, [], plains)).toBeUndefined()
    expect(tripHomeLines(undefined)).toEqual([])
  })

  it('says the trip, and beyond the limit suggests a storage beside it', () => {
    const limit = FAR_FROM_STORAGE_GAME_HOURS * TICKS_PER_GAME_HOUR
    expect(tripHomeLines(limit)).toHaveLength(1)
    expect(tripHomeLines(limit)[0]).toMatch(/^Trip to the nearest storage: about \d+ min \(/)
    const far = tripHomeLines(limit + 1)
    expect(far[1]).toBe('Far from a storage: a storage built beside it saves the walks home')
  })
})
