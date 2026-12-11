import { BUILDING_KINDS, BUILDING_SPECS, TICKS_PER_GAME_DAY } from '@csp/balance'
import { SITES_OF_MOVERS } from '../building/building.js'
import { offerStoragesOf } from '../trade/offers-view.js'
import {
  deliveryStorage,
  quoteDelivery,
  quotePickUp,
  quoteTrade,
  tradeCoinWarehouse,
} from '../trade/warehouse.js'
import {
  handsOf,
  loadOf,
  quoteTransfer,
  transferTiles,
  cutSwap,
  npcSwapRates,
  quoteTraderTrade,
  canWork,
} from '@csp/lang-wasm'
import { nearestWarehouse } from '../trade/transfer.js'
import { carriageCapacity } from '../transport/carriages.js'
import type {
  CarriageHorse,
  Stock,
  Building,
  BuildingKind,
  Carriage,
  DeliveryQuote,
  Good,
  NpcCityPrice,
  NpcHorseOffer,
  PricedGood,
  SwapQuote,
  SwapRate,
  TradeHolder,
  TradeLimit,
  TradeQuote,
  TradeSide,
  City,
  RealmLabel,
  Resident,
  SeenCity,
  WarehousePrice,
  SeenResident,
  SeenCarriage,
  SeenTrader,
  TraderVisit,
  SeenBuilding,
} from '@csp/shared-types'
import { quoteSwap, noSwap } from '../trade/swap.js'
import { wrapDistance } from '../world/terrain.js'
import { aboutTime } from '../residents/estimates.js'
import { GOOD_WEIGHT } from '../world/narrowed.js'
import { isAt } from '../building/footprint.js'
import { occupationTicksLeft } from './city.js'
import type { Shown } from '../trade/protocol.js'
import { TRADE_ORG, TRADE_ORG_NAME } from '@csp/shared-types'
import { faresKnown, loadKnown } from '../residents/seen.js'

/** What the city inspector says about a city in sight, from what the Player sees of it. */
export interface CityView {
  id: string
  /** A warehouse, or an NPC city’s storage: its footprint is where traders stand. */
  name: string
  /** Whose city it is (`CONTEXT.md`: City, NPC city). */
  whose: string
  /** Residents in sight who live there. */
  residents: number
  /** Its buildings in sight, by kind, most first. */
  buildings: [BuildingKind, number][]
}

/**
 * Building names as the city inspector shows them: in lower case, and a site of what moves off
 * once finished as that site ("carriage site").
 */
export const BUILDING_NAMES: Record<BuildingKind, string> = Object.fromEntries(
  BUILDING_KINDS.map((kind) => {
    const name = BUILDING_SPECS[kind].label.toLowerCase()
    return [kind, SITES_OF_MOVERS.includes(kind) ? `${name} site` : name]
  }),
) as Record<BuildingKind, string>

/** "3 houses", "1 storage". */
export function buildingCount(kind: BuildingKind, n: number): string {
  const name = BUILDING_NAMES[kind]
  return `${n} ${n === 1 ? name : name.endsWith('s') ? `${name}es` : `${name}s`}`
}

/**
 * Describes a city in sight: your own, a city of another realm (by its name when the Player
 * knows it), the Trade Org HQ, a trading post, or an NPC city run by the game.
 */
export function describeCity(
  city: City,
  seen: { residents: SeenResident[]; buildings: Building[] },
  realmId: string,
  realms: RealmLabel[],
): CityView {
  const whose =
    city.tradeOrg === 'hq'
      ? 'Trade Org HQ'
      : city.tradeOrg === 'post'
        ? 'Trading post'
        : city.realmId === null
          ? 'NPC city'
          : city.realmId === realmId
            ? 'Your city'
            : `City of the realm of ${realms.find((r) => r.realmId === city.realmId)?.realm ?? 'another Player'}`
  const counts = new Map<BuildingKind, number>()
  for (const b of seen.buildings) {
    if (b.cityId === city.id && !b.site) counts.set(b.kind, (counts.get(b.kind) ?? 0) + 1)
  }
  return {
    id: city.id,
    name: city.name,
    whose,
    residents: seen.residents.filter((r) => r.cityId === city.id).length,
    buildings: [...counts].sort((a, b) => b[1] - a[1]),
  }
}

/** Who occupies a city's town hall, as the tile card and the city inspector say it. */
export interface OccupationView {
  /** The realm occupying it, by its own name or "you", and the game days left. */
  text: string
  /** The Player's own city: they are about to lose it. */
  warning: boolean
  /** The occupying realm (or NPC city), for its colour. */
  realmId: string
}

/**
 * Who occupies a city's town hall and how long is left before the city is captured
 * (`CONTEXT.md`: Occupying a town hall), when the Player sees it: only while the hall is in sight,
 * which the server decides. A part of a game day left counts as a day.
 */
export function describeOccupation(
  city: Pick<City, 'realmId'> & Partial<Pick<City, 'occupation'>>,
  tick: number,
  realmId: string,
  realms: RealmLabel[],
): OccupationView | undefined {
  const o = city.occupation ?? null
  const ticks = occupationTicksLeft({ tick }, { occupation: o })
  if (!o || ticks === null) return undefined
  const by =
    o.realmId === realmId
      ? 'you'
      : o.realmId === TRADE_ORG
        ? TRADE_ORG_NAME
        : (realms.find((r) => r.realmId === o.realmId)?.realm ?? 'another realm')
  const days = Math.max(1, Math.ceil(ticks / TICKS_PER_GAME_DAY))
  return {
    text: `Occupied by ${by}, ${days} game ${days === 1 ? 'day' : 'days'} left`,
    warning: city.realmId === realmId,
    realmId: o.realmId,
  }
}

/** What the city inspector offers for buying an NPC city (`CONTEXT.md`: Buying a city). */
export interface BuyView {
  /** The price in Coins it names. */
  price: number
  /** Its town hall, where the coins have to be carried; missing when it isn't in sight. */
  townHall?: { x: number; y: number }
  /** Coins the Player's residents on its town hall carry together. */
  coins: number
  /** One of the Player's residents on its town hall, to give the buy order; none when nobody is. */
  buyerId?: string
}

/** How the Player could buy a city in sight, or undefined when it isn't for sale. */
export function describeBuying(
  city: SeenCity,
  seen: { residents: SeenResident[]; buildings: Building[] },
  realmId: string,
): BuyView | undefined {
  if (city.price === undefined) return undefined
  const hall = seen.buildings.find((b) => b.id === city.townHallId)
  if (!hall) return { price: city.price, coins: 0 }
  const here = seen.residents.filter((r) => r.owner === realmId && isAt(r, hall))
  return {
    price: city.price,
    townHall: { x: hall.x, y: hall.y },
    coins: here.reduce((n, r) => n + (r.carried.coins ?? 0), 0),
    ...(here[0] ? { buyerId: here[0].id } : {}),
  }
}

/**
 * A Trade Org warehouse in sight and its prices (`CONTEXT.md`: Warehouse prices), or the like for
 * an NPC city's storage or a wandering trader at a stop.
 */
export interface WarehouseView {
  id: string
  /** A warehouse, an NPC city’s storage or a trader’s carriage: its footprint is where traders stand. */
  kind: BuildingKind
  x: number
  y: number
  prices: Shown<WarehousePrice>[]
  /** A warehouse inside the HQ's inner ring, no place to trade (`CONTEXT.md`: Warehouse). */
  innerRing?: true
}

/**
 * The prices of a city's warehouses in sight, as the server names them: anyone with a resident in
 * sight of a warehouse sees its prices, and what it holds only when they see inside
 * (`CONTEXT.md`: Seeing inside a storage). Warehouses that price nothing (the HQ's coin warehouse)
 * are left out.
 */
export function warehousesInSight(
  city: City,
  seen: { cities: City[]; buildings: SeenBuilding[] },
): WarehouseView[] {
  return seen.buildings
    .filter((b) => b.kind === 'warehouse' && b.cityId === city.id)
    .map((b) => ({
      id: b.id,
      kind: b.kind,
      x: b.x,
      y: b.y,
      prices: b.prices ?? [],
      ...(b.innerRing ? { innerRing: true as const } : {}),
    }))
    .filter((w) => w.prices.length > 0)
}

/**
 * Who of the Player's could trade at a warehouse in sight (`CONTEXT.md`: Trading with the Trade
 * Organization): their residents on its tile, and their carriages there to trade from instead of
 * hands.
 */
export interface TradersView {
  residents: Resident[]
  carriages: Carriage[]
}

/** The Player’s residents and carriages at a warehouse (or an NPC city’s storage). */
export function tradersAt(
  warehouse: Pick<Building, 'kind' | 'x' | 'y'>,
  seen: { residents: SeenResident[]; carriages: SeenCarriage[] },
  realmId: string,
): TradersView {
  const here = (t: { x: number; y: number }) => isAt(t, warehouse)
  return {
    residents: seen.residents.filter((r) => r.owner === realmId && here(r)).filter(faresKnown),
    carriages: seen.carriages.filter((k) => k.realmId === realmId && here(k)).filter(loadKnown),
  }
}

/**
 * What a trader trades with: a resident's hands, or `carriage` with its room by its horse among
 * `horses`.
 */
function holderOf(
  resident: Resident,
  carriage: Carriage | undefined,
  tick: number,
  horses: readonly CarriageHorse[],
): TradeHolder {
  return carriage
    ? loadOf(carriage, carriageCapacity({ horses, carriages: [carriage] }, carriage))
    : handsOf(resident, tick)
}

/**
 * A trade previewed both ways, each saying what cut it short (`TradeQuote.limit`), and what the
 * trader holds: their hands or the carriage, with the room left.
 */
export interface TradePreview {
  buy: TradeQuote
  sell: TradeQuote
  holder: TradeHolder
}

/**
 * The Player's residents on their way to a warehouse or an NPC city's storage (`CONTEXT.md`: Trade
 * section): walking, riding or driving to a tile of it and not there yet.
 */
export function onTheWay(
  place: Pick<Building, 'kind' | 'x' | 'y'>,
  seen: { residents: SeenResident[] },
  realmId: string,
  size: number,
): Resident[] {
  return seen.residents
    .filter((r) => r.owner === realmId)
    .filter(faresKnown)
    .filter((r) => {
      const o = r.order
      return (
        (o?.kind === 'walkTo' || o?.kind === 'drive') &&
        isAt(o.target, place, size) &&
        !isAt(r, place, size)
      )
    })
}

/**
 * One of the Player's that the trade section can send to a warehouse or an NPC city's storage
 * (`CONTEXT.md`: Trade section): a resident who walks there, or a carriage with the resident who
 * drives it.
 */
export interface SendView {
  /** Who is given the order: the walker, or the carriage's driver. */
  residentId: string
  /** The carriage driven there, if it is one. */
  carriageId?: string
  name: string
  /** How far it is, in tiles as the crow flies, rounded. */
  tiles: number
  /** What they carry: coins and goods in hand, or the carriage's load. */
  carries: Stock
}

/**
 * Whom the trade section offers to send to a warehouse or an NPC city's storage, nearest first:
 * the Player's grown residents elsewhere in sight, and their carriages elsewhere with a grown
 * resident of theirs on the tile to drive it (`CONTEXT.md`: Child). Those on their way there
 * already (`onTheWay`) and the carriages they drive are left out.
 */
export function sendable(
  place: Pick<Building, 'kind' | 'x' | 'y'>,
  seen: { residents: SeenResident[]; carriages: SeenCarriage[] },
  realmId: string,
  size: number,
  tick: number,
): SendView[] {
  const going = onTheWay(place, seen, realmId, size)
  const driven = new Set(going.map((r) => (r.order?.kind === 'drive' ? r.order.carriageId : '')))
  const free = seen.residents
    .filter((r) => r.owner === realmId)
    .filter(faresKnown)
    .filter((r) => canWork(r, tick) && !isAt(r, place, size) && !going.includes(r))
  const tiles = (t: { x: number; y: number }) => Math.round(wrapDistance(size, t, place))
  const walkers = free.map((r) => ({
    residentId: r.id,
    name: r.name,
    tiles: tiles(r),
    carries: r.carried,
  }))
  const carriages = seen.carriages
    .filter((k) => k.realmId === realmId && !driven.has(k.id) && !isAt(k, place, size))
    .filter(loadKnown)
    .flatMap((k) => {
      const driver = free.find((r) => r.x === k.x && r.y === k.y)
      if (!driver) return []
      const name = `carriage ${k.id}, driven by ${driver.name}`
      return [{ residentId: driver.id, carriageId: k.id, name, tiles: tiles(k), carries: k.load }]
    })
  return [...walkers, ...carriages].sort((a, b) => a.tiles - b.tiles)
}

/** "Ann is on the way, about 3 min (half a game day)", or without the time while it isn't known. */
export function onTheWayLine(name: string, arrives: number | undefined): string {
  return arrives === undefined
    ? `${name} is on the way`
    : `${name} is on the way, ${aboutTime(arrives)}`
}

/**
 * What buying and selling up to `units` of a good would move for one of the Player's residents,
 * from their hands or `carriage` (`quoteTrade`, room by its horse among `horses`), from what
 * the Player sees. The server decides; this is the preview.
 */
export function previewTrade(
  seen: { cities: City[]; buildings: Building[] },
  warehouseId: string,
  resident: Resident,
  carriage: Carriage | undefined,
  good: PricedGood,
  units: number,
  tick: number,
  horses: readonly CarriageHorse[],
): TradePreview {
  const warehouse = seen.buildings.find((b) => b.id === warehouseId)
  const holder = holderOf(resident, carriage, tick, horses)
  const none = { units: 0, coins: 0 }
  if (!warehouse || !(units > 0)) return { buy: none, sell: none, holder }
  return {
    buy: quoteTrade(seen, warehouse, holder, 'buy', good, units),
    sell: quoteTrade(seen, warehouse, holder, 'sell', good, units),
    holder,
  }
}

/**
 * What a swap of up to `units` of `want` for `give` at a Trade Org warehouse would move for one of
 * the Player's residents, from their hands or `carriage` (`quoteSwap`), from what the Player sees.
 * The server decides; this is the preview.
 */
export function previewSwap(
  seen: { cities: City[]; buildings: Building[] },
  warehouseId: string,
  resident: Resident,
  carriage: Carriage | undefined,
  give: PricedGood,
  want: PricedGood,
  units: number,
  tick: number,
  horses: readonly CarriageHorse[],
): SwapQuote {
  const warehouse = seen.buildings.find((b) => b.id === warehouseId)
  if (!warehouse || !(units > 0)) return noSwap()
  const holder = holderOf(resident, carriage, tick, horses)
  return quoteSwap(seen, warehouse, holder, give, want, units)
}

/** A city of the Player's that a delivery can go to or a pick-up come from, and its storage. */
export interface DeliveryCity {
  id: string
  /** A warehouse, or an NPC city’s storage: its footprint is where traders stand. */
  name: string
  storage: Building
}

/** The Player's cities with a storage in sight (`deliveryStorage`; `CONTEXT.md`: Delivery). */
export function deliveryCities(
  seen: { cities: City[]; buildings: Building[] },
  realmId: string,
): DeliveryCity[] {
  return seen.cities
    .filter((c) => c.realmId === realmId)
    .flatMap((c) => {
      const storage = deliveryStorage(seen, c.id)
      return storage ? [{ id: c.id, name: c.name, storage }] : []
    })
}

/**
 * What buying up to `units` of a good for delivery to `city`, paid from the resident's hands or
 * `carriage`, and selling up to `units` from its storage for a pick-up would come to
 * (`quoteDelivery`, `quotePickUp`), from what the Player sees. The server decides; this is the
 * preview. `mapSize` is the map's.
 */
export function previewDelivery(
  seen: { cities: City[]; buildings: Building[] },
  warehouseId: string,
  resident: Resident,
  carriage: Carriage | undefined,
  good: PricedGood,
  units: number,
  city: DeliveryCity,
  mapSize: number,
): { buy: DeliveryQuote; sell: DeliveryQuote } {
  const warehouse = seen.buildings.find((b) => b.id === warehouseId)
  const none = { units: 0, coins: 0, fee: 0 }
  if (!warehouse || !(units > 0)) return { buy: none, sell: none }
  const tiles = wrapDistance(mapSize, warehouse, city.storage)
  const payer = carriage ? carriage.load : resident.carried
  const held = city.storage.stock?.[good] ?? 0
  const budget = tradeCoinWarehouse(seen, warehouse)?.stock?.coins ?? 0
  return {
    buy: quoteDelivery(seen, warehouse, payer, good, units, tiles),
    sell: quotePickUp(seen, warehouse, good, units, held, tiles, budget),
  }
}

/**
 * Whether the Player can send a transfer to the city (`CONTEXT.md`: Transfer): it is another
 * realm's, with a storage the Player sees.
 */
export function takesTransfers(
  city: City,
  seen: { buildings: Building[] },
  realmId: string,
): boolean {
  return city.realmId !== null && city.realmId !== realmId && !!deliveryStorage(seen, city.id)
}

/**
 * What a transfer of up to `units` of a good picked up at the Player's city `from` for the city
 * `toCityId` would take there (`quoteTransfer`, `CONTEXT.md`: Transfer), from what the Player
 * sees: the units and fee, coming from the warehouse in sight nearest `from`. Undefined when no
 * warehouse or the recipient's storage is in sight. The server decides; this is the preview.
 */
export function previewTransfer(
  seen: { cities: City[]; buildings: Building[] },
  from: DeliveryCity,
  toCityId: string,
  good: Good,
  units: number,
  mapSize: number,
): { units: number; fee: number } | undefined {
  const to = deliveryStorage(seen, toCityId)
  const warehouse = nearestWarehouse(seen, from.storage, mapSize)
  if (!to || !warehouse || !(units > 0)) return undefined
  const tiles = transferTiles(mapSize, warehouse, from.storage, to)
  return quoteTransfer(from.storage.stock ?? {}, good, units, tiles)
}

/**
 * The storages of an NPC city in sight, each with the city's prices to the Player
 * (`CONTEXT.md`: Trading with an NPC city). None when the city names no prices: it refuses the
 * Player, or no storage of it is in sight.
 */
export function npcStoragesInSight(
  city: SeenCity,
  seen: { buildings: Building[] },
): WarehouseView[] {
  const prices = city.trade
  if (!prices) return []
  return seen.buildings
    .filter((b) => b.kind === 'storage' && !b.site && b.cityId === city.id)
    .map((b) => ({ id: b.id, kind: b.kind, x: b.x, y: b.y, prices }))
}

/**
 * An NPC city's stable in sight (`CONTEXT.md`: Horse market): the horses it lists there, and the
 * Player's own standing in it.
 */
export interface NpcStableView extends WarehouseView {
  horses: NpcHorseOffer[]
  toSell: NpcHorseOffer[]
}

/**
 * The stables of an NPC city in sight with horses it lists to the Player or of the Player's standing
 * in them (`SeenCity.horses`, `SeenCity.horsesToSell`).
 */
export function npcStablesInSight(
  city: SeenCity,
  seen: { buildings: Building[] },
): NpcStableView[] {
  const offers = city.horses ?? []
  const toSell = city.horsesToSell ?? []
  return seen.buildings
    .filter((b) => b.kind === 'stable' && !b.site && b.cityId === city.id)
    .map((b) => ({
      id: b.id,
      kind: b.kind,
      x: b.x,
      y: b.y,
      prices: [],
      horses: offers.filter((h) => h.stableId === b.id),
      toSell: toSell.filter((h) => h.stableId === b.id),
    }))
    .filter((s) => s.horses.length + s.toSell.length > 0)
}

/** A wandering trader at a stop, for the Trade section of the city it stands at. */
export interface TraderStopView extends WarehouseView {
  /** The trader's id, which `id` is too; the carriage whose load it trades. */
  carriageId?: string
  /** The tick it goes on. */
  until: number
  /** Its prices aren't known, as it isn't in sight: all there is to do is send someone. */
  unseen: boolean
}

/**
 * The wandering traders standing at the city (`CONTEXT.md`: Trader stop), as the Trade section shows
 * them: those in sight with their prices, and those only known from a notice with none.
 */
export function traderStopsAt(
  city: Pick<City, 'id'>,
  traders: readonly SeenTrader[],
  visits: readonly TraderVisit[],
): TraderStopView[] {
  const seen = traders.flatMap((t): TraderStopView[] =>
    t.standing?.cityId === city.id
      ? [
          {
            id: t.id,
            kind: 'carriage',
            x: t.standing.x,
            y: t.standing.y,
            prices: t.prices ?? [],
            carriageId: t.carriageId,
            until: t.standing.until,
            unseen: false,
          },
        ]
      : [],
  )
  const heard = visits
    .filter((v) => v.cityId === city.id && !seen.some((s) => s.id === v.traderId))
    .map((v): TraderStopView => ({
      id: v.traderId,
      kind: 'carriage',
      x: v.x,
      y: v.y,
      prices: [],
      until: v.until,
      unseen: true,
    }))
  return [...seen, ...heard]
}

/**
 * Whether the city's panel shows trading (`CONTEXT.md`: Trade section): a warehouse or NPC
 * storage of it in sight, a wandering trader standing at it, a transfer the Player can send it, or a
 * storage with offers or that the Player can post one at (`CONTEXT.md`: Offer). Then it links "How
 * to trade".
 */
export function tradesHere(
  city: SeenCity,
  seen: { cities: City[]; buildings: SeenBuilding[]; traders?: readonly SeenTrader[] },
  realmId: string,
  visits: readonly TraderVisit[] = [],
): boolean {
  return (
    warehousesInSight(city, seen).length > 0 ||
    npcStoragesInSight(city, seen).length > 0 ||
    npcStablesInSight(city, seen).length > 0 ||
    traderStopsAt(city, seen.traders ?? [], visits).length > 0 ||
    takesTransfers(city, seen, realmId) ||
    offerStoragesOf(city, seen, realmId).length > 0
  )
}

/**
 * What buying and selling up to `units` of a good would move with a wandering trader at a stop
 * (`quoteTraderTrade`), for one of the Player's on its tile, who sees its load. `escortIds` is its
 * crew, whose Food on board isn't for sale. The server decides; this is the preview.
 */
export function previewTraderTrade(
  trader: Pick<SeenTrader, 'escortIds'>,
  wagon: Carriage | undefined,
  resident: Resident,
  carriage: Carriage | undefined,
  good: PricedGood,
  units: number,
  tick: number,
  horses: readonly CarriageHorse[],
): TradePreview {
  const holder = holderOf(resident, carriage, tick, horses)
  const none = { units: 0, coins: 0 }
  if (!wagon || !(units > 0)) return { buy: none, sell: none, holder }
  const capacity = carriageCapacity({ horses, carriages: [wagon] }, wagon)
  const quote = (side: TradeSide) =>
    quoteTraderTrade(trader, wagon.load, capacity, holder, side, good, units)
  return { buy: quote('buy'), sell: quote('sell'), holder }
}

/**
 * About what a trade with an NPC city at its `storage` would move (`CONTEXT.md`: Trading with an
 * NPC city), from the prices it names the Player (none when it won't trade with them,
 * `CONTEXT.md`: NPC city reaction): each unit at today's price, cut down to its surplus or what it
 * lacks of its reserve, what that storage holds, the coins on either side and what fits, saying
 * which cut it. The server prices each unit as the stock moves, so the coins may differ a little.
 */
export function previewNpcTrade(
  prices: NpcCityPrice[] | undefined,
  storage: Building,
  resident: Resident,
  carriage: Carriage | undefined,
  good: PricedGood,
  units: number,
  tick: number,
  horses: readonly CarriageHorse[],
): TradePreview {
  const holder = holderOf(resident, carriage, tick, horses)
  if (!prices) {
    const refused = { units: 0, coins: 0, limit: 'refused' as const }
    return { buy: refused, sell: refused, holder }
  }
  const line = prices.find((p) => p.good === good)
  const none = { units: 0, coins: 0 }
  if (!line || !(units > 0)) return { buy: none, sell: none, holder }
  // How many units `coins` pay for at `price` each.
  const perPrice = (coins: number, price: number) => (price > 0 ? coins / price : Infinity)
  // How many units fit when each adds `per` kg to the holder.
  const fits = (per: number) => (per > 0 ? (holder.room + 1e-9) / per : Infinity)
  const perBuy = GOOD_WEIGHT[good] - line.sell * GOOD_WEIGHT.coins
  const perSell = line.buy * GOOD_WEIGHT.coins - GOOD_WEIGHT[good]
  const buy = cutDown(units, [
    ['stock', line.forSale],
    ['stock', storage.stock?.[good] ?? 0],
    ['coins', perPrice(holder.stock.coins ?? 0, line.sell)],
    ['room', fits(perBuy)],
  ])
  const sell = cutDown(units, [
    ['unwanted', line.wanted],
    ['held', holder.stock[good] ?? 0],
    ['theirCoins', perPrice(storage.stock?.coins ?? 0, line.buy)],
    ['room', fits(perSell)],
  ])
  return {
    buy: { ...buy, coins: buy.units * line.sell },
    sell: { ...sell, coins: sell.units * line.buy },
    holder,
  }
}

/**
 * About what a swap with an NPC city at its `storage` would move (`CONTEXT.md`: Swap), from the
 * prices it names the Player (none when it won't trade with them): each unit at today's price, cut
 * down to its surplus that storage holds, what it lacks of its reserve, what the trader holds and
 * what fits, saying which cut it. The server prices each unit as the stock moves, so it may differ
 * a little.
 */
export function previewNpcSwap(
  prices: NpcCityPrice[] | undefined,
  storage: Building,
  resident: Resident,
  carriage: Carriage | undefined,
  give: PricedGood,
  want: PricedGood,
  units: number,
  tick: number,
  horses: readonly CarriageHorse[],
): SwapQuote {
  if (!prices) return noSwap('refused')
  const giveLine = prices.find((p) => p.good === give)
  const wantLine = prices.find((p) => p.good === want)
  if (!giveLine || !wantLine || !(units > 0)) return noSwap()
  return cutSwap({
    give,
    want,
    wanted: units,
    holder: holderOf(resident, carriage, tick, horses),
    spare: Math.min(wantLine.forSale, storage.stock?.[want] ?? 0),
    takes: giveLine.wanted,
    placeCoins: storage.stock?.coins ?? 0,
    wantPrice: () => wantLine.sell,
    givePrice: () => giveLine.buy,
  })
}

/**
 * An NPC city's rates at one of its storages (`CONTEXT.md`: Swap), from the prices it names the
 * Player: what it has spare counts only as far as this storage holds it, where the Player sees
 * inside, as a swap there is cut down the same way.
 */
export function ratesAt(w: WarehouseView, seen: { buildings: Building[] }): SwapRate[] {
  const stock = seen.buildings.find((b) => b.id === w.id)?.stock
  const lines = w.prices as Shown<NpcCityPrice>[]
  return npcSwapRates(
    stock ? lines.map((p) => ({ ...p, forSale: Math.min(p.forSale, stock[p.good] ?? 0) })) : lines,
  )
}

/** A rate as the Trade section lists it: "3 wood for 1 stone". The labels are the goods', lower case. */
export function rateText(rate: SwapRate, giveLabel: string, wantLabel: string): string {
  return `${rate.gives} ${giveLabel} for ${rate.units} ${wantLabel}`
}

/** Up to `wanted` whole units under each bound, and the first bound that cut it short. */
function cutDown(
  wanted: number,
  bounds: [TradeLimit, number][],
): { units: number; limit?: TradeLimit } {
  const units = Math.floor(Math.min(wanted, ...bounds.map(([, n]) => n)))
  if (units >= wanted) return { units }
  const [limit] = bounds.find(([, n]) => Math.floor(n) <= units)!
  return { units, limit }
}

/** Why a trade won't go at all, as its button says (`CONTEXT.md`: Trade section). */
const WONT_GO: Record<TradeLimit, string> = {
  coins: 'no coins in hand',
  held: 'nothing of it to sell',
  room: 'no room',
  stock: 'none in stock',
  theirCoins: 'it has no coins to pay',
  theirRoom: 'it has no room for it',
  unwanted: 'it doesn’t want it',
  refused: 'it won’t trade with you',
}

/** What cut a trade down to fewer units than asked. */
const CUT_BY: Record<TradeLimit, string> = {
  coins: 'your coins run out',
  held: 'that’s all you have',
  room: 'no room for more',
  stock: 'that’s all it has',
  theirCoins: 'its coins run out',
  theirRoom: 'that’s all it has room for',
  unwanted: 'that’s all it wants',
  refused: 'it won’t trade with you',
}

/**
 * The text of a trade's button: the trade it makes ("Buy 4 iron for 36 coins"), with what cut it
 * down when it moves fewer units than asked ("…: your coins run out"), or, when it won't go, why
 * ("Can’t buy iron: no coins in hand"). `label` is the good's, lower case; `onCarriage` when the
 * trade is from a carriage, whose coins are not in hand.
 */
export function tradeText(
  side: TradeSide,
  label: string,
  quote: TradeQuote,
  onCarriage: boolean,
): string {
  const verb = side === 'buy' ? 'Buy' : 'Sell'
  if (quote.units > 0) {
    const made = `${verb} ${quote.units} ${label} for ${quote.coins} coins`
    return quote.limit ? `${made}: ${CUT_BY[quote.limit]}` : made
  }
  const cant = `Can’t ${verb.toLowerCase()} ${label}`
  if (!quote.limit) return cant
  const why =
    quote.limit === 'coins' && onCarriage ? 'no coins on the carriage' : WONT_GO[quote.limit]
  return `${cant}: ${why}`
}

/**
 * The text of a swap's button: the swap it makes ("Swap 7 wood for 5 stone, with 2 coins back"),
 * with what cut it down when it moves fewer units than asked, or, when it won't go, why ("Can’t
 * swap wood for stone: it doesn’t want wood"). The labels are the goods', lower case.
 */
export function swapText(giveLabel: string, wantLabel: string, quote: SwapQuote): string {
  if (quote.units > 0) {
    const back =
      quote.coins > 0 ? `, with ${quote.coins} ${quote.coins === 1 ? 'coin' : 'coins'} back` : ''
    const made = `Swap ${quote.gives} ${giveLabel} for ${quote.units} ${wantLabel}${back}`
    return quote.limit ? `${made}: ${CUT_BY[quote.limit]}` : made
  }
  const cant = `Can’t swap ${giveLabel} for ${wantLabel}`
  if (!quote.limit) return cant
  const why =
    quote.limit === 'held'
      ? `not enough ${giveLabel} to pay for it`
      : quote.limit === 'unwanted'
        ? `it doesn’t want ${giveLabel}`
        : WONT_GO[quote.limit]
  return `${cant}: ${why}`
}

/**
 * What a trader holds, under the Trader picker (`CONTEXT.md`: Trade section): the coins and the
 * picked good in their hands, or on `carriageId` when they trade from a carriage, and the room
 * left in kg and in units of the good. `label` is the good's, lower case.
 */
export function holderText(
  holder: TradeHolder,
  good: PricedGood,
  label: string,
  carriageId: string | undefined,
): string {
  const room = Math.max(0, holder.room)
  const kg = Math.round(room * 10) / 10
  const fit = Math.floor((room + 1e-9) / GOOD_WEIGHT[good])
  const coins = Math.floor(holder.stock.coins ?? 0)
  const held = Math.floor(holder.stock[good] ?? 0)
  const who = carriageId ? `Carriage ${carriageId} holds` : 'Carries'
  return `${who} ${coins} coins and ${held} ${label}; room for ${kg} kg more (${fit} ${label})`
}

/** One line of what the Player can buy or sell at a warehouse or storage. */
export interface TradeLine {
  good: PricedGood
  /** Units it would sell or take; missing when the Player can't see them, or it takes any. */
  units?: number
  /** Coins for each unit. */
  price: number
}

/**
 * A warehouse's or an NPC city's storage's prices from the Player's side (`CONTEXT.md`: Trade
 * section): what they **can buy** there and what they **can sell**.
 */
export interface TradeLists {
  canBuy: TradeLine[]
  canSell: TradeLine[]
  /** An NPC city takes nothing but what it lists in `canSell`. */
  takesOnlyListed: boolean
}

/**
 * What the Player can buy and sell at a warehouse or an NPC city's storage, at the prices the
 * server names. A Trade Org warehouse lists every good both ways: the units it holds for sale, and
 * any amount it takes. An NPC city lists in `canBuy` only its surplus that this storage holds, and
 * in `canSell` only what it is short of, as far as the coins in this storage go (`CONTEXT.md`:
 * Trading with an NPC city). Units are only worked out from what the Player sees inside the
 * building (`CONTEXT.md`: Seeing inside a storage); without that, only the price. A wandering trader
 * is like a warehouse, but where its load is seen, it lists to buy only what it carries.
 */
export function tradeLists(w: WarehouseView, seen: { buildings: Building[] }): TradeLists {
  if (w.kind !== 'storage') {
    return {
      canBuy: w.prices
        .map((p) => ({
          good: p.good,
          ...(p.stock !== undefined ? { units: p.stock } : {}),
          price: p.sell,
        }))
        .filter((l) => w.kind !== 'carriage' || l.units !== 0),
      canSell: w.prices.map((p) => ({ good: p.good, price: p.buy })),
      takesOnlyListed: false,
    }
  }
  const stock = seen.buildings.find((b) => b.id === w.id)?.stock
  const lines = w.prices as Shown<NpcCityPrice>[]
  const coins = stock?.coins ?? 0
  return {
    canBuy: lines
      .filter((p) => p.forSale > 0)
      .map((p) => ({
        good: p.good,
        ...(stock ? { units: Math.min(p.forSale, stock[p.good] ?? 0) } : {}),
        price: p.sell,
      }))
      .filter((l) => l.units !== 0),
    canSell: lines
      .filter((p) => p.wanted > 0)
      .map((p) => ({
        good: p.good,
        ...(stock
          ? { units: p.buy > 0 ? Math.min(p.wanted, Math.floor(coins / p.buy)) : p.wanted }
          : {}),
        price: p.buy,
      }))
      .filter((l) => l.units !== 0),
    takesOnlyListed: true,
  }
}

/** The goods that can be traded at all at a warehouse or storage, in the order of its prices. */
export function tradedGoods(w: WarehouseView, lists: TradeLists): PricedGood[] {
  const goods = new Set([...lists.canBuy, ...lists.canSell].map((l) => l.good))
  return w.prices.map((p) => p.good).filter((g) => goods.has(g))
}
