import { describe, expect, it } from 'vitest'
import type { MapWorld } from '../map/map-world.js'
import { FAR_SCALE } from '../map/camera.js'
import { ENTER_SCALE } from '../map/city-hold.js'
import {
  ONLY_REMEMBERED,
  cityToShow,
  emblemClicked,
  enterProblem,
  rememberView,
  shownZoom,
  viewAtStart,
} from './entering.js'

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

describe('emblemClicked', () => {
  const shut = { citiesTab: false, openCityId: undefined }
  const open = { citiesTab: true, openCityId: 'npc' }

  it('opens any city’s card first, an NPC city’s too', () => {
    expect(emblemClicked('npc', shut, undefined)).toBe('card')
    expect(emblemClicked('npc', shut, ONLY_REMEMBERED)).toBe('card')
    expect(emblemClicked('npc', { citiesTab: true, openCityId: 'other' }, undefined)).toBe('card')
  })

  it('goes in once its card is open, where the Player may enter it', () => {
    expect(emblemClicked('npc', open, undefined)).toBe('enter')
  })

  it('keeps the card of a city only remembered, which says why it can’t be entered', () => {
    // Play test 2026-12-12: the second click on such a city did nothing.
    expect(emblemClicked('npc', open, ONLY_REMEMBERED)).toBe('card')
  })
})

describe('shownZoom', () => {
  it('shows someone picked nearer than far out, where people aren’t drawn', () => {
    // Play test 2026-12-12: picking a resident far out on a phone seemed not to move the map.
    expect(shownZoom(false, true)?.(1)).toBe(FAR_SCALE)
    expect(shownZoom(false, true)?.(30)).toBe(30)
  })

  it('opens a city view at its own zoom, and leaves the zoom of a mere place', () => {
    expect(shownZoom(true, false)?.(1)).toBe(ENTER_SCALE)
    expect(shownZoom(false, false)).toBeUndefined()
  })
})
