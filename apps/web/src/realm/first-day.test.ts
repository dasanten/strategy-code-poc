import { describe, expect, it } from 'vitest'
import { FIRST_DAY_LINES } from '@csp/shared-types'
import { firstDayPlaces, firstDayShown } from './first-day.js'
import type { FirstDay } from '@csp/shared-types'
const fresh: FirstDay = { done: [], dismissed: false }

describe('the first-day card', () => {
  it('shows for a new Player, with nothing ticked', () => {
    expect(firstDayShown(fresh)).toBe(true)
  })

  it('goes for good once every line is ticked', () => {
    const card: FirstDay = { done: [...FIRST_DAY_LINES], dismissed: false }
    expect(firstDayShown(card)).toBe(false)
  })

  it('goes for good once dismissed, however few lines are ticked', () => {
    expect(firstDayShown({ done: ['claimHorses'], dismissed: true })).toBe(false)
  })
})

describe('what its lines point at', () => {
  const at = (id: string, x: number, cityId: string | null = 'c1') => ({
    id,
    name: id,
    x,
    y: 50.5,
    cityId,
  })
  const world = {
    map: { size: 640 },
    home: { cityId: 'c1', leaderId: 'leader' },
    cities: [{ id: 'c1', name: 'Eastwick', townHallId: 'hall' }],
    buildings: [{ id: 'hall', x: 50, y: 50 }],
    residents: [at('leader', 50.5), at('far', 60.5), at('near', 52.5), at('stranger', 51.5, 'c2')],
  } as unknown as Parameters<typeof firstDayPlaces>[0]

  it('shows the town hall for the horses and the nearest resident who isn’t the Leader', () => {
    const places = firstDayPlaces(world, [])
    expect(places.claimHorses).toEqual({ name: 'Eastwick’s town hall', x: 50, y: 50, cityId: 'c1' })
    expect(places.pickResident).toEqual({ name: 'near', x: 52, y: 50, cityId: 'c1' })
    expect(places.openWiki).toBeUndefined()
  })

  it('counts the way across the map’s edge', () => {
    const atEdge = {
      ...world,
      buildings: [{ id: 'hall', x: 2, y: 50 }],
      residents: [at('inland', 12.5), at('across', 638.5)],
    } as typeof world
    expect(firstDayPlaces(atEdge, []).pickResident?.name).toBe('across')
  })

  it('shows the resident picked', () => {
    expect(firstDayPlaces(world, ['far']).giveOrder?.name).toBe('far')
  })

  it('points at nothing with no home city', () => {
    const homeless = { ...world, home: { ...world.home, cityId: null } }
    expect(firstDayPlaces(homeless, [])).toEqual({})
  })
})
