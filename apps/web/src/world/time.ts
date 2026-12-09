// Game time as the phone's top bar shows it.

import { GAME_DAYS_PER_YEAR, TICKS_PER_GAME_DAY, TICKS_PER_GAME_YEAR } from '@csp/balance'
import { gameTime } from '@csp/lang-wasm'
import { realTimeOf } from '../wiki/wiki-view.js'

/** How long a game day and a game year last, the clock's tooltip (`CONTEXT.md`: Game time). */
export const CLOCK_TITLE =
  `1 game day = ${realTimeOf(TICKS_PER_GAME_DAY)} of real time; ` +
  `1 game year = ${GAME_DAYS_PER_YEAR} game days = ${realTimeOf(TICKS_PER_GAME_YEAR)}`

/** Game time as a phone's top bar shows it, with no room for the long form: "Y1 · D3 · 14:20". */
export function formatGameTimeShort(tick: number): string {
  const { year, day, hour, minute } = gameTime(tick)
  const hh = String(hour).padStart(2, '0')
  const mm = String(minute).padStart(2, '0')
  return `Y${year} · D${day} · ${hh}:${mm}`
}
