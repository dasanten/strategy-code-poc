import { describe, expect, it } from 'vitest'
import {
  GAME_DAYS_PER_YEAR,
  TICKS_PER_GAME_HOUR,
  TICKS_PER_GAME_DAY,
  TICKS_PER_GAME_YEAR,
} from '@csp/balance'
import { formatGameTime, gameTime } from '@csp/lang-wasm'
import { CLOCK_TITLE, formatGameTimeShort, gameTimeASecond, gameTimeIn } from './time.js'

describe('game time', () => {
  it('runs 4 game minutes per real second, 1 game day per 6 real minutes, 420 game days a year', () => {
    expect(TICKS_PER_GAME_DAY).toBe(6 * 60)
    expect(TICKS_PER_GAME_YEAR).toBe(42 * 60 * 60)
    expect(GAME_DAYS_PER_YEAR).toBe(420)
    expect(TICKS_PER_GAME_HOUR).toBe(15)
  })

  it('starts at year 1, day 1, midnight', () => {
    expect(gameTime(0)).toEqual({ year: 1, day: 1, hour: 0, minute: 0 })
  })

  it('counts hours and minutes within a day', () => {
    expect(gameTime(TICKS_PER_GAME_HOUR)).toEqual({ year: 1, day: 1, hour: 1, minute: 0 })
    // Half a game day is noon; a real second is four game minutes.
    expect(gameTime(TICKS_PER_GAME_DAY / 2 + 5)).toEqual({ year: 1, day: 1, hour: 12, minute: 20 })
    expect(gameTime(TICKS_PER_GAME_DAY - 1)).toEqual({ year: 1, day: 1, hour: 23, minute: 56 })
  })

  it('rolls over into the next day and the next year', () => {
    expect(gameTime(TICKS_PER_GAME_DAY)).toEqual({ year: 1, day: 2, hour: 0, minute: 0 })
    expect(gameTime(TICKS_PER_GAME_YEAR - 1)).toMatchObject({ year: 1, day: 420, hour: 23 })
    expect(gameTime(TICKS_PER_GAME_YEAR)).toEqual({ year: 2, day: 1, hour: 0, minute: 0 })
    expect(gameTime(10 * TICKS_PER_GAME_YEAR + 3 * TICKS_PER_GAME_DAY)).toMatchObject({
      year: 11,
      day: 4,
    })
  })

  it('formats for the top bar', () => {
    expect(formatGameTime(0)).toBe('Year 1 · Day 1 · 00:00')
    expect(formatGameTime(2 * TICKS_PER_GAME_DAY + 14 * TICKS_PER_GAME_HOUR + 5)).toBe(
      'Year 1 · Day 3 · 14:20',
    )
  })

  it('says what a game day and a year last, from the clock', () => {
    expect(CLOCK_TITLE).toBe('1 game day = 6 min of real time; 1 game year = 420 game days = 42 h')
  })

  it('says how much game time passes at a speed', () => {
    expect(gameTimeIn(1)).toBe('4 game minutes')
    expect(gameTimeASecond(10)).toBe('40 game minutes')
    expect(gameTimeASecond(60)).toBe('4 game hours')
  })

  it('formats short for a phone', () => {
    expect(formatGameTimeShort(0)).toBe('Y1 · D1 · 00:00')
    const tick = TICKS_PER_GAME_YEAR + 130 * TICKS_PER_GAME_DAY + 14 * TICKS_PER_GAME_HOUR + 5
    expect(formatGameTimeShort(tick)).toBe('Y2 · D131 · 14:20')
  })
})
