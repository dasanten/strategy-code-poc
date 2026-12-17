import { useState, type ReactNode } from 'react'
import { GOODS, isBook } from '../world/world.js'
import { offerOpenTo, wantsNothing } from './offer-rules.js'
import type { Good, Resident, SeenBuilding, SeenHorse, SeenOffer } from '@csp/shared-types'
import type { TradersView } from '../city/city-view.js'
import { GOOD_LABELS } from '../residents/Residents.js'
import { goodsIn } from '../ui/goods-grid.js'
import { tradeLabel, wantableBooks } from '../research/own-research.js'
import {
  acceptPreview,
  freeAtStorage,
  offerIsFor,
  offerStands,
  offerTerms,
  postPreview,
  setAsideLine,
} from './offers-view.js'

/** The terms of an offer to post, as the post-offer order takes them (`CONTEXT.md`: Offer). */
export interface PostOfferRequest {
  storageId: string
  gives: Good
  givesUnits: number
  wants: Good
  wantsUnits: number
  times: number
}

/** An accept order, as a Player gives it to a resident on the storage (`CONTEXT.md`: Offer). */
export interface AcceptOfferRequest {
  residentId: string
  offerId: string
  times: number
  carriageId: string | null
}

const goodOptions = (goods: readonly Good[]) =>
  goods.map((g) => (
    <option key={g} value={g}>
      {tradeLabel(g)}
    </option>
  ))

/**
 * The offers at a storage in a city's trade section (`CONTEXT.md`: Offer, Trade section), which
 * anyone in sight sees with their rate. At one of the Player's own they take one down or post
 * another; at another realm's, someone of theirs on its tile accepts, and with nobody there
 * `sending` offers to send someone. A Direct offer to another realm shows too, but nobody else can
 * accept it.
 */
export function StorageOffers({
  storage,
  own,
  realmId,
  traders,
  sending,
  tick,
  horses,
  onPost,
  onTakeDown,
  onAccept,
}: {
  storage: SeenBuilding
  /** Whether the storage is the Player's realm's. */
  own: boolean
  realmId: string
  traders: TradersView
  /** Whom to send there while nobody of the Player's is. */
  sending: ReactNode
  tick: number
  horses: SeenHorse[]
  onPost: (offer: PostOfferRequest) => void
  onTakeDown: (offerId: string) => void
  onAccept: (accept: AcceptOfferRequest) => void
}) {
  const offers = storage.offers ?? []
  const aside = setAsideLine(storage, GOOD_LABELS)
  const open = (o: SeenOffer) => !own && offerOpenTo(o, realmId)
  return (
    <div
      className="storage-offers trade-service"
      aria-label={`Offers at the storage at (${storage.x}, ${storage.y})`}
    >
      <h4>
        Offers at the storage at ({storage.x}, {storage.y})
      </h4>
      {offers.length === 0 && <p className="small muted">None standing.</p>}
      <ul className="offer-list">
        {offers.map((o) => (
          <li key={o.id}>
            <strong>{offerTerms(o, GOOD_LABELS)}</strong>
            <span className="small muted"> · {offerStands(o, GOOD_LABELS)}</span>
            {o.direct && <p className="small muted">{offerIsFor(o, realmId)}.</p>}
            {own && (
              <p>
                <button type="button" onClick={() => onTakeDown(o.id)}>
                  Take down
                </button>
              </p>
            )}
            {open(o) && traders.residents.length > 0 && (
              <AcceptOffer
                offer={o}
                traders={traders}
                tick={tick}
                horses={horses}
                onAccept={onAccept}
              />
            )}
          </li>
        ))}
      </ul>
      {offers.some(open) && traders.residents.length === 0 && sending}
      {own && aside && <p className="small muted">{aside}</p>}
      {own && <PostOffer storage={storage} onPost={onPost} />}
    </div>
  )
}

/** Accepting one offer: who, from their hands or a carriage on the tile, and how many times over. */
export function AcceptOffer({
  offer,
  traders,
  tick,
  horses,
  onAccept,
}: {
  offer: SeenOffer
  traders: TradersView
  tick: number
  horses: SeenHorse[]
  onAccept: (accept: AcceptOfferRequest) => void
}) {
  const [residentId, setResidentId] = useState('')
  const [carriageId, setCarriageId] = useState('')
  // Goods set aside on a demand are one unit a time: all of them is what they came for.
  const free = wantsNothing(offer)
  const [times, setTimes] = useState(free ? offer.times : 1)
  const resident: Resident =
    traders.residents.find((r) => r.id === residentId) ?? traders.residents[0]!
  const carriage = traders.carriages.find((k) => k.id === carriageId)
  const { quote, text } = acceptPreview(offer, resident, carriage, times, tick, horses, GOOD_LABELS)
  return (
    <div className="col offer-accept">
      <div className="fx offer-fields">
        <label className="fld grow">
          <span className="lb">Trader</span>
          <select value={resident.id} onChange={(e) => setResidentId(e.target.value)}>
            {traders.residents.map((r) => (
              <option key={r.id} value={r.id}>
                {r.name}
              </option>
            ))}
          </select>
        </label>
        {traders.carriages.length > 0 && (
          <label className="fld grow">
            <span className="lb">From</span>
            <select value={carriage?.id ?? ''} onChange={(e) => setCarriageId(e.target.value)}>
              <option value="">their hands</option>
              {traders.carriages.map((k) => (
                <option key={k.id} value={k.id}>
                  carriage {k.id}
                </option>
              ))}
            </select>
          </label>
        )}
        <label className="fld">
          <span className="lb">{free ? 'Units' : 'Times'}</span>
          <input
            type="number"
            className="mono offer-num"
            min={1}
            max={offer.times}
            value={times}
            onChange={(e) => setTimes(Number(e.target.value))}
          />
        </label>
      </div>
      <p className="small mu">{text}</p>
      <button
        type="button"
        className="btn sm pri offer-go"
        disabled={quote.times === 0}
        onClick={() =>
          onAccept({
            residentId: resident.id,
            offerId: offer.id,
            times,
            carriageId: carriage?.id ?? null,
          })
        }
      >
        Accept
      </button>
    </div>
  )
}

/**
 * Posting an offer at one of the Player's own storages, or sending one (`action`, while `ready`),
 * with what it would set aside. With `carried`, its goods aren't set aside, so any good can be
 * named and `carried` says what the Player would see instead (`CONTEXT.md`: Direct offer).
 */
export function PostOffer({
  storage,
  action = 'Post offer',
  ready = true,
  carried,
  onPost,
}: {
  storage: SeenBuilding
  action?: string
  ready?: boolean
  carried?: (goods: {
    gives: Good
    givesUnits: number
    wants: Good
    wantsUnits: number
    times: number
  }) => { text: string; canPost: boolean }
  onPost: (offer: PostOfferRequest) => void
}) {
  const free = freeAtStorage(storage)
  // The Books held free here too, and any Book of those an offer can want (T135.8).
  const freeBooks = goodsIn(free).filter(isBook)
  const held: readonly Good[] = carried ? [...GOODS, ...freeBooks] : goodsIn(free)
  const wantable = [...GOODS, ...wantableBooks()]
  const [picked, setGives] = useState<Good | ''>('')
  const gives = picked !== '' && (held as readonly Good[]).includes(picked) ? picked : held[0]
  const [givesUnits, setGivesUnits] = useState(10)
  const [wants, setWants] = useState<Good>('coins')
  const [wantsUnits, setWantsUnits] = useState(5)
  const [times, setTimes] = useState(1)
  if (!gives) return <p className="small muted">Nothing here to offer that isn’t set aside.</p>
  const { text, canPost } = carried
    ? carried({ gives, givesUnits, wants, wantsUnits, times })
    : postPreview(storage, gives, givesUnits, wants, wantsUnits, times, GOOD_LABELS)
  return (
    <div className="col offer-post">
      <div className="fx offer-fields">
        <label className="fld grow">
          <span className="lb">Gives</span>
          <span className="fx">
            <input
              type="number"
              className="mono offer-num"
              min={1}
              value={givesUnits}
              aria-label="Units given"
              onChange={(e) => setGivesUnits(Number(e.target.value))}
            />
            <select
              className="grow"
              value={gives}
              aria-label="Good given"
              onChange={(e) => setGives(e.target.value as Good)}
            >
              {goodOptions(held)}
            </select>
          </span>
        </label>
        <label className="fld grow">
          <span className="lb">Wants</span>
          <span className="fx">
            <input
              type="number"
              className="mono offer-num"
              min={1}
              value={wantsUnits}
              aria-label="Units wanted"
              onChange={(e) => setWantsUnits(Number(e.target.value))}
            />
            <select
              className="grow"
              value={wants}
              aria-label="Good wanted"
              onChange={(e) => setWants(e.target.value as Good)}
            >
              {goodOptions(wantable)}
            </select>
          </span>
        </label>
      </div>
      <p className="small mu">{text}</p>
      <div className="fx">
        <label className="offer-inline">
          Times
          <input
            type="number"
            className="mono offer-num"
            min={1}
            value={times}
            onChange={(e) => setTimes(Number(e.target.value))}
          />
        </label>
        <span className="grow" />
        <button
          type="button"
          className="btn pri"
          disabled={!canPost || !ready}
          onClick={() =>
            onPost({ storageId: storage.id, gives, givesUnits, wants, wantsUnits, times })
          }
        >
          {action}
        </button>
      </div>
    </div>
  )
}
