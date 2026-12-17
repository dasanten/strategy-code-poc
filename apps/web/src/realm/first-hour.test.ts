import { describe, expect, it } from 'vitest'
import { FOOD_LOW_DAYS, TICKS_PER_GAME_DAY } from '@csp/balance'
import { FIRST_DAY_LINES, FIRST_HOUR_STEPS } from '@csp/shared-types'
import type { FirstDay, FirstHour, Resident } from '@csp/shared-types'
import {
  firstHourOpen,
  firstHourShown,
  firstHourView,
  foodPromptLine,
  gameDayOf,
  pairToSuggest,
  promptNow,
} from './first-hour.js'

const dayDone: FirstDay = { done: [...FIRST_DAY_LINES], dismissed: false }
const fresh: FirstHour = { done: [], hidden: false }

describe('the first-hour card', () => {
  it('waits for the first-day card to be done or dismissed', () => {
    expect(firstHourShown(fresh, { done: [], dismissed: false })).toBe(false)
    expect(firstHourShown(fresh, dayDone)).toBe(true)
    expect(firstHourShown(fresh, { done: [], dismissed: true })).toBe(true)
  })

  it('hides for now and opens again while steps are left', () => {
    const hidden = { ...fresh, hidden: true }
    expect(firstHourShown(hidden, dayDone)).toBe(false)
    expect(firstHourOpen(hidden, dayDone)).toBe(true)
  })

  it('goes once every step is ticked', () => {
    const all: FirstHour = { done: [...FIRST_HOUR_STEPS], hidden: false }
    expect(firstHourShown(all, dayDone)).toBe(false)
    expect(firstHourOpen(all, dayDone)).toBe(false)
  })

  it('leads to an Academy and a first topic once Stone is coming in', () => {
    const order = firstHourView(fresh).steps.map((s) => s.step)
    expect(order.slice(0, 5)).toEqual([
      'findStone',
      'buildAway',
      'storageAway',
      'academy',
      'research',
    ])
    const research = firstHourView(fresh).steps.find((s) => s.step === 'research')!
    expect(research.label).toBe('Research a topic')
  })

  it('says why each step matters and where to click, and which is next', () => {
    const view = firstHourView({ done: ['findStone', 'pair'], hidden: false })
    expect(view.ticked).toBe(2)
    expect(view.next).toBe('buildAway')
    for (const s of view.steps) {
      expect(s.why.length).toBeGreaterThan(0)
      expect(s.where.length).toBeGreaterThan(0)
    }
  })
})

describe('the Pairing prompt', () => {
  const r = (id: string, more: Partial<Resident> = {}) =>
    ({ id, name: id, cityId: 'c1', bornAt: -100 * TICKS_PER_GAME_DAY * 30, ...more }) as Resident

  it('suggests two grown residents of one city while nobody is paired', () => {
    const pair = pairToSuggest([r('a'), r('b', { cityId: 'c2' }), r('c')], 0)
    expect(pair?.map((x) => x.id)).toEqual(['a', 'c'])
  })

  it('is quiet once someone is paired or carrying a child', () => {
    expect(pairToSuggest([r('a', { pair: { partnerId: 'b', since: 0 } }), r('b'), r('c')], 0)).toBe(
      undefined,
    )
    const carrying = { since: 0, partnerId: 'b', partnerName: 'b' } as Resident['carrying']
    expect(pairToSuggest([r('a', { carrying }), r('b'), r('c')], 0)).toBe(undefined)
  })

  it('is quiet with nobody to pair with', () => {
    expect(pairToSuggest([r('a'), r('b', { cityId: null })], 0)).toBe(undefined)
  })
})

describe('the Food prompt', () => {
  it('speaks when no drifters come for want of a food surplus', () => {
    const line = foodPromptLine(8, { state: 'none', why: 'noFoodSurplus' })
    expect(line).toContain('No drifters come: no food surplus')
    expect(line).toContain('Food for 8 game days')
  })

  it(`speaks with Food for fewer than ${FOOD_LOW_DAYS} game days, whatever keeps drifters away`, () => {
    expect(foodPromptLine(FOOD_LOW_DAYS - 1, { state: 'none', why: 'noFreeHousing' })).toContain(
      `Food for ${FOOD_LOW_DAYS - 1} game days`,
    )
    expect(foodPromptLine(FOOD_LOW_DAYS, { state: 'none', why: 'noFreeHousing' })).toBe(undefined)
  })

  it('is quiet while drifters come', () => {
    expect(foodPromptLine(12, { state: 'onTheWay' })).toBe(undefined)
    expect(foodPromptLine(undefined, undefined)).toBe(undefined)
  })
})

describe('a prompt comes up at most once a game day', () => {
  const day = gameDayOf(3 * TICKS_PER_GAME_DAY + 5)

  it('counts game days from tick 0', () => {
    expect(day).toBe(3)
  })

  it('comes up when its reason holds and stays while it does', () => {
    const first = promptNow(true, undefined, day)
    expect(first.show).toBe(true)
    expect(promptNow(true, first.seen, day).show).toBe(true)
  })

  it('once dismissed, comes back the next game day at the soonest', () => {
    const dismissed = { day, open: false }
    expect(promptNow(true, dismissed, day).show).toBe(false)
    expect(promptNow(true, dismissed, day + 1).show).toBe(true)
  })

  it('once its reason went, doesn’t come back the same game day', () => {
    const shown = promptNow(true, undefined, day).seen
    const gone = promptNow(false, shown, day)
    expect(gone.show).toBe(false)
    expect(promptNow(true, gone.seen, day).show).toBe(false)
    expect(promptNow(true, gone.seen, day + 1).show).toBe(true)
  })
})
