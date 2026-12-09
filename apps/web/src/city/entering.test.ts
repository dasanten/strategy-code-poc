import { describe, expect, it } from 'vitest'
import type { MapWorld } from '../map/map-world.js'
import { ONLY_REMEMBERED, cityToShow, enterProblem, rememberView, viewAtStart } from './entering.js'

const hall = (cityId: string, x: number) => ({
  id: `${cityId}-hall`,
  kind: 'townHall',
  cityId,
  x,
  y: 100,
})
const city = (id: string, realmId: string | null) => ({
  id,
  name: id,
  realmId,
  townHallId: `${id}-hall`,
})

/** The Player's city `home` at 100, an NPC city in sight at 300; the others out of sight: `ally` and the
 * NPC city `friends` in the Player's alliance, `far` and the NPC city `village` not. */
const world = {
  map: { size: 1024 },
  home: { realmId: 'r1', leaderId: null, cityId: 'home', x: 100, y: 100 },
  cities: [city('home', 'r1'), city('seen', null)],
  buildings: [hall('home', 100), hall('seen', 300)],
  lastSeen: {
    cities: [city('ally', 'r2'), city('far', 'r3'), city('friends', null), city('village', null)],
    buildings: [hall('ally', 500), hall('far', 700)],
  },
  diplomacy: { alliance: { members: ['r1', 'r2', 'friends'].map((realmId) => ({ realmId })) } },
  residents: [],
  horses: [],
  carriages: [],
  piles: [],
  armies: [],
  caravans: [],
  traders: [],
} as unknown as MapWorld & { home: { realmId: string; cityId: string | null } }

/** A tab's storage in memory. */
const storage = () => {
  const kept = new Map<string, string>()
  return {
    getItem: (key: string) => kept.get(key) ?? null,
    setItem: (key: string, value: string) => void kept.set(key, value),
  }
}

describe('enterProblem', () => {
  it("lets the Player into their own, their allies' and any city they see", () => {
    for (const id of ['home', 'seen', 'ally', 'friends'])
      expect(enterProblem(world, id)).toBeUndefined()
  })

  it('says why a foreign city they only remember is shut', () => {
    for (const id of ['far', 'village', 'unheard-of']) {
      expect(enterProblem(world, id)).toBe(ONLY_REMEMBERED)
    }
  })
})

describe('cityToShow', () => {
  it('is the city in whose reach the place lies, and none for a place on the land', () => {
    expect(cityToShow(world, { x: 103, y: 100 })).toBe('home')
    expect(cityToShow(world, { x: 303, y: 100 })).toBe('seen')
    expect(cityToShow(world, { x: 200, y: 100 })).toBeUndefined()
  })

  it('is none where the Player can’t enter', () => {
    expect(cityToShow(world, { x: 703, y: 100 })).toBeUndefined()
  })

  it('is none for a resident in reach of home but further than its view goes', () => {
    expect(cityToShow(world, { x: 150, y: 100, cityId: 'home' })).toBeUndefined()
  })
})

describe('viewAtStart', () => {
  it("is a new realm's starting city, and the overview for another", () => {
    expect(viewAtStart(world, true, storage)).toBe('home')
    expect(viewAtStart(world, false, storage)).toBeUndefined()
  })

  it('is the view the tab was in, the overview too', () => {
    const tab = storage()
    rememberView('r1', 'seen', () => tab)
    expect(viewAtStart(world, false, () => tab)).toBe('seen')
    rememberView('r1', undefined, () => tab)
    expect(viewAtStart(world, true, () => tab)).toBeUndefined()
  })

  it('is the overview when that city can no longer be entered', () => {
    const tab = storage()
    rememberView('r1', 'far', () => tab)
    expect(viewAtStart(world, true, () => tab)).toBeUndefined()
  })

  it("forgets another realm's view", () => {
    const tab = storage()
    rememberView('r0', 'seen', () => tab)
    expect(viewAtStart(world, true, () => tab)).toBe('home')
  })
})
