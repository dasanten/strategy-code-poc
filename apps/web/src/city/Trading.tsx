import { useState } from 'react'
import type {
  Carriage,
  DeliveryQuote,
  PricedGood,
  Resident,
  TradeSide,
  Stock,
  SwapQuote,
  SwapRate,
} from '@csp/shared-types'
import {
  holderText,
  rateText,
  swapText,
  tradeText,
  type DeliveryCity,
  type SendView,
  type TradeLine,
  type TradeLists,
  type TradePreview,
  type TradersView,
  type WarehouseView,
} from './city-view.js'
import { GOOD_LABELS, goodLabel } from '../residents/Residents.js'
import { GoodIcon } from '../ui/GoodsGrid.js'
import { bookNote } from '../research/own-research.js'
import { carriedShort } from '../residents/residents-view.js'
import { gatesShutTo } from '../world/world-rules.js'

/**
 * A warehouse's or an NPC city's storage's prices from the Player's side (`CONTEXT.md`: Trade
 * section): what they can buy there and what they can sell, with units where they see them and
 * the price of each in coins. An NPC city says it takes nothing else.
 */
export function Prices({
  warehouse,
  lists,
  place = 'Warehouse',
  note,
}: {
  warehouse: WarehouseView
  lists: TradeLists
  /** What it is called: a Trade Org warehouse, an NPC city's storage or a wandering trader. */
  place?: 'Warehouse' | 'Storage' | 'Wandering trader'
  /** A line under the place's name, such as when a wandering trader goes on. */
  note?: string
}) {
  const at = `${place} at (${warehouse.x}, ${warehouse.y})`
  return (
    <div className="sec city-prices" aria-label={at}>
      <h3 className="px t16">{at}</h3>
      {note && <p className="mu">{note}</p>}
      <div className="city-price-lists">
        <PriceList
          title="You can buy"
          lines={lists.canBuy}
          none={lists.takesOnlyListed ? 'It has nothing to spare.' : 'Nothing.'}
        />
        <PriceList
          title="You can sell"
          lines={lists.canSell}
          none={lists.takesOnlyListed ? 'It takes nothing.' : 'Nothing.'}
        />
      </div>
      {lists.takesOnlyListed && lists.canSell.length > 0 && (
        <p className="mu">It takes nothing else.</p>
      )}
    </div>
  )
}

/** One side of the prices: per good, the units (where known) and the price of each in coins. */
export function PriceList({
  title,
  lines,
  none,
}: {
  title: string
  lines: TradeLine[]
  none: string
}) {
  if (lines.length === 0) {
    return (
      <p className="city-price-none">
        <span className="lb">{title}</span> {none}
      </p>
    )
  }
  const units = lines.some((l) => l.units !== undefined)
  return (
    <table className="tb" aria-label={title}>
      <thead>
        <tr>
          <th scope="col">{title}</th>
          {units && (
            <th scope="col" className="n">
              Units
            </th>
          )}
          <th scope="col" className="n">
            Coins each
          </th>
        </tr>
      </thead>
      <tbody>
        {lines.map((l) => (
          <tr key={l.good}>
            <td>
              <span className="good-label">
                <GoodIcon good={l.good} />
                {tradeLabel(l.good)}
              </span>
            </td>
            {units && <td className="n">{l.units ?? ''}</td>}
            <td className="n">{l.price}</td>
          </tr>
        ))}
      </tbody>
    </table>
  )
}

/**
 * Sending someone to a warehouse or storage to trade (`CONTEXT.md`: Trade section): a walk order
 * to its tile, or with `carriageId` a drive order for the carriage.
 */
export interface SendRequest {
  residentId: string
  carriageId: string | undefined
  x: number
  y: number
}

/** A buy or sell order as the inspector gives it (`CONTEXT.md`: Trading with the Trade Organization). */
export interface TradeRequest {
  side: TradeSide
  residentId: string
  good: PricedGood
  units: number
  carriageId: string | null
  /** A city of the Player's to deliver to or pick up from (`CONTEXT.md`: Delivery). */
  cityId?: string
}

/** A swap order as the inspector gives it (`CONTEXT.md`: Swap). */
export interface SwapRequest {
  residentId: string
  give: PricedGood
  want: PricedGood
  units: number
  carriageId: string | null
}

/**
 * Buying and selling at a warehouse (`CONTEXT.md`: Trading with the Trade Organization): one of
 * the Player's residents on its tile trades a good from their hands or their carriage there, with
 * what they hold and room left, and a preview of what it would move at its prices: what cut it
 * down, or why it won't go (`CONTEXT.md`: Trade section). Or, with one of the Player's cities picked, a
 * caravan delivers what is bought to its storage, or picks up what is sold from there, for a fee
 * (`CONTEXT.md`: Delivery). Below, the same trader can swap goods for goods (`Swapping`). Nobody of
 * theirs there, and it offers to send someone (`Sending`); a rate picked meanwhile is the swap filled
 * in once they arrive.
 */
export function Trading({
  warehouse,
  goods,
  place = 'warehouse',
  traders,
  sending,
  deliveryCities,
  rates = [],
  swapGoods,
  preview,
  previewDelivery,
  previewSwap,
  onTrade,
  onSwap,
}: {
  warehouse: WarehouseView
  /** The goods that can be traded there (`tradedGoods`), for the Good picker. */
  goods: PricedGood[]
  /** Where the trade happens: a Trade Org warehouse, an NPC city's storage or a wandering trader. */
  place?: TradePlace
  traders: TradersView
  /** Whom to send there while nobody of the Player's is, and who is on the way. */
  sending: SendingProps
  deliveryCities: DeliveryCity[]
  /** An NPC city's rates at its storage (`ratesAt`); a warehouse lists none. */
  rates?: SwapRate[]
  /** The goods a swap can name there: every good it prices, so a refusal can say why. */
  swapGoods: PricedGood[]
  preview: (
    resident: Resident,
    carriage: Carriage | undefined,
    good: PricedGood,
    units: number,
  ) => TradePreview
  previewDelivery: (
    resident: Resident,
    carriage: Carriage | undefined,
    good: PricedGood,
    units: number,
    city: DeliveryCity,
  ) => { buy: DeliveryQuote; sell: DeliveryQuote }
  previewSwap: (
    resident: Resident,
    carriage: Carriage | undefined,
    give: PricedGood,
    want: PricedGood,
    units: number,
  ) => SwapQuote
  onTrade: (trade: TradeRequest) => void
  onSwap: (swap: SwapRequest) => void
}) {
  const [residentId, setResidentId] = useState<string | undefined>()
  const [carriageId, setCarriageId] = useState<string>('')
  const [cityId, setCityId] = useState<string>('')
  const [good, setGood] = useState<PricedGood | undefined>()
  const [units, setUnits] = useState(1)
  const [rate, setRate] = useState<SwapRate | undefined>()
  const resident = traders.residents.find((r) => r.id === residentId) ?? traders.residents[0]
  const carriage = traders.carriages.find((k) => k.id === carriageId)
  const city = deliveryCities.find((c) => c.id === cityId)
  const picked = good !== undefined && goods.includes(good) ? good : goods[0]
  if (!picked) return null
  if (!resident) {
    return (
      <div className="sec city-trading">
        <h3 className="px t16">Sending a trader</h3>
        <Rates
          rates={rates}
          hint="Pick one to send someone to swap it."
          picked={(r) => r === rate}
          onPick={setRate}
        />
        {rate && (
          <p className="rate-picked">
            To swap{' '}
            {rateText(rate, goodLabel(rate.give).toLowerCase(), goodLabel(rate.want).toLowerCase())}
            , send someone there with the {goodLabel(rate.give).toLowerCase()}.
          </p>
        )}
        <Sending warehouse={warehouse} place={place} {...sending} />
      </div>
    )
  }
  const label = goodLabel(picked).toLowerCase()
  const quote = preview(resident, carriage, picked, units)
  const trade = (side: TradeSide) =>
    onTrade({
      side,
      residentId: resident.id,
      good: picked,
      units,
      // A pick-up comes from the city's storage, never a carriage.
      carriageId: city && side === 'sell' ? null : (carriage?.id ?? null),
      ...(city ? { cityId: city.id } : {}),
    })
  let buyText: string
  let sellText: string
  let canBuy: boolean
  let canSell: boolean
  if (city) {
    const delivery = previewDelivery(resident, carriage, picked, units, city)
    canBuy = delivery.buy.units > 0
    canSell = delivery.sell.units > 0
    buyText = canBuy
      ? `Buy ${delivery.buy.units} ${label} for ${delivery.buy.coins} coins + ${delivery.buy.fee} fee, delivered to ${city.name}`
      : `Can’t buy ${label} for delivery`
    sellText = canSell
      ? `Sell ${delivery.sell.units} ${label} from ${city.name}, picked up for about ${delivery.sell.coins} coins after a ${delivery.sell.fee} fee`
      : `Nothing to pick up in ${city.name}`
  } else {
    canBuy = quote.buy.units > 0
    canSell = quote.sell.units > 0
    buyText = tradeText('buy', label, quote.buy, !!carriage)
    sellText = tradeText('sell', label, quote.sell, !!carriage)
  }
  return (
    <>
      <div className="sec city-trading" aria-label="Trading">
        <h3 className="px t16">Trading</h3>
        <div className="fx city-fields">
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
              <span className="lb">With</span>
              <select value={carriageId} onChange={(e) => setCarriageId(e.target.value)}>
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
        <p className="trader-holds">{holderText(quote.holder, picked, label, carriage?.id)}</p>
        <div className="fx city-fields">
          <label className="fld grow">
            <span className="lb">Good</span>
            <select value={picked} onChange={(e) => setGood(e.target.value as PricedGood)}>
              {goods.map((g) => (
                <option key={g} value={g}>
                  {tradeLabel(g)}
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
        {deliveryCities.length > 0 && (
          <div className="col city-service" aria-label="Delivery">
            <h4 className="b">Delivery</h4>
            <p className="mu">
              A caravan brings what you buy to your city’s storage, or fetches what you sell from
              it, for a fee.
            </p>
            <label className="fld">
              <span className="lb">City</span>
              <select value={cityId} onChange={(e) => setCityId(e.target.value)}>
                <option value="">none, carry it here</option>
                {deliveryCities.map((c) => (
                  <option key={c.id} value={c.id}>
                    to or from {c.name}
                  </option>
                ))}
              </select>
            </label>
          </div>
        )}
        <button
          type="button"
          className="primary city-go"
          disabled={!canBuy}
          onClick={() => trade('buy')}
        >
          {buyText}
        </button>
        <button
          type="button"
          className="primary city-go"
          disabled={!canSell}
          onClick={() => trade('sell')}
        >
          {sellText}
        </button>
      </div>
      {swapGoods.length > 0 && (
        <Swapping
          goods={swapGoods}
          rates={rates}
          firstRate={rate}
          holds={carriage ? carriage.load : resident.carried}
          preview={(give, want, n) => previewSwap(resident, carriage, give, want, n)}
          onSwap={(give, want, n) =>
            onSwap({
              residentId: resident.id,
              give,
              want,
              units: n,
              carriageId: carriage?.id ?? null,
            })
          }
        />
      )}
    </>
  )
}

/**
 * Swapping goods for goods (`CONTEXT.md`: Swap): the good the trader wants and how much, the good
 * they give for it (each with what they hold), and a button saying what it would move at the
 * place's prices, what cut it down, or why it won't go. An NPC city's rates stand above it, and
 * picking one fills it in.
 */
function Swapping({
  goods,
  rates,
  firstRate,
  holds,
  preview,
  onSwap,
}: {
  goods: PricedGood[]
  rates: SwapRate[]
  /** The rate picked before anyone was there, to start from. */
  firstRate: SwapRate | undefined
  /** What the trader holds, in their hands or on their carriage. */
  holds: Stock
  preview: (give: PricedGood, want: PricedGood, units: number) => SwapQuote
  onSwap: (give: PricedGood, want: PricedGood, units: number) => void
}) {
  const [wantPicked, setWant] = useState<PricedGood | undefined>(firstRate?.want)
  const [givePicked, setGive] = useState<PricedGood | undefined>(firstRate?.give)
  const [units, setUnits] = useState(firstRate?.units ?? 1)
  const want = wantPicked !== undefined && goods.includes(wantPicked) ? wantPicked : goods[0]
  if (!want) return null
  const gives = goods.filter((g) => g !== want)
  const give =
    givePicked !== undefined && gives.includes(givePicked)
      ? givePicked
      : (gives.find((g) => (holds[g] ?? 0) > 0) ?? gives[0])
  if (!give) return null
  const quote = preview(give, want, units)
  return (
    <div className="sec city-trading" aria-label="Swap">
      <h3 className="px t16">Swap</h3>
      <p className="mu">
        Goods for goods, no coins needed: you hand over enough to pay for what you want, at its
        prices, and what is over comes back in coins as far as it holds them.
      </p>
      <Rates
        rates={rates}
        hint="Pick one to fill in the swap below."
        picked={(r) => r.want === want && r.give === give && r.units === units}
        onPick={(r) => {
          setWant(r.want)
          setGive(r.give)
          setUnits(r.units)
        }}
      />
      <div className="fx wrap city-fields">
        <label className="fld grow">
          <span className="lb">Want</span>
          <select value={want} onChange={(e) => setWant(e.target.value as PricedGood)}>
            {goods.map((g) => (
              <option key={g} value={g}>
                {tradeLabel(g)}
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
        <label className="fld grow">
          <span className="lb">Give</span>
          <select value={give} onChange={(e) => setGive(e.target.value as PricedGood)}>
            {gives.map((g) => (
              <option key={g} value={g}>
                {goodLabel(g)} ({Math.floor(holds[g] ?? 0)} held)
              </option>
            ))}
          </select>
        </label>
      </div>
      <button
        type="button"
        className="primary city-go"
        disabled={quote.units === 0}
        onClick={() => onSwap(give, want, units)}
      >
        {swapText(goodLabel(give).toLowerCase(), goodLabel(want).toLowerCase(), quote)}
      </button>
    </div>
  )
}

/**
 * An NPC city's rates (`CONTEXT.md`: Swap): what it would take of the goods it is short of for the
 * goods it has spare, at today's prices. Nothing when it has none.
 */
function Rates({
  rates,
  hint,
  picked,
  onPick,
}: {
  rates: SwapRate[]
  /** What picking one does. */
  hint: string
  /** Whether a rate is the one filled in now, shown pressed. */
  picked?: (rate: SwapRate) => boolean
  onPick: (rate: SwapRate) => void
}) {
  if (rates.length === 0) return null
  return (
    <div className="col city-rates" aria-label="Rates">
      <h4 className="lb">Rates</h4>
      <p className="mu">
        You give what it is short of for what it has spare, at today’s prices. {hint}
      </p>
      <ul className="fx wrap">
        {rates.map((r) => (
          <li key={`${r.give}:${r.want}`}>
            <button
              type="button"
              className="btn sm"
              aria-pressed={picked?.(r) ?? false}
              onClick={() => onPick(r)}
            >
              <GoodIcon good={r.give} />
              {rateText(r, goodLabel(r.give).toLowerCase(), goodLabel(r.want).toLowerCase())}
              <GoodIcon good={r.want} />
            </button>
          </li>
        ))}
      </ul>
    </div>
  )
}

/** Where a trade happens, as the Trade section says it. */
type TradePlace = 'warehouse' | 'storage' | 'stable' | 'wandering trader'

export interface SendingProps {
  /** Whom the Player can send there, nearest first (`sendable`). */
  sendable: SendView[]
  /** A line for each of theirs on the way there (`onTheWayLine`). */
  going: string[]
  /** Sends them; answers why the server turned the order down, if it did. */
  onSend: (send: SendView) => Promise<string | undefined> | void
}

/**
 * With nobody of the Player's at a warehouse or storage (`CONTEXT.md`: Trade section): who is on
 * the way there, and a picker to send one of their residents, or a carriage, nearest first with
 * what each carries. A trade that won't go says why (`CONTEXT.md`: Trading): an NPC city's gates
 * shut to the one picked, before they are sent (#1878), and the server's answer if it turns the
 * order down.
 */
export function Sending({
  warehouse,
  place,
  sendable,
  going,
  onSend,
}: SendingProps & { warehouse: WarehouseView; place: TradePlace }) {
  const [key, setKey] = useState('')
  const keyOf = (s: SendView) => `${s.residentId}:${s.carriageId ?? ''}`
  const picked = sendable.find((s) => keyOf(s) === key) ?? sendable[0]
  const [turnedDown, setTurnedDown] = useState<{ key: string; why: string }>()
  const shut =
    picked && !picked.carriageId
      ? gatesShutTo(picked.residentId, warehouse.x, warehouse.y)
      : undefined
  const why = picked && turnedDown?.key === keyOf(picked) ? turnedDown.why : undefined
  const send = async (s: SendView) => {
    const refused = await onSend(s)
    setTurnedDown(refused ? { key: keyOf(s), why: refused } : undefined)
  }
  return (
    <div className="col city-sending" aria-label="Sending a trader">
      {going.length > 0 ? (
        going.map((line) => <p key={line}>{line}.</p>)
      ) : (
        <p>
          Nobody of yours is at the {place} at ({warehouse.x}, {warehouse.y}) to trade.
        </p>
      )}
      {picked ? (
        <div className="fx city-fields">
          <label className="fld grow">
            <span className="lb">Send</span>
            <select value={keyOf(picked)} onChange={(e) => setKey(e.target.value)}>
              {sendable.map((s) => (
                <option key={keyOf(s)} value={keyOf(s)}>
                  {s.name}, {s.tiles} {s.tiles === 1 ? 'tile' : 'tiles'} away,{' '}
                  {carriedShort(s.carries, GOOD_LABELS).toLowerCase()}
                </option>
              ))}
            </select>
          </label>
          <button type="button" className="btn pri" onClick={() => void send(picked)}>
            Send
          </button>
        </div>
      ) : (
        <p className="mu">Nobody of yours in sight to send.</p>
      )}
      {why ? (
        <p className="mu" role="status">
          Turned down: {why}.
        </p>
      ) : shut ? (
        <p className="mu">{shut}.</p>
      ) : null}
    </div>
  )
}

/** A good as the trade form names it: a Book by its topic and level, and whether the realm knows it. */
function tradeLabel(good: string): string {
  const note = bookNote(good)
  return note ? `${goodLabel(good as PricedGood)} (${note})` : goodLabel(good as PricedGood)
}
