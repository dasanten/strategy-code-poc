import { describe, expect, it } from 'vitest'
import { mirrorOf } from './test-mirror.js'
import { breedProblem, gatesShutTo, keptPair } from './world-rules.js'

/** The checks that read the world, asked of the rules module's mirror (T122.6). */
describe('breeding at a stable (`CONTEXT.md`: Breeding)', () => {
  const stable = { id: 's1', kind: 'stable', cityId: null, x: 4, y: 4 }
  const horse = (id: string, more: object = {}) => ({
    id,
    realmId: 'me',
    x: 4,
    y: 4,
    hunger: 50,
    ...more,
  })
  const breeder = { id: 'b', owner: 'me', x: 4, y: 4 }
  const at = (more: { horses?: object[]; stable?: object; residents?: object[] } = {}) =>
    mirrorOf({
      buildings: [{ ...stable, ...more.stable }],
      horses: more.horses ?? [horse('h1'), horse('h2')],
      residents: more.residents ?? [breeder],
    })
  const me = { realmId: 'me' }

  it('lets two fed horses of the realm in a finished stable be bred', () => {
    at()
    expect(breedProblem('s1', me, 'b', ['h1', 'h2'])).toBeUndefined()
    expect(breedProblem('s1', me, 'b', ['h1'])).toBe('pick two horses')
  })

  it('says why not: unfinished, a horse outside, another realm’s, hungry, taken', () => {
    at({ stable: { site: { delivered: {}, work: 0 } } })
    expect(breedProblem('s1', me, 'b', ['h1', 'h2'])).toBe('the stable isn’t finished')
    at({ horses: [horse('h1'), horse('h2', { x: 20 })] })
    expect(breedProblem('s1', me, 'b', ['h1', 'h2'])).toBe('both horses must stand in the stable')
    at({ horses: [horse('h1'), horse('h2', { realmId: 'them' })] })
    expect(breedProblem('s1', me, 'b', ['h1', 'h2'])).toBe('not horses of your realm')
    at({ horses: [horse('h1'), horse('h2', { hunger: 0 })] })
    expect(breedProblem('s1', me, 'b', ['h1', 'h2'])).toBe('a hungry horse can’t breed')
    const other = {
      id: 'o',
      owner: 'me',
      x: 4,
      y: 4,
      order: {
        kind: 'breed',
        stableId: 's1',
        horseIds: ['h1', 'h2'],
        at: { x: 4, y: 4 },
        progress: 0,
      },
    }
    at({ residents: [breeder, other] })
    expect(breedProblem('s1', me, 'b', ['h1', 'h2'])).toBe('those horses are already being bred')
    expect(breedProblem('s1', me, 'o', ['h1', 'h2'])).toBeUndefined()
    expect(breedProblem('nowhere', me, 'b', ['h1', 'h2'])).toBe('no such stable')
  })

  it('carries on with the pair whose breeding the stable kept', () => {
    const breedings = [{ horseIds: ['h1', 'h2'], progress: 10 }]
    at({ stable: { breedings } })
    expect(keptPair('s1', me, 'b')).toEqual(['h1', 'h2'])
    at()
    expect(keptPair('s1', me, 'b')).toBeUndefined()
  })
})

describe('an NPC city’s gates, shut to an armed outsider (`CONTEXT.md`: NPC city; #1878)', () => {
  // A town hall and a storage inside a ring of wall from 2 to 24, its gate on the south side.
  const ring = [] as { id: string; kind: string; cityId: string; x: number; y: number }[]
  for (let i = 2; i <= 24; i++)
    for (const [x, y] of [
      [i, 2],
      [i, 24],
      [2, i],
      [24, i],
    ] as const)
      if (!ring.some((w) => w.x === x && w.y === y))
        ring.push({
          id: `w${x}-${y}`,
          kind: x === 13 && y === 24 ? 'gate' : 'wall',
          cityId: 'c1',
          x,
          y,
        })
  const city = { id: 'c1', name: 'Northam IV', townHallId: 'th' }
  const inside = [
    { id: 'th', kind: 'townHall', cityId: 'c1', x: 10, y: 10 },
    { id: 's', kind: 'storage', cityId: 'c1', x: 15, y: 10 },
  ]
  const tobin = { id: 't', name: 'Tobin', owner: 'me', x: 13, y: 32 }
  const armed = { ...tobin, carried: { spear: 1 }, equipped: { weapon: 'spear' } }
  const at = (r: object, walls = ring) =>
    mirrorOf({ cities: [city], buildings: [...inside, ...walls], residents: [r] })
  const why = 'Northam IV closes its gates to armed outsiders: take off the weapon to go in'

  it('says why an armed outsider can’t go in', () => {
    at(armed)
    expect(gatesShutTo('t', 15, 10)).toBe(why)
  })

  it('lets them go in unarmed or go elsewhere outside', () => {
    at(tobin)
    expect(gatesShutTo('t', 15, 10)).toBeUndefined()
    at(armed)
    expect(gatesShutTo('t', 16, 32)).toBeUndefined()
  })
})
