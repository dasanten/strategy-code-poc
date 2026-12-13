import { useState, type ReactNode } from 'react'
import { GOODS } from '../world/world.js'
import { horseBuyerProblem, horseSellerProblem } from '@csp/lang-wasm'
import { noSwap } from '../trade/swap.js'
import type {
  NpcHorseOffer,
  SeenBuilding,
  DeliveryQuote,
  Good,
  DirectiveView,
  NpcCityPrice,
  Resident,
} from '@csp/shared-types'
import { aboutTime } from '../residents/estimates.js'
import {
  deliveryCities,
  npcStablesInSight,
  npcStoragesInSight,
  previewDelivery,
  previewNpcSwap,
  previewNpcTrade,
  previewSwap,
  previewTrade,
  previewTransfer,
  ratesAt,
  takesTransfers,
  tradedGoods,
  tradeLists,
  tradersAt,
  traderStopsAt,
  previewTraderTrade,
  warehousesInSight,
  type CityView,
  type DeliveryCity,
  type NpcStableView,
  type TradersView,
  type WarehouseView,
} from './city-view.js'
import { loadKnown } from '../residents/seen.js'
import { GOOD_LABELS } from '../residents/Residents.js'
import { offerStoragesOf } from '../trade/offers-view.js'
import { NO_TRADE_IN_THE_INNER_RING } from '../trade/warehouse.js'
import { horseStatsText } from '../screen/selection-view.js'
import { HOW_TO_TRADE_PATH } from '../wiki/wiki-view.js'
import { Icon } from '../ui/Icon.js'
import type { CityInspectorProps } from './CityInspector.js'
import { Prices, Sending, Trading, type SendingProps } from './Trading.js'

/**
 * The Trade section of an opened city (`CONTEXT.md`: Trade section, Cities tab): how to trade
 * and the standing here, then each place in sight to trade at with its prices and orders: the
 * Trade Org's warehouses (with transfers, buying off directives and paying the debt), the NPC
 * city's storages and stables, the wandering traders standing there and the storages with offers.
 */
export function TradeSection({
  view: v,
  howToTrade,
  standing,
  sending,
  offersAt,
  cities,
  buildings,
  residents,
  carriages,
  horses,
  traders,
  traderVisits,
  realmId,
  tick,
  mapSize,
  noCaravans,
  directives,
  debt,
  onTrade,
  onSwap,
  onTransfer,
  onBuyHorse,
  onSellHorse,
  onBuyOff,
  onPayDebt,
}: CityInspectorProps & {
  /** The opened city as the inspector describes it. */
  view: CityView
  /** Whether the city has somewhere the Player can trade, for the wiki's How to trade link. */
  howToTrade: boolean
  /** The standing line of the Trade section, if one can be traded with here. */
  standing: string | undefined
  /** What the inspector's sending form needs at a place to trade. */
  sending: (place: WarehouseView) => SendingProps
  /** The offers at a storage of the city, as the inspector lists them. */
  offersAt: (storage: SeenBuilding) => ReactNode
}) {
  return (
    <>
      {(howToTrade || standing !== undefined) && (
        <div className="sec">
          {howToTrade && (
            <p className="trade-wiki">
              {/* A new tab, so the game keeps running behind it (`CONTEXT.md`: Wiki). */}
              <a href={HOW_TO_TRADE_PATH} target="_blank" rel="noopener">
                How to trade
              </a>
            </p>
          )}
          <TradeStanding line={standing} />
        </div>
      )}
      {warehousesInSight(
        cities.find((c) => c.id === v.id)!,
        { cities, buildings },
      ).map((w) => (
        <div key={w.id} data-trade-at={w.id}>
          <Prices warehouse={w} lists={tradeLists(w, { buildings })} />
          {w.innerRing ? (
            <p className="sec mu">{NO_TRADE_IN_THE_INNER_RING}</p>
          ) : (
            <Trading
              warehouse={w}
              goods={tradedGoods(w, tradeLists(w, { buildings }))}
              traders={tradersAt(w, { residents, carriages }, realmId)}
              sending={sending(w)}
              deliveryCities={noCaravans ? [] : deliveryCities({ cities, buildings }, realmId)}
              swapGoods={w.prices.map((p) => p.good)}
              previewSwap={(resident, carriage, give, want, units) =>
                previewSwap(
                  { cities, buildings },
                  w.id,
                  resident,
                  carriage,
                  give,
                  want,
                  units,
                  tick,
                  horses,
                )
              }
              onSwap={onSwap}
              preview={(resident, carriage, good, units) =>
                previewTrade(
                  { cities, buildings },
                  w.id,
                  resident,
                  carriage,
                  good,
                  units,
                  tick,
                  horses,
                )
              }
              previewDelivery={(resident, carriage, good, units, city) =>
                previewDelivery(
                  { cities, buildings },
                  w.id,
                  resident,
                  carriage,
                  good,
                  units,
                  city,
                  mapSize,
                )
              }
              onTrade={onTrade}
            />
          )}
          {noCaravans && (
            <p className="sec mu">
              The Trade Org HQ has fallen: no caravans run, so no deliveries or transfers.
            </p>
          )}
          <BuyingOff
            directives={directives.filter((d) => d.target === realmId && d.price !== null)}
            traders={tradersAt(w, { residents, carriages }, realmId)}
            onBuyOff={onBuyOff}
          />
          <PayingDebt
            debt={debt}
            traders={tradersAt(w, { residents, carriages }, realmId)}
            onPayDebt={onPayDebt}
          />
        </div>
      ))}
      {!noCaravans &&
        takesTransfers(
          cities.find((c) => c.id === v.id)!,
          { buildings },
          realmId,
        ) && (
          <Transferring
            to={v}
            fromCities={deliveryCities({ cities, buildings }, realmId)}
            preview={(from, good, units) =>
              previewTransfer({ cities, buildings }, from, v.id, good, units, mapSize)
            }
            onTransfer={onTransfer}
          />
        )}
      {npcStoragesInSight(
        cities.find((c) => c.id === v.id)!,
        { buildings },
      ).map((s) => (
        <div key={s.id} data-trade-at={s.id}>
          <Prices warehouse={s} lists={tradeLists(s, { buildings })} place="Storage" />
          <Trading
            warehouse={s}
            goods={tradedGoods(s, tradeLists(s, { buildings }))}
            place="storage"
            traders={tradersAt(s, { residents, carriages }, realmId)}
            sending={sending(s)}
            deliveryCities={[]}
            rates={ratesAt(s, { buildings })}
            swapGoods={s.prices.map((p) => p.good)}
            previewSwap={(resident, carriage, give, want, units) =>
              previewNpcSwap(
                s.prices as NpcCityPrice[],
                buildings.find((b) => b.id === s.id)!,
                resident,
                carriage,
                give,
                want,
                units,
                tick,
                horses,
              )
            }
            onSwap={onSwap}
            preview={(resident, carriage, good, units) =>
              previewNpcTrade(
                s.prices as NpcCityPrice[],
                buildings.find((b) => b.id === s.id)!,
                resident,
                carriage,
                good,
                units,
                tick,
                horses,
              )
            }
            previewDelivery={() => ({ buy: noDelivery, sell: noDelivery })}
            onTrade={onTrade}
          />
        </div>
      ))}
      {npcStablesInSight(
        cities.find((c) => c.id === v.id)!,
        { buildings },
      ).map((s) => (
        <div key={s.id} data-trade-at={s.id}>
          <HorseMarket
            stable={s}
            traders={tradersAt(s, { residents, carriages }, realmId).residents}
            sending={sending(s)}
            tick={tick}
            onBuy={onBuyHorse}
            onSell={onSellHorse}
          />
        </div>
      ))}
      {traderStopsAt(v, traders, traderVisits).map((s) => (
        <div key={s.id} data-trade-at={s.id}>
          {s.unseen ? (
            <div className="sec">
              <h3 className="px t16">Wandering trader</h3>
              <p className="mu">
                A wandering trader stands at ({s.x}, {s.y}). It goes on in{' '}
                {aboutTime(Math.max(0, s.until - tick))}.
              </p>
              <Sending warehouse={s} place="wandering trader" {...sending(s)} />
            </div>
          ) : (
            <Prices
              warehouse={s}
              lists={tradeLists(s, { buildings })}
              place="Wandering trader"
              note={`It goes on in ${aboutTime(Math.max(0, s.until - tick))}.`}
            />
          )}
          {!s.unseen && (
            <Trading
              warehouse={s}
              goods={tradedGoods(s, tradeLists(s, { buildings }))}
              place="wandering trader"
              traders={tradersAt(s, { residents, carriages }, realmId)}
              sending={sending(s)}
              deliveryCities={[]}
              swapGoods={[]}
              previewSwap={() => noSwap()}
              onSwap={onSwap}
              preview={(resident, carriage, good, units) =>
                previewTraderTrade(
                  traders.find((t) => t.id === s.id) ?? { escortIds: [] },
                  carriages.filter(loadKnown).find((k) => k.id === s.carriageId),
                  resident,
                  carriage,
                  good,
                  units,
                  tick,
                  horses,
                )
              }
              previewDelivery={() => ({ buy: noDelivery, sell: noDelivery })}
              onTrade={onTrade}
            />
          )}
        </div>
      ))}
      {offerStoragesOf(v, { cities, buildings }, realmId).map(offersAt)}
    </>
  )
}

/**
 * The standing with whoever a trade at this city moves it with, and how far the last trade moved it
 * (`CONTEXT.md`: Trade section), where one can be traded with here.
 */
function TradeStanding({ line }: { line: string | undefined }) {
  if (!line) return null
  return <p aria-label="Standing here">{line}</p>
}

/** A buy or sell horse order as the inspector gives it (`CONTEXT.md`: Horse market). */
export interface HorseTradeRequest {
  residentId: string
  horseId: string
}

/**
 * An NPC city's stable from the Player's side (`CONTEXT.md`: Horse market, Trade section): its horses
 * and the Player's own standing there, with name, stats and price, and for one of the Player's
 * residents there a button for each, or why it won't go. Nobody of theirs there, and it offers to
 * send someone (`Sending`).
 */
function HorseMarket({
  stable,
  traders,
  sending,
  tick,
  onBuy,
  onSell,
}: {
  stable: NpcStableView
  /** The Player's residents at the stable. */
  traders: Resident[]
  /** Whom to send there while nobody of the Player's is, and who is on the way. */
  sending: SendingProps
  tick: number
  onBuy: (buy: HorseTradeRequest) => void
  onSell: (sale: HorseTradeRequest) => void
}) {
  const [residentId, setResidentId] = useState<string | undefined>()
  const resident = traders.find((r) => r.id === residentId) ?? traders[0]
  const at = `Stable at (${stable.x}, ${stable.y})`
  return (
    <div className="sec city-horses" aria-label={at}>
      <h3 className="px t16">Horse market · {at}</h3>
      {stable.horses.length > 0 && (
        <ul className="col city-horse-list" aria-label="Horses">
          {stable.horses.map((h) => (
            <HorseOfferRow
              key={h.horseId}
              offer={h}
              verb="Buy"
              tick={tick}
              resident={resident}
              problem={h.problem ?? (resident && horseBuyerProblem(resident, h.price, tick))}
              onTrade={onBuy}
            />
          ))}
        </ul>
      )}
      {stable.toSell.length > 0 && <h4 className="lb">Your horses</h4>}
      {stable.toSell.length > 0 && (
        <ul className="col city-horse-list" aria-label="Your horses">
          {stable.toSell.map((h) => (
            <HorseOfferRow
              key={h.horseId}
              offer={h}
              verb="Sell"
              tick={tick}
              resident={resident}
              problem={h.problem ?? (resident && horseSellerProblem(resident, h.price, tick))}
              onTrade={onSell}
            />
          ))}
        </ul>
      )}
      {resident ? (
        <>
          {traders.length > 1 && (
            <label className="fld">
              <span className="lb">Trader</span>
              <select value={resident.id} onChange={(e) => setResidentId(e.target.value)}>
                {traders.map((r) => (
                  <option key={r.id} value={r.id}>
                    {r.name}
                  </option>
                ))}
              </select>
            </label>
          )}
          <p className="mu trader-holds">
            {resident.name} holds {Math.floor(resident.carried.coins ?? 0)} coins.
          </p>
        </>
      ) : (
        <Sending warehouse={stable} place="stable" {...sending} />
      )}
    </div>
  )
}

/** One horse in `HorseMarket`: what it is and costs, and the button to trade it or why it won't go. */
function HorseOfferRow({
  offer,
  verb,
  tick,
  resident,
  problem,
  onTrade,
}: {
  offer: NpcHorseOffer
  verb: 'Buy' | 'Sell'
  tick: number
  resident: Resident | undefined
  problem: string | undefined
  onTrade: (trade: HorseTradeRequest) => void
}) {
  const ok = problem === undefined
  return (
    <li className="col city-horse">
      <div className="fx wrap">
        <Icon name="horse" />
        <span className="grow">
          <span className="b">{offer.name}</span> · {offer.price} coins
          <br />
          <span className="mu">{horseStatsText(offer, tick)}</span>
        </span>
        {resident && (
          <button
            type="button"
            className={!ok ? 'btn sm off' : verb === 'Buy' ? 'btn sm gold' : 'btn sm'}
            disabled={!ok}
            onClick={() => onTrade({ residentId: resident.id, horseId: offer.horseId })}
          >
            {verb} {offer.name} for {offer.price} coins
          </button>
        )}
      </div>
      {problem && <p className="mu">{problem}.</p>}
    </li>
  )
}

/** A transfer order (`CONTEXT.md`: Transfer): from one of the Player's cities to another realm's. */
export interface TransferRequest {
  fromCityId: string
  toCityId: string
  good: Good
  units: number
}

/**
 * Sending a transfer to another realm's city (`CONTEXT.md`: Transfer): a caravan picks up a good
 * (coins too) at one of the Player's cities and brings it to this city's storage, taking its fee
 * there with the goods; with a preview of what it would take, as far as the Player sees.
 */
function Transferring({
  to,
  fromCities,
  preview,
  onTransfer,
}: {
  to: { id: string; name: string }
  fromCities: DeliveryCity[]
  preview: (
    from: DeliveryCity,
    good: Good,
    units: number,
  ) => { units: number; fee: number } | undefined
  onTransfer: (transfer: TransferRequest) => void
}) {
  const [fromId, setFromId] = useState<string>('')
  const [good, setGood] = useState<Good>('food')
  const [units, setUnits] = useState(1)
  const from = fromCities.find((c) => c.id === fromId) ?? fromCities[0]
  if (!from) return null
  const label = GOOD_LABELS[good].toLowerCase()
  const quote = preview(from, good, units)
  const text =
    quote === undefined
      ? `Send ${units} ${label} from ${from.name} (no warehouse in sight to tell the fee)`
      : quote.units > 0
        ? `Send ${quote.units} ${label} from ${from.name} for a ${quote.fee}-coin fee`
        : `${from.name} hasn’t the ${label} or the fee`
  return (
    <div className="sec city-trading" aria-label="Transfer">
      <h3 className="px t16">Transfer</h3>
      <p className="mu">
        A caravan fetches goods or coins from one of your cities and brings them to this city, for a
        fee.
      </p>
      <div className="fx wrap city-fields">
        <label className="fld grow">
          <span className="lb">From</span>
          <select value={from.id} onChange={(e) => setFromId(e.target.value)}>
            {fromCities.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
        </label>
        <label className="fld grow">
          <span className="lb">Good</span>
          <select value={good} onChange={(e) => setGood(e.target.value as Good)}>
            {GOODS.map((g) => (
              <option key={g} value={g}>
                {GOOD_LABELS[g]}
              </option>
            ))}
          </select>
        </label>
        <label className="fld city-units">
          <span className="lb">Units</span>
          <input
            type="number"
            className="mono"
            min={1}
            step={1}
            value={units}
            onChange={(e) => setUnits(Math.max(1, Math.floor(Number(e.target.value) || 1)))}
          />
        </label>
      </div>
      <button
        type="button"
        className="primary city-go"
        disabled={quote?.units === 0}
        onClick={() => onTransfer({ fromCityId: from.id, toCityId: to.id, good, units })}
      >
        {text}
      </button>
      <p className="mu">to {to.name}, by Trade Org caravan</p>
    </div>
  )
}

/** Who pays at a warehouse, and from their hands or a carriage there. */
function PayerFields({
  traders,
  residentId,
  carriageId,
  onResident,
  onCarriage,
}: {
  traders: TradersView
  residentId: string
  carriageId: string
  onResident: (id: string) => void
  onCarriage: (id: string) => void
}) {
  return (
    <div className="fx city-fields">
      <label className="fld grow">
        <span className="lb">Payer</span>
        <select value={residentId} onChange={(e) => onResident(e.target.value)}>
          {traders.residents.map((r) => (
            <option key={r.id} value={r.id}>
              {r.name}
            </option>
          ))}
        </select>
      </label>
      {traders.carriages.length > 0 && (
        <label className="fld grow">
          <span className="lb">With</span>
          <select value={carriageId} onChange={(e) => onCarriage(e.target.value)}>
            <option value="">their hands</option>
            {traders.carriages.map((k) => (
              <option key={k.id} value={k.id}>
                carriage {k.id}
              </option>
            ))}
          </select>
        </label>
      )}
    </div>
  )
}

/**
 * Buying off an admin directive against the Player's realm (`CONTEXT.md`: Admin directive): one
 * of their residents on the warehouse pays its price from their hands or their carriage there.
 * Nothing when no directive names the realm with a price.
 */
function BuyingOff({
  directives,
  traders,
  onBuyOff,
}: {
  directives: DirectiveView[]
  traders: TradersView
  onBuyOff: (residentId: string, directiveId: string, carriageId: string | null) => void
}) {
  const [residentId, setResidentId] = useState<string | undefined>()
  const [carriageId, setCarriageId] = useState<string>('')
  if (directives.length === 0) return null
  const resident = traders.residents.find((r) => r.id === residentId) ?? traders.residents[0]
  const carriage = traders.carriages.find((k) => k.id === carriageId)
  if (!resident) {
    return (
      <div className="sec city-trading">
        <h3 className="px t16">Buying off</h3>
        <p className="mu">
          To buy off the admin directive against you, bring a resident here with its price in coins.
        </p>
      </div>
    )
  }
  const coins = (carriage ? carriage.load : resident.carried).coins ?? 0
  return (
    <div className="sec city-trading" aria-label="Buying off">
      <h3 className="px t16">Buying off</h3>
      <PayerFields
        traders={traders}
        residentId={resident.id}
        carriageId={carriageId}
        onResident={setResidentId}
        onCarriage={setCarriageId}
      />
      {directives.map((d) => (
        <button
          key={d.id}
          type="button"
          className="primary city-go"
          disabled={coins < d.price!}
          onClick={() => onBuyOff(resident.id, d.id, carriage?.id ?? null)}
        >
          {coins < d.price!
            ? `Buying off the directive (${d.reason}) takes ${d.price} coins`
            : `Pay ${d.price} coins to buy off the directive (${d.reason})`}
        </button>
      ))}
    </div>
  )
}

/**
 * Paying the Trade Org debt (`CONTEXT.md`: Trade Org debt): one of the Player's residents on the
 * warehouse pays what they choose of it, from their hands or their carriage there. Nothing when
 * the realm owes nothing.
 */
function PayingDebt({
  debt,
  traders,
  onPayDebt,
}: {
  debt: number
  traders: TradersView
  onPayDebt: (residentId: string, coins: number, carriageId: string | null) => void
}) {
  const [residentId, setResidentId] = useState<string | undefined>()
  const [carriageId, setCarriageId] = useState<string>('')
  const [wanted, setWanted] = useState<number | undefined>()
  if (debt <= 0) return null
  const resident = traders.residents.find((r) => r.id === residentId) ?? traders.residents[0]
  const carriage = traders.carriages.find((k) => k.id === carriageId)
  if (!resident) {
    return (
      <div className="sec city-trading">
        <h3 className="px t16">Paying debt</h3>
        <p className="mu">To pay your debt, bring a resident here with coins.</p>
      </div>
    )
  }
  const most = Math.min(debt, Math.floor((carriage ? carriage.load : resident.carried).coins ?? 0))
  const coins = Math.min(wanted ?? most, most)
  return (
    <div className="sec city-trading" aria-label="Paying the debt">
      <h3 className="px t16">Paying debt</h3>
      <PayerFields
        traders={traders}
        residentId={resident.id}
        carriageId={carriageId}
        onResident={setResidentId}
        onCarriage={setCarriageId}
      />
      <div className="fx city-fields">
        <label className="fld city-units">
          <span className="lb">Coins</span>
          <input
            type="number"
            className="mono"
            min={1}
            max={most}
            value={coins}
            disabled={most < 1}
            onChange={(e) => setWanted(Math.floor(Number(e.target.value)))}
          />
        </label>
      </div>
      <button
        type="button"
        className="primary city-go"
        disabled={coins < 1}
        onClick={() => onPayDebt(resident.id, coins, carriage?.id ?? null)}
      >
        {most < 1 ? 'No coins to pay your debt with' : `Pay ${coins} of the ${debt} Coins you owe`}
      </button>
    </div>
  )
}

/** No delivery: an NPC city delivers nothing (`CONTEXT.md`: Delivery is a Trade Org service). */
const noDelivery: DeliveryQuote = { units: 0, coins: 0, fee: 0 }
