import { CITY_AREA_MARGIN, CITY_REACH_WALK } from '@csp/balance'
import { ReachIndex, type ReachBuilding } from '@csp/lang-wasm'
import { describe, expect, it } from 'vitest'

const at = (kind: ReachBuilding['kind'], x: number, cityId: string | null): ReachBuilding => ({
  kind,
  x,
  y: 100,
  cityId,
})

describe('the reach of a city, as csp-sim has it', () => {
  it('holds its area, a workplace a short walk beyond it and nothing further', () => {
    // The house covers 100 and 101.
    const edge = 101 + CITY_AREA_MARGIN
    const reaches = new ReachIndex(
      [
        at('house', 100, 'c3'),
        at('farm', edge - 1, 'c3'),
        at('mine', edge + CITY_REACH_WALK, null),
        { ...at('mine', 150, null), site: { delivered: {}, work: 0 } },
        { ...at('mine', 160, null), ruinedAt: 0 },
        at('mine', 600, null),
      ],
      1024,
    )
    expect(reaches.ofBuildings()).toEqual(['c3', 'c3', 'c3', null, null, null])
    reaches.free()
  })

  it('holds its own people on their way to work, and strangers only in the city or at work', () => {
    const reaches = new ReachIndex([at('house', 100, 'c3'), at('mine', 160, null)], 1024)
    const stranger = { x: 130, y: 100 }
    expect(
      reaches.ofThings([
        { ...stranger, cityId: 'c3' },
        stranger,
        { ...stranger, cityId: 'elsewhere' },
        { x: 102, y: 103 },
        { x: 161, y: 101, cityId: null },
      ]),
    ).toEqual(['c3', null, null, 'c3', 'c3'])
  })

  it('is nowhere without a city', () => {
    const reaches = new ReachIndex([at('mine', 160, null)], 1024)
    expect(reaches.ofBuildings()).toEqual([null])
    expect(reaches.ofThings([{ x: 160, y: 100, cityId: 'c3' }])).toEqual([null])
  })
})
