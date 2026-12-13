import { describe, expect, it } from 'vitest'
import {
  insideCityLine,
  pickHint,
  pickPrompt,
  pickTakesCity,
  pickTap,
  pickTarget,
  picksWallLine,
} from './pick-mode.js'
import type { Plan } from '../queue/plan-step.js'

const none = {
  picking: false,
  groupPicking: false,
  isGroup: false,
  armyPick: undefined,
  paramPick: undefined,
} as const

describe('pickTarget', () => {
  it('waits for nothing when no order needs a target', () => {
    expect(pickTarget(none)).toBeUndefined()
  })

  it('waits for the picked resident’s target', () => {
    expect(pickTarget({ ...none, picking: 'walk' })).toEqual({ kind: 'resident', mode: 'walk' })
  })

  it('waits for the group’s target only while a group is picked', () => {
    expect(pickTarget({ ...none, groupPicking: 'build', isGroup: true })).toEqual({
      kind: 'group',
      mode: 'build',
    })
    expect(pickTarget({ ...none, groupPicking: 'build' })).toBeUndefined()
    expect(pickTarget({ ...none, picking: 'walk', isGroup: true })).toBeUndefined()
  })

  it('puts a script param and an army before the resident’s order', () => {
    const param = { name: 'home', type: 'storage' } as const
    expect(pickTarget({ ...none, picking: 'walk', paramPick: param })).toEqual({
      kind: 'param',
      param,
    })
    const armyPick = { armyId: 'a1', kind: 'armyGuard' } as const
    expect(pickTarget({ ...none, picking: 'walk', armyPick })).toEqual({
      kind: 'army',
      mode: 'armyGuard',
    })
  })

  it('waits for a place of a step planned with Add step, for a resident or a group', () => {
    const plan: Plan = { kind: 'work', picked: [] }
    const target = { kind: 'plan', prompt: 'the workplace to work' }
    expect(pickTarget({ ...none, plan })).toEqual(target)
    expect(pickTarget({ ...none, plan, groupPicking: 'walk', isGroup: true })).toEqual(target)
    // Once its places are picked, the card asks for the rest.
    const picked: Plan = { kind: 'work', picked: [{ x: 1, y: 1, id: 'f1' }] }
    expect(pickTarget({ ...none, plan: picked, isGroup: true })).toBeUndefined()
  })
})

describe('pickPrompt', () => {
  it('says click with a mouse and tap on a touch screen', () => {
    const walk = { kind: 'resident', mode: 'walk' } as const
    expect(pickPrompt(walk, false)).toBe('Click where to walk')
    expect(pickPrompt(walk, true)).toBe('Tap where to walk')
  })

  it('names the param a script waits for', () => {
    const target = { kind: 'param', param: { name: 'home', type: 'storage' } } as const
    expect(pickPrompt(target, false)).toBe('Click the storage, stable or carriage for home')
  })

  it('asks for a Build line’s start, then its end', () => {
    expect(pickPrompt({ kind: 'resident', mode: 'wallFrom' }, true)).toBe(
      'Tap where the wall starts',
    )
    expect(pickPrompt({ kind: 'resident', mode: 'wallTo' }, true)).toBe('Tap where the wall ends')
  })

  it('says what a group or army order waits for', () => {
    expect(pickPrompt({ kind: 'group', mode: 'work' }, true)).toBe('Tap the workplace they work')
    expect(pickPrompt({ kind: 'army', mode: 'armyWalkTo' }, false)).toBe(
      'Click where the army marches',
    )
  })
})

describe('a click or tap while picking', () => {
  const tile = { x: 4, y: 5 }

  it('picks at once with a mouse, the preview having shown under the pointer', () => {
    expect(pickTap(undefined, tile, false)).toEqual({ pick: tile })
  })

  it('previews the first tap on a touch screen, and moves the preview with a tap elsewhere', () => {
    expect(pickTap(undefined, tile, true)).toEqual({ preview: tile })
    expect(pickTap(tile, { x: 9, y: 9 }, true)).toEqual({ preview: { x: 9, y: 9 } })
  })

  it('picks the tile previewed on a second tap there', () => {
    expect(pickTap(tile, { ...tile }, true)).toEqual({ pick: tile })
  })
})

describe('a realm order picking its place', () => {
  it('waits for where the kind goes, and says why the last tile would not do', () => {
    const target = pickTarget({ ...none, realm: { building: 'house' } })
    expect(target).toEqual({ kind: 'realm', building: 'house' })
    expect(pickPrompt(target!, true)).toBe('Tap where the house goes')
    expect(pickHint(target!)).toBe('Then who builds it: the nearest idle residents are ticked.')
    const missed = { kind: 'realm', building: 'house', error: 'it is not in a city' } as const
    expect(pickHint(missed)).toBe('Not there: it is not in a city.')
  })
})

describe('a realm order’s Walk to picking its place', () => {
  it('waits for where to walk to, then who walks there', () => {
    const target = pickTarget({ ...none, realm: {} })
    expect(target).toEqual({ kind: 'realm' })
    expect(pickPrompt(target!, false)).toBe('Click where to walk to')
    expect(pickHint(target!)).toBe('Then who walks there: the nearest idle resident is ticked.')
  })
})

describe('a realm order picking a road or wall line', () => {
  it('waits for where the line starts, then where it ends', () => {
    const start = pickTarget({ ...none, realmLine: { building: 'road' } })
    expect(start).toEqual({ kind: 'realmLine', building: 'road' })
    expect(pickPrompt(start!, false)).toBe('Click where the road starts')
    expect(pickHint(start!)).toBe('Then where it ends, then who builds it.')
    const end = { kind: 'realmLine', building: 'wall', from: { x: 1, y: 2 } } as const
    expect(pickPrompt(end, true)).toBe('Tap where the wall ends')
    expect(pickHint(end)).toMatch(/^Straight or diagonal, at most \d+ tiles; then who builds it/)
  })

  it('says why the last line would not do', () => {
    const missed = {
      kind: 'realmLine',
      building: 'road',
      from: { x: 1, y: 2 },
      error: 'no road to build on that line',
    } as const
    expect(pickHint(missed)).toBe('No line there: no road to build on that line.')
  })

  it('offers the wall’s material, not the road’s', () => {
    expect(picksWallLine({ kind: 'realmLine', building: 'wall' })).toBe(true)
    expect(picksWallLine({ kind: 'realmLine', building: 'road' })).toBe(false)
  })
})

describe('building from a resident’s card on a tile picked on the map (play test, 2026-12-12)', () => {
  it('asks where to build and says they walk there', () => {
    const target = pickTarget({
      picking: 'buildAt',
      groupPicking: false,
      isGroup: false,
      armyPick: undefined,
      paramPick: undefined,
    })
    expect(target).toEqual({ kind: 'resident', mode: 'buildAt' })
    expect(pickPrompt(target!, false)).toBe('Click where to build it, or a site of it to join')
    expect(pickHint(target!)).toMatch(/walk there and build it/)
  })
})

describe('pickTakesCity', () => {
  it('takes a city’s emblem for a place to go: its town hall', () => {
    expect(pickTakesCity({ kind: 'resident', mode: 'walk' })).toBe(true)
    expect(pickTakesCity({ kind: 'group', mode: 'drive' })).toBe(true)
    expect(pickTakesCity({ kind: 'army', mode: 'armyWalkTo' })).toBe(true)
    // A realm order's Walk to.
    expect(pickTakesCity({ kind: 'realm' })).toBe(true)
    const walk: Plan = { kind: 'walk', picked: [] }
    expect(pickTakesCity({ kind: 'plan', prompt: 'where to walk' }, walk)).toBe(true)
    // Relocate picks the city itself.
    const relocate: Plan = { kind: 'relocate', picked: [] }
    expect(pickTakesCity({ kind: 'plan', prompt: 'the city' }, relocate)).toBe(true)
  })

  it('needs the city view for something inside a city', () => {
    expect(pickTakesCity({ kind: 'realm', building: 'storage' })).toBe(false)
    expect(pickTakesCity({ kind: 'realm', vehicle: 'haul' })).toBe(false)
    expect(pickTakesCity({ kind: 'realmLine', building: 'road' })).toBe(false)
    expect(pickTakesCity({ kind: 'group', mode: 'storeAt' })).toBe(false)
    expect(pickTakesCity({ kind: 'group', mode: 'work' })).toBe(false)
    expect(pickTakesCity({ kind: 'resident', mode: 'roadFrom' })).toBe(false)
    const param = { name: 'storage', type: 'storage' } as const
    expect(pickTakesCity({ kind: 'param', param })).toBe(false)
    const build: Plan = { kind: 'build', picked: [] }
    expect(pickTakesCity({ kind: 'plan', prompt: 'where to build' }, build)).toBe(false)
  })
})

describe('insideCityLine', () => {
  it('says to pick it in the city view, or why that city can’t be entered', () => {
    expect(insideCityLine('Northam IV', undefined)).toBe(
      'That is inside Northam IV: pick it in its city view. Enter it and this pick stays.',
    )
    expect(insideCityLine('Northam IV', 'Nobody of yours sees this city now.')).toMatch(
      /only as its emblem\. Nobody of yours/,
    )
  })
})
