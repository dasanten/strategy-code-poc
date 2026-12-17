// What a tile's card is made of (`TileCard`, its lists and rows) and what the Player sees on the
// tile (`TileThings`), with the small words the card's lines share (part of `selection-view.ts`).

import { MAX_HEALTH, MAX_HUNGER } from '@csp/balance'
import type {
  BuildingKind,
  Building,
  City,
  KnownNode,
  Pile,
  Stock,
  SeenResident,
  SeenCaravan,
  SeenTrader,
  SeenCarriage,
  SeenVessel,
  SeenMachine,
  SeenPatch,
  LoadLevel,
  SeenHorse,
  Good,
  SeenBuilding,
  SeenCity,
  DrifterCard,
  ResearchCard,
  RealmLabel,
  VeinWord,
} from '@csp/shared-types'
import type { Relationship } from '../../ui/theme.js'
import { cityRelationship, rankedAs, type Viewer } from '../../map/tokens.js'
import { NODE_NAMES } from '../../map/palette.js'
import { type TileRegion } from '../../map/land.js'
import { type LastSeenBuilding } from '../../building/last-seen.js'
import { type OccupationView } from '../../city/city-view.js'

/** The relationship of a carriage's or a resident's owner (ADR 0008), seen from the viewer. */
export function realmRelationship(
  realmId: string | null,
  cityId: string | null,
  cities: Pick<City, 'id' | 'realmId' | 'tradeOrg'>[],
  viewer: Viewer,
): Relationship | undefined {
  if (realmId === viewer.realmId) return 'own'
  if (realmId !== null) return viewer.allies.has(realmId) ? 'alliance' : 'otherRealm'
  return themeRelationship(
    cityRelationship(
      cities.find((c) => c.id === cityId),
      viewer,
    ),
  )
}

/** The map's short relationship names to the theme's. */
function themeRelationship(tone: ReturnType<typeof cityRelationship>): Relationship | undefined {
  const rel = rankedAs(tone)
  if (!rel) return undefined
  return (
    {
      own: 'own',
      alliance: 'alliance',
      other: 'otherRealm',
      npc: 'npcCity',
      trade: 'tradeOrg',
    } as const
  )[rel]
}

/** Owner names for the card's lines. */
export const RELATIONSHIP_NAMES: Record<Relationship, string> = {
  own: 'Yours',
  alliance: 'Alliance',
  otherRealm: 'Another realm',
  npcCity: 'NPC city',
  tradeOrg: 'Trade Organization',
}

/** How heavily a carriage looks loaded, when the Player can't see its load (`loadLevel`). */
export const LOAD_LEVEL_NAMES: Record<LoadLevel, string> = {
  empty: 'empty',
  light: 'lightly loaded',
  half: 'half loaded',
  heavy: 'heavily loaded',
  full: 'fully loaded',
}

/** What the card's head shows: a name, the owner's colour, and a few lines about it. */
export interface TileCard {
  title: string
  rel?: Relationship
  /** What the card is named after, which picks its icon. */
  what: 'building' | 'carriage' | 'pile' | 'node' | 'residents' | 'horses' | 'tile'
  lines: string[]
  /** An own gate on the tile, to open or close. */
  gate?: Building
  /**
   * A resource node with nothing built on it: its workplace, and the north-west tile where that
   * fits (`nodeCorner`), if anywhere.
   */
  buildHere?: { kind: BuildingKind; at: { x: number; y: number } | undefined }
  /** A city the card links to in the city inspector: an own town hall's. */
  city?: { id: string; label: string }
  /**
   * Where the Player trades on the tile (`CONTEXT.md`: Trade section, Trader stop): a Trade Org
   * warehouse, an NPC city's storage whose prices they see or a wandering trader standing there,
   * opened in the city panel at that building or trader.
   */
  tradeHere?: { cityId: string; buildingId: string }
  /** A city of the Player's own whose town hall is in sight on the tile, which they may rename. */
  renameCity?: { id: string; name: string }
  /**
   * Who occupies the town hall on the tile and how long is left, while it is in sight
   * (`CONTEXT.md`: Occupying a town hall).
   */
  occupation?: OccupationView
  /**
   * The Player's own horses the card lists (loose on the tile, or in the stable), which they may
   * rename (`CONTEXT.md`: Renaming a horse).
   */
  renameHorses?: { id: string; name: string }[]
  /**
   * The siege machine on the tile (`CONTEXT.md`: Siege machine): whether it is the Player's own,
   * its crew there, and how many more it needs to be pushed.
   */
  machine?: {
    id: string
    name: string
    own: boolean
    crewIds: string[]
    short: number
    x: number
    y: number
    /** The wall or gate of another realm next to it, for a ram to strike (`CONTEXT.md`: Ram). */
    ramAt?: { id: string; name: string }
    /** A catapult, which throws Stone at a wall, gate or tower picked on the map (`CONTEXT.md`: Catapult). */
    throws?: boolean
  }
  /**
   * Residents in sight lying Down on the tile, of any realm, whom the resident picked last may
   * Feed (`CONTEXT.md`: Reviving).
   */
  downHere?: { id: string; name: string; x: number; y: number; down: true }[]
  /**
   * Horses on the tile that aren't full as far as the Player knows, of any realm, which the resident
   * picked last may Feed, most in need first (`CONTEXT.md`: Feeding a horse).
   */
  horsesToFeed?: { id: string; name: string; x: number; y: number; down?: true }[]
  /**
   * For a building the Player only remembers (`CONTEXT.md`: Last seen): when they last saw it,
   * and what they saw of it then (what it held, a site's materials, as lists), shown apart from
   * the lines and lists about what is there now.
   */
  lastSeen?: { when: string; lines: string[]; lists: CardList[]; sites?: SiteView[] }
  /** The carriage on the tile, as rows and meters (`CONTEXT.md`: Goods on cards). */
  carriage?: CarriageView
  /**
   * The carriage on the tile with a horse hitched, and the Player's residents on it who may
   * unhitch the horse (`unhitchProblem`), when there are any (`CONTEXT.md`: Hitched horse).
   */
  unhitch?: { carriageId: string; residents: { id: string; name: string }[] }
  /**
   * The Player's boat on the tile, their residents beside it who may board it, each with why they
   * can't now, if so, and its passengers of theirs, who may get off (`CONTEXT.md`: Beside a
   * vessel).
   */
  boat?: {
    vesselId: string
    /** "Boat" or "Ship", for its Board action. */
    name?: string
    board: { id: string; name: string; problem: string | undefined }[]
    getOff: { id: string; name: string }[]
  }
  /**
   * Another organization's carriage on the tile and the Player's residents on it, who may drive it
   * off, each with why they can't now, if so (`CONTEXT.md`: Stealing a carriage or horse).
   */
  driveOff?: {
    carriageId: string
    residents: { id: string; name: string; problem: string | undefined }[]
  }
  /**
   * The realm's carriage on the tile with no horse of the realm's to pull it, another organization's
   * free horse to steal for it, and who may drive off with it, as `driveOff`.
   */
  hitchOff?: {
    carriageId: string
    horseId: string
    residents: { id: string; name: string; problem: string | undefined }[]
  }
  /**
   * Another organization's free horse on the tile and the Player's residents on it, who may mount
   * it, each with why they can't now, if so (`CONTEXT.md`: Stealing a carriage or horse).
   */
  /**
   * A worn building, wall, gate or road on the tile, in sight, which the resident picked last may
   * repair, or a ruin rebuild (`CONTEXT.md`: Repairing, Ruin): they walk there, fetching what the
   * repair lacks.
   */
  repair?: { buildingId: string; name: string; rebuild?: true }
  /**
   * The Player's Leader stands at this workplace or site (`CONTEXT.md`: Rallying the crew): Rally
   * the crew, greyed with why when it can't be given, or Stop while they rally it.
   */
  rally?: { leaderId: string; rallying: boolean; problem?: string }
  /**
   * A workplace or its site on the tile (`CONTEXT.md`: Work here): the resident picked last walks
   * there and works it, as from the realm order's who-list, where Send here only walks them. A
   * smithy's work is picked on each one's card instead.
   */
  workHere?: { buildingId: string; name: string; smithy?: true }
  stealHorse?: {
    horseId: string
    residents: { id: string; name: string; problem: string | undefined }[]
  }
  /**
   * The construction sites on the tile, the building's own and a carriage's on a stable, as a work
   * meter and a row per material (`CONTEXT.md`: Goods on cards).
   */
  sites?: SiteView[]
  /**
   * Each Down resident on the tile who carries anything, with what they carry, and the Player's
   * residents on the tile who may take it, as from a pile (`CONTEXT.md`: Down).
   */
  downGoods?: { residentId: string; name: string; goods: Stock; takers: SeenResident[] }[]
  /**
   * Who and what the tile holds, under the card's lines: the horses in a stable or on the tile and
   * a workplace's crew as rows; the goods in a storage and a pile as goods grids.
   */
  lists?: CardList[]
  /**
   * How long the Food in a stable lasts the horses standing in it, a meter full at the days of Food
   * the Feed the stable task keeps there (`CONTEXT.md`: Feeding the stable).
   */
  stableFood?: { units: number; share: number; lasts: string }
}

/** Someone the card names, a link that picks them when they are the Player's to command. */
export interface NamedResident {
  id: string
  name: string
  pick: boolean
}

/**
 * A carriage on the tile card (`CONTEXT.md`: Goods on cards): its load against what it holds, its
 * horse with hunger, its driver and passengers, and its haul route. Only what the Player may see
 * (`CONTEXT.md`: Seeing inside a storage, Seeing how someone fares).
 */
export interface CarriageView {
  /** Its section's head: "Carriage (yours)". */
  title: string
  /**
   * How full it is: "40 / 60 kg" with the share for a meter when the Player sees inside, else
   * only how heavily it is loaded ("half loaded"), with no meter.
   */
  load: { text: string; share?: number }
  /** What it holds, for the goods grid, when the Player sees inside. */
  goods?: Stock
  /** Its horse as a row of its own, with health and hunger where the Player knows them. */
  horse?: CardList
  /** Said instead of a horse row: "No horse hitched", or "Horse hitched" with it out of sight. */
  noHorse?: string
  driver?: NamedResident
  /** A boat's rower, at its oars, no passenger (`CONTEXT.md`: Rowing). */
  rower?: NamedResident
  /**
   * A ship's crew in sight, no passengers, and whether it can sail: "can sail", or "needs 2 more
   * crew to sail" (`CONTEXT.md`: Crew).
   */
  crew?: { residents: NamedResident[]; sail: string }
  /** Its passengers in sight, and what they weigh of what it holds: "160 kg of it people". */
  passengers?: { residents: NamedResident[]; weight: string }
  /**
   * The haul route its driver drives, when that driver is the Player's (`CONTEXT.md`: Haul route,
   * Estimates): "Eastmere storage → Eastmere mine", and the leg it is on or what it does at a
   * stop: "Leg 1 of 2 · about 3 min (half a game day)", "Loading at Eastmere storage".
   */
  route?: { stops: string; leg: string }
}

/**
 * A construction site on the tile card (`CONTEXT.md`: Goods on cards, Construction site): its work
 * done as a meter with how long is left, and what it has against what it needs, per good.
 */
export interface SiteView {
  /** Its section's head, where the card is named after something else: "Carriage site". */
  title?: string
  /**
   * The work done: "40%", the share for its meter, and about how long is left at the pace of
   * those building it now (`workLeft`); no estimate for a site only remembered.
   */
  work: { text: string; share: number; left?: string }
  /** Who in sight builds it now, by name; none while nobody does or it is only remembered. */
  builders?: string[]
  /** Each material it takes, in the usual order: what was delivered against what it needs. */
  materials: { good: Good; have: number; need: number }[]
}

/** A list of rows on the tile card (`TileCard.lists`), its head with a count on the right. */
export interface CardList {
  title: string
  /** On the right of the title: "2 · 1 hungry", "7 / 10". */
  count: string
  /** What shows with no rows (or no goods). */
  empty?: string
  /** The meters each row has, by name, as the resident card shows them: Health, Hunger. */
  meters: readonly string[]
  rows: CardRow[]
  /** An inventory, shown as the goods grid in place of rows (`CONTEXT.md`: Goods on cards). */
  goods?: Stock
  /** Under it, a line saying what some of it is: a workplace's pile's crew Food (`pileNote`). */
  note?: string
}

/** One row of a `CardList`: a horse, one of a workplace's crew, or how much is made there. */
export interface CardRow {
  id: string
  name: string
  /** Under the name: a horse's stats and age, what one of a crew is doing and whose they are. */
  detail?: string
  /** On the right, with the good's icon: how much of it (`CONTEXT.md`: Workplace amounts). */
  amount?: { good: Good; text: string }
  /**
   * Each of the list's meters filled to this share, undefined where the Player doesn't know how
   * they fare (`CONTEXT.md`: Seeing how someone fares).
   */
  shares?: number[]
  /**
   * What a click on the row opens: the card of one of the Player's residents, or one of their
   * horses in the Horses tab.
   */
  opens?: 'resident' | 'horse'
}

/** The meters a horse's or a resident's row has, as the Horses tab and the resident card. */
export const FARES_METERS = ['Health', 'Hunger'] as const

/** The meters' shares for someone whose health and hunger the Player knows. */
export const faresShares = (x: { health?: number; hunger?: number }) =>
  x.health === undefined || x.hunger === undefined
    ? undefined
    : [x.health / MAX_HEALTH, x.hunger / MAX_HUNGER]

/** What the Player sees on a tile, for the tile card. */
export interface TileThings {
  x: number
  y: number
  buildings: SeenBuilding[]
  carriages: SeenCarriage[]
  /** Boats on the water in sight (`CONTEXT.md`: Vessel). */
  vessels?: SeenVessel[]
  /** Siege machines in sight (`CONTEXT.md`: Siege machine). */
  machines?: SeenMachine[]
  horses: SeenHorse[]
  piles: Pile[]
  node: KnownNode | undefined
  /** The known resource node on a tile, to find the one under a workplace's footprint. */
  nodeAt?: (x: number, y: number) => KnownNode | undefined
  /** The tile's explored terrain (`Terrain`), undefined while unknown. */
  terrain?: number
  /** The region the tile lies in, where the Player explored it (`CONTEXT.md`: Region). */
  region?: TileRegion
  /** The tile's patch, in sight and not full (`CONTEXT.md`: Patch). */
  patch?: SeenPatch
  /** Residents in sight on the tile that are not the Player's to command. */
  strangers: SeenResident[]
  /** Everyone in sight, for who works where and who lives in a city. */
  residents?: SeenResident[]
  cities: (Pick<
    SeenCity,
    'id' | 'name' | 'realmId' | 'tradeOrg' | 'trade' | 'refuses' | 'horses' | 'horsesToSell'
  > &
    Partial<Pick<SeenCity, 'occupation'>>)[]
  /** The realms the Player knows by name, for who occupies a town hall. */
  realms?: RealmLabel[]
  /** The Player's own realm's name, for who works a workplace (`workedByLine`); null while it has none. */
  realmName?: string | null
  viewer: Viewer
  /** The Player's Leader and Zeal, for rallying the crew at a building (`CONTEXT.md`: Rallying the crew). */
  rally?: { leaderId: string; zeal: number }
  tick?: number
  /**
   * About how many ticks a trip on foot takes from a building to the realm's nearest storage
   * (`tripHomeLines`); undefined while the realm has no storage.
   */
  tripHome?: (b: Building) => number | undefined
  /** Residents in sight working each building, by building id. */
  workers: (b: Building) => number
  /**
   * How the veins of the workplaces the realm or an ally works stand, by building id
   * (`CONTEXT.md`: Running dry); the server sends no others.
   */
  veins?: Readonly<Record<string, VeinWord>>
  /** Whether drifters come to the city the Leader lives in, for its town hall (`CONTEXT.md`: Drifters on the city card). */
  drifters?: DrifterCard | null
  /** The realm's research, for its Academies' cards (`docs/context/research.md`: Academy). */
  research?: ResearchCard
  /**
   * About how many ticks until one of the Player's residents arrives where they drive
   * (`arrivalTicks`), for a haul route's leg.
   */
  arrivesIn?: (r: SeenResident) => number | undefined
  /** The armies the Player knows, by name, for a haul route to one (`CONTEXT.md`: Supply line). */
  armies?: readonly { id: string; name: string }[]
  /** The caravans the Player sees, whose crew keep their carriages from being driven off. */
  caravans?: readonly Pick<SeenCaravan, 'carriageId' | 'driverId' | 'escortIds'>[]
  /** The wandering traders the Player sees, likewise. */
  traders?: readonly (Pick<SeenTrader, 'carriageId' | 'driverId' | 'escortIds' | 'id'> &
    Partial<Pick<SeenTrader, 'standing'>>)[]
  /** The map's size, for how near a caravan's crew are to its carriage. */
  mapSize?: number
  /** The alliance army's carriages the Player commands (`commandedCarriages`). */
  commandedCarriages?: ReadonlySet<string>
  /** The buildings the Player remembers out of sight, and the tick now (`CONTEXT.md`: Last seen). */
  lastSeen?: { buildings: LastSeenBuilding[]; tick: number }
  /** Where the node's workplace fits on what the Player knows (`nodeCorner`), if anywhere. */
  nodeFit?: { x: number; y: number }
}

/** A node's kind in words: "forest", "iron ore". */
export const nodeKindName = (node: KnownNode) =>
  NODE_NAMES[node.kind].replace(/ node$/, '').toLowerCase()

/** "a mine", "an iron ore node". */
export const aOrAn = (words: string) => `${/^[aeiou]/.test(words) ? 'an' : 'a'} ${words}`

export const capital = (words: string) => `${words[0]!.toUpperCase()}${words.slice(1)}`

/** A value in a stat or skill to a tenth, rounded down so nobody shows at a ceiling too soon. */
export const tenths = (n: number) => `${Math.floor(n * 10 + 1e-9) / 10}`
