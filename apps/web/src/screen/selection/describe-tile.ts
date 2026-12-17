// The card for a tile (`describeTile`), named after the most important thing on it (part of
// `selection-view.ts`).

import { offerTerms, setAsideLine } from '../../trade/offers-view.js'
import { NO_TRADE_IN_THE_INNER_RING } from '../../trade/warehouse.js'
import { zealLasts } from '../../realm/zeal.js'
import { HOUSING_ROOM } from '../../world/narrowed.js'
import { SHARES_A_TILE, MAX_WORKERS, isStone, isSiegeSite } from '../../building/building.js'
import { NODE_GOOD, NODE_WORKPLACE } from '@csp/shared-types'
import { unhitchProblem, repairable } from '@csp/lang-wasm'
import { isDown } from '../../world/world.js'
import { MAP_SIZE, STABLE_CAPACITY } from '@csp/balance'
import { carriagePulledBy } from '../../transport/carriages.js'
import { riderOf } from '../../transport/horse-rules.js'
import { horsesInNeed } from '../../transport/reviving.js'
import { isOutpostStorage } from '../../city/city.js'
import type { Building, Stock, SeenHorse, SeenBuilding } from '@csp/shared-types'
import { covers, FOOTPRINT } from '../../building/footprint.js'
import { conditionLine } from '../../building/decay.js'
import { BUILDING_NAMES } from '../../map/palette.js'
import { regionLine } from '../../map/land.js'
import { lastSeenText } from '../../building/last-seen.js'
import { describeOccupation } from '../../city/city-view.js'
import { goodsIn } from '../../ui/goods-grid.js'
import { academyLines } from '../../research/research-view.js'
import { besideVessel } from '../../transport/vessels.js'
import {
  boardVesselProblems,
  driveOffProblems,
  hitchOffProblems,
  horseToSteal,
  mountOffProblems,
} from '../../world/world-rules.js'
import { strangersCarriage } from './resident-orders.js'
import {
  type CardList,
  type CarriageView,
  RELATIONSHIP_NAMES,
  type SiteView,
  type TileCard,
  type TileThings,
  aOrAn,
  capital,
  nodeKindName,
  realmRelationship,
} from './tile-card.js'
import {
  crewList,
  daysToFoals,
  goodsList,
  horseLists,
  onTheWayList,
  pausedBreedingLines,
  richnessOf,
  richnessYield,
  stableFoodMeter,
  trainingLines,
  unbuiltNodeLines,
} from './tile-lists.js'
import {
  MACHINE_CREW,
  MACHINE_NAMES,
  VESSEL_NAMES,
  describeCarriage,
  describeMachine,
  describeSite,
  describeVessel,
  gatherLine,
  groundName,
  roadSiteLine,
  terrainLine,
} from './vehicles-and-sites.js'
import {
  amountsList,
  drifterLine,
  gearText,
  horseTradeLine,
  housingLine,
  makesLine,
  pileNote,
  rallyAt,
  rebuildOf,
  strangersLines,
  teardownLine,
  townHallLines,
  tradesHere,
  tripHomeLines,
  veinLine,
  workedByLine,
} from './building-lines.js'

/**
 * The card for a tile: named after the most important thing on it (a building or site, then a
 * carriage, goods on the ground, a resource node, strangers), with a line for everything there.
 * Where no building is in sight but the Player remembers one, the card is named after that, says
 * when they last saw it and what they saw then, and offers nothing to do with it.
 */
export function describeTile(t: TileThings, goodLabels: Record<string, string>): TileCard {
  const here = <T extends { x: number; y: number }>(xs: T[]) =>
    xs.filter((v) => v.x === t.x && v.y === t.y)
  // A building shows on every tile of its footprint, with its one pile (`CONTEXT.md`: At a building).
  const live = t.buildings.find((b) => !SHARES_A_TILE.includes(b.kind) && covers(b, t.x, t.y))
  const remembered = live
    ? undefined
    : t.lastSeen?.buildings.find((b) => !SHARES_A_TILE.includes(b.kind) && covers(b, t.x, t.y))
  const building = live ?? remembered
  const road = here(t.buildings).find((b) => b.kind === 'road')
  const carriageSite = here(t.buildings).find((b) => b.kind === 'carriage')
  const carriage = here(t.carriages)[0]
  const boatSite = here(t.buildings).find((b) => b.kind === 'boat')
  const shipSite = here(t.buildings).find((b) => b.kind === 'ship')
  const vessel = here(t.vessels ?? [])[0]
  const pileTile = live ?? t
  const pile = t.piles.find((p) => p.x === pileTile.x && p.y === pileTile.y)
  const cityOf = (b: Building) => t.cities.find((c) => c.id === b.cityId)
  // Every horse in the stable on the tile, hitched or not, as it is bred and fills up
  // (`breedProblem`); elsewhere the horses on the tile not pulling a carriage.
  const hitched = new Set(t.carriages.map((k) => k.horseId))
  // Who is in or at a building only remembered is not known.
  const stable = live?.kind === 'stable' && !live.site ? live : undefined
  const horsesHere = t.horses.filter((h) =>
    stable ? covers(stable, h.x, h.y) : !hitched.has(h.id) && h.x === t.x && h.y === t.y,
  )
  const horseRel = (h: SeenHorse) => realmRelationship(h.realmId, h.cityId, t.cities, t.viewer)
  const renameHorses = horsesHere
    .filter((h) => h.realmId !== null && h.realmId === t.viewer.realmId)
    .map(({ id, name }) => ({ id, name }))
  const lines: string[] = []
  const lists: CardList[] = []
  const sites: SiteView[] = []
  let stableFood: TileCard['stableFood']
  let card: Omit<TileCard, 'lines'> | undefined
  let buildHere: TileCard['buildHere']
  let unhitch: TileCard['unhitch']
  let boat: TileCard['boat']
  let driveOff: TileCard['driveOff']
  let hitchOff: TileCard['hitchOff']
  let stealHorse: TileCard['stealHorse']
  let repair: TileCard['repair']
  let carriageView: CarriageView | undefined
  if (building) {
    const city = cityOf(building)
    // An outpost storage goes by its own realm (`CONTEXT.md`: Outpost storage).
    const rel = realmRelationship(building.realmId ?? null, building.cityId, t.cities, t.viewer)
    const name = BUILDING_NAMES[building.kind]
    const outpost = isOutpostStorage(building) ? `Outpost ${name.toLowerCase()}` : name
    card = {
      title: building.site ? `${name} site` : city ? `${city.name} ${name.toLowerCase()}` : outpost,
      rel,
      what: 'building',
      gate:
        building === live && building.kind === 'gate' && !building.site && rel === 'own'
          ? building
          : undefined,
    }
    // A workplace has no owner: its card says who works it instead (`CONTEXT.md`: Holding a
    // workplace).
    const workplace =
      !rel &&
      !building.site &&
      (MAX_WORKERS[building.kind] !== undefined || building.kind === 'academy')
    lines.push(
      rel ? RELATIONSHIP_NAMES[rel] : workplace && live ? workedByLine(live, t) : 'Nobody’s',
    )
    // A workplace or site out of the realm's cities says how far home is (`CONTEXT.md`: Storage).
    if (live && (workplace || building.site) && rel !== 'own' && building.kind !== 'storage')
      lines.push(...tripHomeLines(t.tripHome?.(live)))
    if (building.site) sites.push(describeSite(building, live ? t : undefined))
    else {
      const max = MAX_WORKERS[building.kind]
      if (max !== undefined && live) lists.push(crewList(live, max, t, goodLabels))
      const amounts = live && amountsList(live, t, goodLabels)
      if (amounts) lists.push(amounts)
      // A house's room (`CONTEXT.md`: House), and how its city is housed where the Player may know.
      const room = HOUSING_ROOM[building.kind]
      if (room !== undefined) {
        const housed = live && city && (rel === 'own' || rel === 'alliance')
        lines.push(
          `Room for ${room} residents${housed ? ` · ${city.name}: ${housingLine(city.id, t)}` : ''}`,
        )
      }
      if (stable) {
        if (horsesHere.length === 0) lines.push('No horses in it')
        lists.push(...horseLists(horsesHere, horseRel, t.tick))
        lines.push(`Room for ${Math.max(0, STABLE_CAPACITY - horsesHere.length)} more horses`)
      }
      const makes = live && makesLine(live, t, goodLabels, amounts !== undefined)
      if (makes) lines.push(makes)
      const vein = t.veins?.[building.id]
      if (vein) lines.push(veinLine(vein))
      // A finished training ground teaches what its teacher set, and nothing while nobody
      // teaches there (`CONTEXT.md`: Training ground, Teacher).
      if (building.kind === 'trainingGround') lines.push(...trainingLines(building, t))
      // An Academy the realm's scholars hold: its topic, scholars, progress and what it lacks
      // (`docs/context/research.md`: Academy).
      if (building.kind === 'academy')
        lines.push(...academyLines(t.research, building.id, goodLabels))
      // What is inside a building as the goods grid, a stable's Food as a meter.
      if (building.stock && stable) {
        stableFood = stableFoodMeter(building.stock.food ?? 0, horsesHere)
        const rest: Stock = { ...building.stock, food: 0 }
        if (goodsIn(rest).length > 0) lists.push(goodsList('Goods', rest, ''))
      } else if (building.stock) lists.push(goodsList('Goods', building.stock, 'Nothing in it'))
      const coming = live?.stock && onTheWayList(live, t, goodLabels)
      if (coming) lists.push(coming)
      for (const foal of stable ? daysToFoals(stable, t.residents ?? []) : [])
        lines.push(`Breeding: a foal in about ${foal} game ${foal === 1 ? 'day' : 'days'}`)
      if (stable) lines.push(...pausedBreedingLines(stable, t.residents ?? [], t.horses, t.tick))
      // What a wall, gate or tower, or its site, is of (`CONTEXT.md`: Wood or stone, Tower).
      if (building.kind === 'wall' || building.kind === 'gate' || building.kind === 'tower')
        lines.push(isStone(building.kind, building.material) ? 'Of stone' : 'Of wood')
      if (building.kind === 'gate') lines.push(building.closed ? 'Closed' : 'Open')
      if (building.kind === 'townHall' && live && city)
        card.occupation = describeOccupation(city, t.tick ?? 0, t.viewer.realmId, t.realms ?? [])
      if (building.kind === 'townHall' && (rel === 'own' || rel === 'alliance') && city) {
        if (live) lines.push(...townHallLines(city.id, t))
        // Whether drifters come, on the Leader's city only, which only its Player is told.
        if (rel === 'own' && t.drifters?.cityId === city.id)
          lines.push(drifterLine(t.drifters.line, t.tick ?? 0))
        if (rel === 'own')
          card.city = { id: city.id, label: `Open ${city.name} in the city inspector` }
        // Renaming a city (`CONTEXT.md`): from its town hall's card, while it is the Player's.
        if (rel === 'own' && live) card.renameCity = { id: city.id, name: city.name }
      }
      if (live?.innerRing) lines.push(NO_TRADE_IN_THE_INNER_RING)
      if (live && city && tradesHere(live, city)) {
        lines.push(live.kind === 'stable' ? horseTradeLine(live, city) : 'Buys and sells here')
        card.tradeHere = { cityId: city.id, buildingId: live.id }
      }
      // Offers (`CONTEXT.md`: Offer) stand at a Player's storage: anyone in sight sees them, and its
      // own Player posts them from the trade section Trade here opens.
      const offers = live?.kind === 'storage' ? (live.offers ?? []) : []
      if (live && city && live.kind === 'storage' && (offers.length > 0 || rel === 'own')) {
        if (offers.length > 0) lines.push(offers.map((o) => offerTerms(o, goodLabels)).join(' · '))
        if (rel === 'own' && live.stock) {
          const aside = setAsideLine(live, goodLabels)
          if (aside) lines.push(aside)
        }
        card.tradeHere ??= { cityId: city.id, buildingId: live.id }
      }
    }
    if (building.teardown) lines.push(teardownLine(building))
    const condition = conditionLine(building)
    if (condition) lines.push(condition)
    if (live && repairable(live))
      repair = { buildingId: live.id, name: name.toLowerCase(), ...rebuildOf(live) }
    // A workplace or a site of one, of nobody's or of the Player's own city: the resident picked
    // last can be sent to work it, as the realm order's who-list sends them (`CONTEXT.md`: Work
    // here).
    if (
      live &&
      live.kind !== 'road' &&
      MAX_WORKERS[live.kind] !== undefined &&
      (!live.cityId || cityOf(live)?.realmId === t.viewer.realmId)
    )
      card.workHere = {
        buildingId: live.id,
        name: name.toLowerCase(),
        ...(live.kind === 'smithy' ? { smithy: true as const } : {}),
      }
    const rallyHere = live && rallyAt(live, t)
    if (rallyHere) {
      card.rally = rallyHere
      if (rallyHere.rallying)
        lines.push(`The crew is rallied · Zeal lasts ${zealLasts(t.rally!.zeal)}`)
    }
    if (remembered && t.lastSeen) {
      card.lastSeen = {
        when: lastSeenText(remembered.seenAt, t.lastSeen.tick),
        lines: lines.splice(0),
        lists: lists.splice(0),
        ...(sites.length > 0 ? { sites: sites.splice(0) } : {}),
      }
    }
  }
  if (carriageSite?.site) {
    // A carriage site has no owner (`CONTEXT.md`: Construction site), even on a stable.
    // On a stable's card under a head of its own.
    const head = card ? { title: 'Carriage site' } : {}
    card ??= { title: 'Carriage site', what: 'building' }
    sites.push({ ...head, ...describeSite(carriageSite, t) })
    if (carriageSite.teardown) lines.push(teardownLine(carriageSite))
  }
  const ramSite = here(t.buildings).find((b) => isSiegeSite(b.kind))
  if (ramSite?.site) {
    // A siege machine's site in the field (`CONTEXT.md`: Siege machine), worked like a carriage
    // site.
    const title = `${BUILDING_NAMES[ramSite.kind]} site`
    const head = card ? { title } : {}
    card ??= { title, what: 'building' }
    sites.push({ ...head, ...describeSite(ramSite, t) })
    if (ramSite.teardown) lines.push(teardownLine(ramSite))
  }
  if (boatSite?.site) {
    // A boat site has no owner either; on its haven's card under a head of its own
    // (`CONTEXT.md`: Building a boat).
    const head = card ? { title: 'Boat site' } : {}
    card ??= { title: 'Boat site', what: 'building' }
    sites.push({ ...head, ...describeSite(boatSite, t) })
    if (boatSite.teardown) lines.push(teardownLine(boatSite))
  }
  if (shipSite?.site) {
    // A ship site likewise (`CONTEXT.md`: Building a ship).
    const head = card ? { title: 'Ship site' } : {}
    card ??= { title: 'Ship site', what: 'building' }
    sites.push({ ...head, ...describeSite(shipSite, t) })
    if (shipSite.teardown) lines.push(teardownLine(shipSite))
  }
  if (vessel) {
    // A boat or ship on the water, on a card of its own (`CONTEXT.md`: Vessel): its owner first.
    const rel = realmRelationship(vessel.realmId, null, t.cities, t.viewer)
    card ??= { title: VESSEL_NAMES[vessel.kind], rel, what: 'carriage' }
    lines.push(rel ? RELATIONSHIP_NAMES[rel] : 'Nobody’s')
    carriageView = describeVessel(vessel, rel, t)
    // The Player's residents beside it board it, a ship's from the haven it is docked at, and its
    // passengers of theirs get off (`CONTEXT.md`: Beside a vessel, Docked).
    const mine = (t.residents ?? []).filter(
      (r) => !t.strangers.some((s) => s.id === r.id) && !isDown(r),
    )
    const viewerRealm = t.viewer.realmId
    if (viewerRealm && vessel.realmId === viewerRealm) {
      const beside = mine.filter(
        (r) =>
          r.aboard === undefined && besideVessel(vessel, r, t.mapSize ?? MAP_SIZE, t.buildings),
      )
      const problems = boardVesselProblems(
        beside.map((r) => r.id),
        vessel.id,
      )
      const board = beside.map((r, i) => ({ id: r.id, name: r.name, problem: problems[i] }))
      const getOff = mine
        .filter((r) => r.aboard === vessel.id)
        .map(({ id, name }) => ({ id, name }))
      const name = VESSEL_NAMES[vessel.kind]
      if (board.length > 0 || getOff.length > 0) boat = { vesselId: vessel.id, name, board, getOff }
    }
  }
  const machine = here(t.machines ?? [])[0]
  let machineCard: TileCard['machine']
  if (machine) {
    // A siege machine in the field, on a card of its own (`CONTEXT.md`: Siege machine): its owner
    // first, then its crew against what it needs to be pushed and how battered it is.
    const rel = realmRelationship(machine.realmId, null, t.cities, t.viewer)
    const name = MACHINE_NAMES[machine.kind]
    card ??= { title: capital(name), rel, what: 'carriage' }
    lines.push(...describeMachine(machine, rel))
    // Its crew, inside it as passengers in a cart are: picked from here (`CONTEXT.md`: Siege
    // machine).
    const crewRows = machine.crewIds.flatMap((id) => {
      const r = (t.residents ?? []).find((x) => x.id === id)
      return r ? [{ id: r.id, name: r.name }] : []
    })
    if (crewRows.length > 0) {
      lists.push({ title: 'Crew', count: `${crewRows.length}`, meters: [], rows: crewRows })
    }
    const own = !!t.viewer.realmId && machine.realmId === t.viewer.realmId
    const short = Math.max(0, MACHINE_CREW[machine.kind] - machine.crewIds.length)
    const { x, y } = machine
    // A gate first, else a wall, of another realm's city or of nobody's, next to it.
    const ownRealm = (b: SeenBuilding) =>
      t.cities.find((c) => c.id === b.cityId)?.realmId === t.viewer.realmId
    const ramAt =
      machine.kind === 'ram'
        ? t.buildings
            .filter(
              (b) =>
                (b.kind === 'gate' || b.kind === 'wall' || b.kind === 'tower') &&
                !b.site &&
                // Next to any tile of it: a tower is two tiles a side (`CONTEXT.md`: Tower).
                x >= b.x - 1 &&
                x <= b.x + (FOOTPRINT[b.kind] ?? 1) &&
                y >= b.y - 1 &&
                y <= b.y + (FOOTPRINT[b.kind] ?? 1) &&
                !ownRealm(b),
            )
            .sort((a, b) => Number(b.kind === 'gate') - Number(a.kind === 'gate'))[0]
        : undefined
    machineCard = {
      id: machine.id,
      name,
      own,
      crewIds: machine.crewIds,
      short,
      x,
      y,
      ...(ramAt ? { ramAt: { id: ramAt.id, name: ramAt.kind } } : {}),
      ...(machine.kind === 'catapult' ? { throws: true } : {}),
    }
  }
  if (carriage) {
    const rel = realmRelationship(carriage.realmId, carriage.cityId, t.cities, t.viewer)
    // On a card of its own, its owner is the card's first line, as a building's.
    if (!card) {
      card = { title: 'Carriage', rel, what: 'carriage' }
      lines.push(rel ? RELATIONSHIP_NAMES[rel] : 'Nobody’s')
    }
    carriageView = describeCarriage(carriage, rel, t)
    const own = (t.residents ?? []).filter(
      (r) => !t.strangers.some((s) => s.id === r.id) && !unhitchProblem(r, carriage, t.tick ?? 0),
    )
    if (own.length > 0) {
      unhitch = { carriageId: carriage.id, residents: own.map(({ id, name }) => ({ id, name })) }
    }
  }
  const stealable = here(t.carriages).find((k) =>
    strangersCarriage(k, t.viewer.realmId, t.commandedCarriages),
  )
  const realmId = t.viewer.realmId
  const thieves = here(t.residents ?? []).filter(
    (r) => !t.strangers.some((s) => s.id === r.id) && !isDown(r),
  )
  if (realmId && thieves.length > 0) {
    const seen = { residents: t.residents ?? [], carriages: t.carriages }
    const ids = thieves.map((r) => r.id)
    /** Each of them with why they can't, the checks asked of them all in one call. */
    const each = (problems: (string | undefined)[]) =>
      thieves.map((r, i) => ({ id: r.id, name: r.name, problem: problems[i] }))
    if (stealable) {
      driveOff = {
        carriageId: stealable.id,
        residents: each(driveOffProblems(ids, stealable.id, realmId)),
      }
    }
    const own = here(t.carriages).find((k) => k.realmId === realmId && !k.horseId)
    const hitched = own && horseToSteal(thieves[0]!.id, own.id, realmId)
    if (own && hitched) {
      hitchOff = {
        carriageId: own.id,
        horseId: hitched,
        residents: each(hitchOffProblems(ids, own.id, realmId, hitched)),
      }
    }
    // Only what's free: a hitched horse shows as its carriage, a ridden one as its rider.
    const loose = here(t.horses).filter(
      (h) => h.realmId !== realmId && !carriagePulledBy(seen, h) && !riderOf(seen, h),
    )
    const horse = loose.find((h) => !isDown(h)) ?? loose[0]
    if (horse) {
      stealHorse = {
        horseId: horse.id,
        residents: each(mountOffProblems(ids, horse.id, realmId)),
      }
    }
  }
  if (pile) {
    card ??= { title: 'Goods on the ground', what: 'pile' }
    // At a building it is the building's pile (`CONTEXT.md`: A building's pile).
    const list = goodsList(building ? 'Pile' : 'On the ground', pile.goods, 'Nothing')
    const note = pileNote(building, pile.goods, t)
    lists.push(note ? { ...list, note } : list)
  }
  if (t.node) {
    const kindName = nodeKindName(t.node)
    card ??= { title: `${capital(kindName)} node`, what: 'node' }
    // Only a node's workplace covers a node: one on it, or its site, has built it over.
    if (building) {
      const good = NODE_GOOD[t.node.kind]
      lines.push(
        `On ${aOrAn(`${richnessOf(t.node)} ${kindName}`)} node · ${richnessYield(t.node, goodLabels[good]!)}`,
      )
    } else {
      lines.push(...unbuiltNodeLines(t.node, t.nodeFit, goodLabels))
      buildHere = { kind: NODE_WORKPLACE[t.node.kind], at: t.nodeFit }
    }
  }
  if (t.strangers.length > 0) {
    const r = t.strangers[0]!
    const rel = realmRelationship(r.owner, r.cityId, t.cities, t.viewer)
    card ??= {
      title: t.strangers.length === 1 ? r.name : `${t.strangers.length} residents`,
      rel,
      what: 'residents',
    }
    if (t.strangers.length === 1) {
      const gear = gearText(r, goodLabels)
      // One of no realm and no city is a drifter (`CONTEXT.md`: Drifter).
      const whose = rel
        ? RELATIONSHIP_NAMES[rel]
        : r.owner === null && r.cityId === null
          ? 'Drifter'
          : ''
      lines.push(
        `${r.name}${whose ? ` · ${whose}` : ''}${isDown(r) ? ' · Down' : ''}${gear ? ` · ${gear}` : ''}`,
      )
    } else lines.push(...strangersLines(t.strangers))
  }
  // Anyone Down here, own or not, for the Feed row (`CONTEXT.md`: Reviving).
  const downHere = here(t.residents ?? t.strangers)
    .filter((r) => isDown(r))
    .map((r) => ({ id: r.id, name: r.name, x: r.x, y: r.y, down: true as const }))
  const horsesToFeed = horsesInNeed(horsesHere).map((h) => ({
    id: h.id,
    name: h.name,
    x: h.x,
    y: h.y,
    ...(isDown(h) ? { down: true as const } : {}),
  }))
  if (!stable && horsesHere.length > 0) {
    card ??= {
      title: horsesHere.length === 1 ? 'Horse' : `${horsesHere.length} horses`,
      rel: horseRel(horsesHere[0]!),
      what: 'horses',
    }
    lists.push(...horseLists(horsesHere, horseRel, t.tick))
  }
  const terrain = terrainLine(t.terrain, road)
  if (road) {
    lines.push(road.site ? roadSiteLine(road, t.terrain) : terrain!)
    if (road.teardown) lines.push(teardownLine(road))
    const condition = conditionLine(road)
    if (condition) lines.push(condition)
    // The building's repair first; a worn road under it waits for the next.
    if (!repair && repairable(road))
      repair = { buildingId: road.id, name: 'road', ...rebuildOf(road) }
  }
  if (terrain && !(road && !road.site)) lines.push(terrain)
  // What a Forest or Hills tile gives by hand, and its patch while in sight (`CONTEXT.md`: Patch).
  const tileTaken = !!road || !!t.node || here(t.buildings).length > 0 || !!live
  const gather = tileTaken ? undefined : gatherLine(t.terrain, t.patch, t.tick ?? 0)
  if (gather) lines.push(gather)
  // A wandering trader standing at a stop buys and sells on its tile (`CONTEXT.md`: Trader stop).
  const visitor = t.traders?.find((v) => v.standing?.x === t.x && v.standing.y === t.y)
  if (visitor) lines.push('A wandering trader buys and sells here')
  if (t.region) lines.push(regionLine(t.region))
  lines.push(`Tile ${t.x}, ${t.y}`)
  // Anyone on a Down resident's tile can take what they carry (`CONTEXT.md`: Down).
  const onTile = here(t.residents ?? [])
  const takers = onTile.filter((r) => !isDown(r) && !t.strangers.some((s) => s.id === r.id))
  const downGoods = onTile
    .filter((r) => isDown(r) && Object.values(r.carried).some((n) => (n ?? 0) > 0))
    .map((r) => ({ residentId: r.id, name: r.name, goods: r.carried, takers }))
  return {
    ...(card ?? {
      title: road && !road.site ? 'Road' : (groundName(t.terrain) ?? 'Open ground'),
      what: 'tile',
    }),
    lines,
    ...(visitor?.standing
      ? { tradeHere: { cityId: visitor.standing.cityId, buildingId: visitor.id } }
      : {}),
    ...(buildHere ? { buildHere } : {}),
    ...(carriageView ? { carriage: carriageView } : {}),
    ...(unhitch ? { unhitch } : {}),
    ...(boat ? { boat } : {}),
    ...(driveOff ? { driveOff } : {}),
    ...(hitchOff ? { hitchOff } : {}),
    ...(stealHorse ? { stealHorse } : {}),
    ...(repair ? { repair } : {}),
    ...(downGoods.length > 0 ? { downGoods } : {}),
    ...(renameHorses.length > 0 ? { renameHorses } : {}),
    ...(machineCard ? { machine: machineCard } : {}),
    ...(sites.length > 0 ? { sites } : {}),
    ...(downHere.length > 0 ? { downHere } : {}),
    ...(horsesToFeed.length > 0 ? { horsesToFeed } : {}),
    ...(lists.length > 0 ? { lists } : {}),
    ...(stableFood ? { stableFood } : {}),
  }
}
