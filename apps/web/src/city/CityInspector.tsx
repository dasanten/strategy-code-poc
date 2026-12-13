import { useEffect, useRef, type ReactNode } from 'react'
import { buildingRealm } from './city.js'
import { isClosed } from '../building/walls.js'
import type {
  Building,
  SeenBuilding,
  DirectiveView,
  RealmEvent,
  RealmLabel,
  Resident,
  SeenCity,
  StandingView,
  SeenResident,
  SeenCarriage,
  SeenHorse,
  SeenTrader,
  TraderVisit,
  Stance,
  Temperament,
} from '@csp/shared-types'
import { moodLine } from '../diplomacy/stance-view.js'
import { temperamentLine } from '../diplomacy/temperament-view.js'
import {
  buildingCount,
  describeBuying,
  describeCity,
  npcStablesInSight,
  npcStoragesInSight,
  onTheWay,
  onTheWayLine,
  sendable,
  takesTransfers,
  tradesHere,
  tradeLists,
  tradersAt,
  traderStopsAt,
  warehousesInSight,
  type BuyView,
  type WarehouseView,
} from './city-view.js'
import { offerStoragesOf, outpostOfferStorages } from '../trade/offers-view.js'
import { StorageOffers, type AcceptOfferRequest, type PostOfferRequest } from '../trade/Offers.js'
import { GoodsGrid } from '../ui/GoodsGrid.js'
import { lastSeenText, type LastSeen } from '../building/last-seen.js'
import { PanelHead } from '../ui/panel-head.js'
import {
  cityLists,
  cityOverview,
  citySections,
  cityStock,
  type CityRow,
  type CitySectionId,
} from './cities-tab-view.js'
import { relationshipClass } from '../ui/theme.js'
import { tradeStandingLine } from '../diplomacy/standing-view.js'
import {
  Prices,
  Sending,
  type SendingProps,
  type SendRequest,
  type SwapRequest,
  type TradeRequest,
} from './Trading.js'
import { TradeSection, type HorseTradeRequest, type TransferRequest } from './TradeSection.js'
import { noTradeNote } from './no-trade-note.js'

/** The city view as the Cities tab enters and leaves it (`useCityView`). */
interface CityViewing {
  /** The city whose view the Player is in, if any. */
  cityId: string | undefined
  /** Why the Player can't enter a city's view, or undefined. */
  problem: (cityId: string) => string | undefined
  enter: (cityId: string) => void
  leave: () => void
  /** Moves the overview's camera to the city, leaving a city view; undefined while its place is unknown. */
  show: (cityId: string) => (() => void) | undefined
}

/** What the city inspector is given (`CityInspector`); its Trade section takes it too. */
export interface CityInspectorProps {
  cities: SeenCity[]
  /** What the Player remembers out of sight. */
  lastSeen: LastSeen
  residents: SeenResident[]
  buildings: SeenBuilding[]
  /** The wandering traders in sight (`CONTEXT.md`: Trader stop). */
  traders: SeenTrader[]
  /** Those standing at the realm's cities, in sight or not. */
  traderVisits: TraderVisit[]
  realmId: string
  /** The realms in the Player's alliance, whose cities' rows take the alliance colour. */
  allies: ReadonlySet<string>
  realms: RealmLabel[]
  carriages: SeenCarriage[]
  horses: SeenHorse[]
  tick: number
  /** Tiles along each side of the map, for delivery fees. */
  mapSize: number
  onSetGate: (gateId: string, open: boolean) => void
  /** Gives the buy order for an NPC city to one of the Player's residents on its town hall. */
  onBuyCity: (residentId: string, cityId: string) => void
  /** Gives a buy or sell order to one of the Player's residents on a warehouse. */
  onTrade: (trade: TradeRequest) => void
  /** Gives a swap order to one of the Player's residents on a warehouse or NPC storage. */
  onSwap: (swap: SwapRequest) => void
  /** Gives a buy horse order to one of the Player's residents at an NPC city's stable. */
  onBuyHorse: (buy: HorseTradeRequest) => void
  /** Gives a sell horse order to one of the Player's residents at an NPC city's stable. */
  onSellHorse: (sale: HorseTradeRequest) => void
  /** Orders a transfer from one of the Player's cities to another realm's city. */
  onTransfer: (transfer: TransferRequest) => void
  /** Sends one of the Player's residents, or a carriage they drive, to a warehouse or storage. */
  onSend: (send: SendRequest) => Promise<string | undefined> | void
  /** About how many ticks until a resident arrives where they walk, ride or drive (`arrivalTicks`). */
  arrivesIn: ((r: Resident) => number | undefined) | undefined
  /** The admin directives in force; one naming the Player's realm may be bought off here. */
  directives: DirectiveView[]
  /** The Coins the Player's realm owes the Trade Organization (`CONTEXT.md`: Trade Org debt). */
  debt: number
  /** The Trade Org HQ has fallen, so nothing can be delivered or transferred (`CONTEXT.md`). */
  noCaravans: boolean
  /** Gives the buy-off order for a directive to one of the Player's residents on a warehouse. */
  onBuyOff: (residentId: string, directiveId: string, carriageId: string | null) => void
  /** Gives the order to pay some of the debt to one of the Player's residents on a warehouse. */
  onPayDebt: (residentId: string, coins: number, carriageId: string | null) => void
  /** Posts an offer at a storage of the Player's realm (`CONTEXT.md`: Offer). */
  onPostOffer: (offer: PostOfferRequest) => void
  /** Takes down an offer of the Player's realm. */
  onTakeDownOffer: (offerId: string) => void
  /** Gives the accept order for an offer to one of the Player's residents on its storage. */
  onAcceptOffer: (accept: AcceptOfferRequest) => void
  /** Entering and leaving a city's view (`CONTEXT.md`: City view). */
  cityView: CityViewing
  /** The city shown opened, such as one picked on the map. */
  openId: string | undefined
  /** Called with the city opened in the list, or undefined when it is closed. */
  onOpen: (id: string | undefined) => void
  /**
   * The warehouse or storage of the open city to bring into view, as Trade here on its tile card
   * asks (`CONTEXT.md`: Trade section); each new object scrolls again.
   */
  scrollTo?: { buildingId: string }
  /** How others regard the realm, for the standing line of the Trade section. */
  standings: StandingView[]
  /** The realm's log, for how far its last trade moved that standing. */
  events: RealmEvent[]
}

/**
 * The city inspector: every city in sight (`CONTEXT.md`: City, NPC city), whose it is, and,
 * for the one picked, how many of its residents and which of its buildings the Player sees. A
 * city of the Player's own lists its gates, to open or close (`CONTEXT.md`: Walls in combat); an
 * NPC city names its price and can be bought (`CONTEXT.md`: Buying a city); a Trade Org city lists
 * the prices of its warehouses in sight (`CONTEXT.md`: Warehouse prices), where the Player's
 * residents on a warehouse buy and sell (`CONTEXT.md`: Trading with the Trade Organization). An
 * NPC city that doesn't refuse the Player lists its prices at its storages in sight, where their
 * residents trade with it the same way (`CONTEXT.md`: Trading with an NPC city), and a wandering
 * trader standing at a city lists its own, for the same (`CONTEXT.md`: Trader stop).
 * A city of another realm takes transfers from the Player's cities (`CONTEXT.md`: Transfer).
 * Below them, the cities the Player remembers out of sight (`CONTEXT.md`: Last seen): as they
 * last saw them and when, greyed, with nothing to do there.
 */
export function CityInspector(props: CityInspectorProps) {
  const {
    cities,
    lastSeen,
    residents,
    buildings,
    traders,
    traderVisits,
    realmId,
    allies,
    realms,
    carriages,
    horses,
    tick,
    mapSize,
    onSetGate,
    onBuyCity,
    onSend,
    arrivesIn,
    debt,
    noCaravans,
    onPostOffer,
    onTakeDownOffer,
    onAcceptOffer,
    cityView,
    openId,
    onOpen,
    scrollTo,
    standings,
    events,
  } = props
  const views = cities.map((c) => describeCity(c, { residents, buildings }, realmId, realms))
  const lists = cityLists(
    { cities, buildings, residents, lastSeen },
    { realmId, allies },
    realms,
    tick,
  )
  const lastSeenList = lists.find((l) => l.id === 'lastSeen')
  const sending = (place: WarehouseView): SendingProps => ({
    sendable: sendable(place, { residents, carriages }, realmId, mapSize, tick),
    going: onTheWay(place, { residents }, realmId, mapSize).map((r) =>
      onTheWayLine(r.name, arrivesIn?.(r)),
    ),
    onSend: (s) =>
      onSend({ residentId: s.residentId, carriageId: s.carriageId, x: place.x, y: place.y }),
  })
  const offersAt = (s: SeenBuilding) => (
    <div key={s.id} className="sec city-offers" data-trade-at={s.id}>
      <StorageOffers
        storage={s}
        own={buildingRealm({ cities }, s) === realmId}
        realmId={realmId}
        traders={tradersAt(s, { residents, carriages }, realmId)}
        sending={
          <Sending
            warehouse={{ id: s.id, kind: s.kind, x: s.x, y: s.y, prices: [] }}
            place="storage"
            {...sending({ id: s.id, kind: s.kind, x: s.x, y: s.y, prices: [] })}
          />
        }
        tick={tick}
        horses={horses}
        onPost={onPostOffer}
        onTakeDown={onTakeDownOffer}
        onAccept={onAcceptOffer}
      />
    </div>
  )
  const outposts = outpostOfferStorages({ cities, buildings }, realmId)
  const list = useRef<HTMLElement>(null)
  useEffect(() => {
    if (!scrollTo) return
    const at = list.current?.querySelector(`[data-trade-at="${CSS.escape(scrollTo.buildingId)}"]`)
    // Trade here lands on the Trade section, opened again if the Player had folded it.
    const section = at?.closest('details')
    if (section) section.open = true
    at?.scrollIntoView({ block: 'start' })
  }, [scrollTo])
  // A city opened from the map, its emblem clicked, comes into sight in the list; not when Trade
  // here opened it, which lands on its Trade section above.
  const scrolledTo = useRef(scrollTo)
  useEffect(() => {
    const traded = scrolledTo.current !== scrollTo
    scrolledTo.current = scrollTo
    if (!openId || traded) return
    const row = list.current?.querySelector(`[data-city="${CSS.escape(openId)}"]`)
    row?.scrollIntoView({ block: 'nearest' })
  }, [openId, scrollTo])
  /** A city in sight, Player's own or another's, opened in sections (`CONTEXT.md`: Cities tab). */
  const inSightItem = (row: CityRow) => {
    const v = views.find((c) => c.id === row.id)!
    const head = <CityRowHead {...{ row, onOpen, cityView }} open={openId === v.id} />
    if (openId !== v.id)
      return (
        <li key={v.id} className={relationshipClass(row.rel)}>
          {head}
        </li>
      )
    const city = cities.find((c) => c.id === v.id)!
    const own = city.realmId === realmId
    const seen = { cities, buildings, traders }
    const overview = cityOverview(city, { residents, buildings })
    const stock = own ? cityStock(city, buildings) : []
    const gates = own
      ? buildings.filter((b) => b.kind === 'gate' && !b.site && b.cityId === v.id)
      : []
    const howToTrade = tradesHere(city, seen, realmId, traderVisits)
    const standing = tradeStandingLine(city, seen, traderVisits, standings, events)
    const trade =
      howToTrade ||
      standing !== undefined ||
      warehousesInSight(city, { cities, buildings }).length > 0 ||
      (!noCaravans && takesTransfers(city, { buildings }, realmId)) ||
      npcStoragesInSight(city, { buildings }).length > 0 ||
      npcStablesInSight(city, { buildings }).length > 0 ||
      traderStopsAt(v, traders, traderVisits).length > 0 ||
      offerStoragesOf(v, { cities, buildings }, realmId).length > 0
    const body: Record<CitySectionId, ReactNode> = {
      overview: (
        <>
          <div className="sec">
            <p className="city-details">
              {overview.residents} {overview.residents === 1 ? 'resident' : 'residents'} in sight ·
              housing for {overview.housing}
            </p>
            {overview.buildings.length > 0 && (
              <p className="city-details">
                {overview.buildings.map(([k, n]) => buildingCount(k, n)).join(', ')}
              </p>
            )}
            <TemperamentLine temperament={city.temperament} />
            <MoodLine stance={city.stance} against={city.retaliatingAgainst} />
            <Reaction city={city} />
            {noTradeNote(city, trade) && (
              <p className="city-details muted">{noTradeNote(city, trade)}</p>
            )}
          </div>
          <Buying
            buy={describeBuying(city, { residents, buildings }, realmId)}
            onBuy={(buyerId) => onBuyCity(buyerId, v.id)}
          />
        </>
      ),
      stock: (
        <div className="sec">
          <GoodsGrid items={stock} label={`Stock in ${v.name}`} />
        </div>
      ),
      trade: (
        <TradeSection
          {...props}
          view={v}
          howToTrade={howToTrade}
          standing={standing}
          sending={sending}
          offersAt={offersAt}
        />
      ),
      gates: <Gates gates={gates} onSetGate={onSetGate} />,
    }
    return (
      <li key={v.id} className={relationshipClass(row.rel)}>
        {head}
        {citySections({ own, stock: stock.length, trade, gates: gates.length }).map((s) => (
          <CitySection key={s.id} title={s.title}>
            {body[s.id]}
          </CitySection>
        ))}
      </li>
    )
  }
  return (
    <section className="city-inspector" aria-label="Cities in sight" ref={list}>
      <PanelHead title="Cities in sight">
        {views.length === 0 ? 'none in sight' : `${views.length} in sight`}
      </PanelHead>
      {debt > 0 && (
        <p className="sec bad city-debt">
          You owe the Trade Organization {debt} Coins. A resident can pay at any of its warehouses.
        </p>
      )}
      {lists
        .filter((l) => l.id !== 'lastSeen')
        .map((l) => (
          <CityList key={l.id} title={l.title} rows={l.rows}>
            {l.rows.map(inSightItem)}
          </CityList>
        ))}
      {outposts.length > 0 && (
        <>
          <ListHead title="Outpost storages" count={outposts.length} />
          {outposts.map(offersAt)}
        </>
      )}
      {lastSeenList && (
        <CityList title={lastSeenList.title} rows={lastSeenList.rows}>
          {lastSeenList.rows.map((row) => (
            <RememberedCity
              key={row.id}
              row={row}
              city={lastSeen.cities.find((c) => c.id === row.id)!}
              lastSeen={lastSeen}
              tick={tick}
              open={openId === row.id}
              onOpen={onOpen}
              cityView={cityView}
            />
          ))}
        </CityList>
      )}
    </section>
  )
}

/** One headed section of an opened city, open until the Player folds it (`CONTEXT.md`: Cities tab). */
function CitySection({ title, children }: { title: string; children: ReactNode }) {
  return (
    <details className="city-section" open>
      <summary className="rw grp">
        <span className="b grow">{title}</span>
      </summary>
      <div className="city-section-body">{children}</div>
    </details>
  )
}

/** A list's title and count, as a group row of the kit. */
function ListHead({ title, count }: { title: string; count: number }) {
  return (
    <div className="rw grp">
      <h2 className="lb grow">{title}</h2>
      <span className="mono">{count}</span>
    </div>
  )
}

/** One of the Cities tab's lists under its title and count (`CONTEXT.md`: Cities tab). */
function CityList({
  title,
  rows,
  children,
}: {
  title: string
  rows: CityRow[]
  children: ReactNode
}) {
  return (
    <>
      <ListHead title={title} count={rows.length} />
      <ul className="city-rows" aria-label={title}>
        {children}
      </ul>
    </>
  )
}

/**
 * A city's row in the Cities tab, two lines (`CONTEXT.md`: Cities tab): its name and whose it
 * is in that relation's colour; under them the Player's own city's residents against housing and
 * the key goods in its storages, or how long ago a city was last seen. An occupation stays under it.
 */
function CityRowHead({
  row,
  open,
  onOpen,
  cityView,
}: {
  row: CityRow
  open: boolean
  onOpen: (id: string | undefined) => void
  cityView: CityViewing
}) {
  const facts = row.goods || row.ago || row.occupation
  const show = cityView.show(row.id)
  return (
    <div className={open ? 'city-row sel' : 'city-row'} data-city={row.id}>
      <div className="city-row-head">
        <button
          type="button"
          className="rw city-row-open"
          aria-expanded={open}
          onClick={() => onOpen(open ? undefined : row.id)}
        >
          <span className="dot" aria-hidden="true" />
          <span className="grow">
            <span className="b">{row.name}</span> ·{' '}
            <span className="city-row-whose">{row.whose}</span>
            {row.housing && (
              <span className="mono" aria-label="Residents against housing">
                {' '}
                · {row.housing.residents}/{row.housing.room} residents
              </span>
            )}
          </span>
          <span aria-hidden="true">{open ? '▾' : '▸'}</span>
        </button>
        {show && (
          <button
            type="button"
            className="btn sm"
            aria-label={`Show ${row.name} on the map`}
            title="Show on the map (the overview)"
            onClick={show}
          >
            Show
          </button>
        )}
        {cityView.cityId === row.id ? (
          <button
            type="button"
            className="btn sm"
            aria-label={`Leave ${row.name}’s view`}
            onClick={cityView.leave}
          >
            Leave
          </button>
        ) : (
          cityView.problem(row.id) === undefined && (
            <button
              type="button"
              className="btn sm"
              aria-label={`Enter ${row.name}`}
              title="Show the city and everything in it (City view)"
              onClick={() => cityView.enter(row.id)}
            >
              Enter
            </button>
          )
        )}
      </div>
      {facts && (
        <div className="city-row-facts">
          {row.goods && <GoodsGrid items={row.goods} label={`Goods in ${row.name}`} />}
          {row.ago && <span className="mu">Seen {row.ago}</span>}
          {row.occupation && (
            <p className={`occupation${row.occupation.warning ? ' warn' : ''}`}>
              {row.occupation.text}
            </p>
          )}
        </div>
      )}
    </div>
  )
}

/**
 * A city the Player remembers out of sight (`CONTEXT.md`: Last seen): when they last saw it, then
 * its buildings and prices as they were, greyed. Nothing can be done there from here.
 */
function RememberedCity({
  row,
  city,
  lastSeen,
  tick,
  open,
  onOpen,
  cityView,
}: {
  row: CityRow
  city: LastSeen['cities'][number]
  lastSeen: LastSeen
  tick: number
  open: boolean
  onOpen: (id: string | undefined) => void
  cityView: CityViewing
}) {
  const head = <CityRowHead {...{ row, open, onOpen, cityView }} />
  const problem = cityView.problem(row.id)
  if (!open) return <li className={relationshipClass(row.rel)}>{head}</li>
  const overview = cityOverview(city, { residents: [], buildings: lastSeen.buildings })
  const warehouses = warehousesInSight(city, lastSeen)
  const storages = npcStoragesInSight(city, lastSeen)
  const body: Partial<Record<CitySectionId, ReactNode>> = {
    overview: (
      <div className="sec">
        <p className="city-details">{lastSeenText(city.seenAt, tick)}</p>
        {problem && <p className="city-details">{problem}</p>}
        <TemperamentLine temperament={city.temperament} />
        <p className="city-details">Housing for {overview.housing}</p>
        {overview.buildings.length > 0 && (
          <p className="city-details">
            {overview.buildings.map(([k, n]) => buildingCount(k, n)).join(', ')}
          </p>
        )}
        <p className="mu">Read only: as you last saw it.</p>
      </div>
    ),
    trade: (
      <>
        {warehouses.map((w) => (
          <Prices key={w.id} warehouse={w} lists={tradeLists(w, lastSeen)} />
        ))}
        {storages.map((s) => (
          <Prices key={s.id} warehouse={s} lists={tradeLists(s, lastSeen)} place="Storage" />
        ))}
      </>
    ),
  }
  const trade = warehouses.length + storages.length > 0
  return (
    <li className={relationshipClass(row.rel)}>
      {head}
      <div className="last-seen">
        {citySections({ own: false, stock: 0, trade, gates: 0 }).map((s) => (
          <CitySection key={s.id} title={s.title}>
            {body[s.id]}
          </CitySection>
        ))}
      </div>
    </li>
  )
}

/** What an NPC city is after for now (`CONTEXT.md`: Stance), for whoever sees it. */
function MoodLine({ stance, against }: { stance: Stance | undefined; against?: string }) {
  const line = moodLine(stance, against)
  if (!line) return null
  return (
    <p className="city-details" aria-label="Mood">
      {line}
    </p>
  )
}

/** What an NPC city is like (`CONTEXT.md`: Temperament), for whoever sees it. */
function TemperamentLine({ temperament }: { temperament: Temperament | undefined }) {
  const line = temperamentLine(temperament)
  if (!line) return null
  return (
    <p className="city-details" aria-label="Temperament">
      {line}
    </p>
  )
}

/**
 * What an NPC city that holds the Player in low standing won't do (`CONTEXT.md`: NPC city
 * reaction): let their residents through its gates, trade, hire out, or sell itself.
 */
function Reaction({ city }: { city: SeenCity }) {
  if (!city.refuses && !city.wontSell) return null
  return (
    <div className="col city-reaction" aria-label="Reaction">
      {city.refuses && (
        <p className="bad">
          It holds you in low standing: it won’t trade with you or hire out to you, and its gates
          are shut to your residents.
        </p>
      )}
      {city.wontSell && <p className="bad">It won’t sell itself to you.</p>}
    </div>
  )
}

/**
 * An NPC city's price (`CONTEXT.md`: Buying a city), the coins the Player's residents on its town
 * hall carry, and the buy order for one of them once there.
 */
function Buying({ buy, onBuy }: { buy: BuyView | undefined; onBuy: (buyerId: string) => void }) {
  if (!buy) return null
  const enough = buy.coins >= buy.price
  return (
    <div className="sec city-buying" aria-label="Buying">
      <div className="fx wrap">
        <div className="grow">
          <p className="b">Price: {buy.price} coins</p>
          {buy.townHall && !buy.buyerId && (
            <p className="mu">
              To buy it, bring residents carrying the coins to its town hall at ({buy.townHall.x},{' '}
              {buy.townHall.y}).
            </p>
          )}
          {buy.buyerId && (
            <p className="mu">Your residents at its town hall carry {buy.coins} coins.</p>
          )}
        </div>
        {buy.buyerId && (
          <button
            type="button"
            className={enough ? 'btn sm gold' : 'btn sm off'}
            disabled={!enough}
            onClick={() => onBuy(buy.buyerId!)}
          >
            Buy for {buy.price} coins
          </button>
        )}
      </div>
    </div>
  )
}

/** A city's finished gates, each open or closed, with a button to change it. */
function Gates({
  gates,
  onSetGate,
}: {
  gates: Building[]
  onSetGate: (gateId: string, open: boolean) => void
}) {
  if (gates.length === 0) return null
  return (
    <ul className="sec city-gates" aria-label="Gates">
      {gates.map((g) => {
        const open = !isClosed(g)
        return (
          <li key={g.id} className="fx">
            <span className="grow">
              Gate at ({g.x}, {g.y}): <span className="b">{open ? 'open' : 'closed'}</span>
            </span>
            <button type="button" className="btn sm" onClick={() => onSetGate(g.id, !open)}>
              {open ? 'Close' : 'Open'}
            </button>
          </li>
        )
      })}
    </ul>
  )
}
