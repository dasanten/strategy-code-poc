import { wantsNothing } from '../trade/offer-rules.js'
import type { Diplomacy, DirectOfferView } from '@csp/shared-types'
import { GOOD_LABELS } from '../ui/goods-grid.js'
import { carriedLine, offerStands, offerTerms } from '../trade/offers-view.js'

/**
 * What others sent the Player that waits for their answer, wherever they are: one list, whatever
 * kind each thing is. A new kind (a demand, `CONTEXT.md`: Demand) is one more case here and in
 * `incomingItems`; the notice and `IncomingList` take it as it comes.
 */
export type IncomingItem = {
  kind: 'directOffer'
  id: string
  /** Who sent it and what it is, in a line. */
  line: string
  /** The tick it lapses at. */
  lapsesAt: number
  offer: DirectOfferView
}

/** What was sent to the realm and waits for its answer, oldest first. */
export function incomingItems(
  diplomacy: Pick<Diplomacy, 'directOffers'>,
  realmId: string,
): IncomingItem[] {
  return diplomacy.directOffers
    .filter((o) => o.direct.toId === realmId)
    .map((offer) => ({
      kind: 'directOffer' as const,
      id: offer.id,
      line: wantsNothing(offer)
        ? `${offer.from.city ? offer.from.realm : `The realm of ${offer.from.realm}`} set aside what you demanded: ${offerStands(offer, GOOD_LABELS)}`
        : `The realm of ${offer.from.realm} offers: ${(offer.direct.carried
            ? carriedLine(offer, GOOD_LABELS)
            : offerTerms(offer, GOOD_LABELS)
          ).toLowerCase()}`,
      lapsesAt: offer.direct.lapsesAt,
      offer,
    }))
}

/** The newest of what the Player hasn't put away yet: the one the notice names. */
export const newestIncoming = (items: readonly IncomingItem[], putAway: ReadonlySet<string>) =>
  items.findLast((i) => !putAway.has(i.id))

/**
 * What the notice says of what the Player hasn't put away yet: the newest, and how many more.
 * Undefined with nothing new, or while the sidebar tab that lists them is open.
 */
export function incomingNoticeLine(
  items: readonly IncomingItem[],
  putAway: ReadonlySet<string>,
  tabOpen: boolean,
): string | undefined {
  if (tabOpen) return undefined
  const fresh = items.filter((i) => !putAway.has(i.id))
  const newest = newestIncoming(items, putAway)
  if (!newest) return undefined
  return fresh.length === 1 ? newest.line : `${newest.line}, and ${fresh.length - 1} more`
}
