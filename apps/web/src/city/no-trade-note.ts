// What a Cities row says about an NPC city it shows no trading for (play test 2026-12-13): with
// no storage of theirs in sight there is no Trade section, and without a word a new Player can't
// tell why (`CONTEXT.md`: Trading with an NPC city, Trade section).

import type { SeenCity } from '@csp/shared-types'

/** Trading with an NPC city is in person at its storage: none in sight, the row says so. */
export const NO_STORAGE_IN_SIGHT =
  'No storage of theirs in sight: trading with them is in person at their storage, so there is nothing to trade here yet.'

/**
 * The note for a city's Overview when it shows no trading (`trade` false): only for an NPC city
 * (no realm, not the Trade Organization's), whose storage is where it trades.
 */
export function noTradeNote(
  city: Pick<SeenCity, 'realmId' | 'tradeOrg'>,
  trade: boolean,
): string | undefined {
  return !trade && !city.realmId && !city.tradeOrg ? NO_STORAGE_IN_SIGHT : undefined
}
