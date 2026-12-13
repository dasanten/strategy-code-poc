// The tile card's lines about a siege machine, a vessel, a carriage and its haul route, a road
// and a construction site (part of `selection-view.ts`).

import { BUILD_WORK } from '../../world/narrowed.js'
import { SHARES_A_TILE } from '../../building/building.js'
import { UNEXPLORED } from '@csp/shared-types'
import { workFactor, materialsOfKind, workOfKind, stockWeight, workingOn } from '@csp/lang-wasm'
import { GOODS, isDown } from '../../world/world.js'
import {
  HORSE_FOOD_PER_DAY,
  PASSENGER_WEIGHT,
  horseFoodFactor,
  TERRAIN_FOOD,
  TERRAIN_SPEED,
  MACHINE_SPECS,
  VESSEL_SPECS,
  PATCH_SIZE,
} from '@csp/balance'
import { carriageCapacity, drivenCarriageId } from '../../transport/carriages.js'
import { isOutpostStorage } from '../../city/city.js'
import type {
  Building,
  Resident,
  SeenResident,
  SeenCarriage,
  SeenVessel,
  SeenMachine,
  SeenPatch,
  VesselKind,
  SiegeMachineKind,
  HaulOrder,
} from '@csp/shared-types'
import { covers } from '../../building/footprint.js'
import { Terrain } from '../../world/terrain.js'
import { fullAt, gatheredOn, isPickedOver, patchLeft } from '../../building/patch.js'
import { aboutTime, workLeft } from '../../residents/estimates.js'
import type { Relationship } from '../../ui/theme.js'
import { BUILDING_NAMES, TERRAIN_NAMES } from '../../map/palette.js'
import { horseFaresKnown } from '../../residents/seen.js'
import { horseDownLine } from '../../transport/horses-view.js'
import { crewShort, vesselCapacity } from '../../transport/vessels.js'
import {
  type CarriageView,
  FARES_METERS,
  LOAD_LEVEL_NAMES,
  type NamedResident,
  RELATIONSHIP_NAMES,
  type SiteView,
  type TileThings,
  capital,
  faresShares,
} from './tile-card.js'
import { horseStatsText, wayLeft } from './tile-lists.js'

/** What each kind of siege machine is called (`CONTEXT.md`: Siege machine). */
export const MACHINE_NAMES: Record<SiegeMachineKind, string> = Object.fromEntries(
  (Object.keys(MACHINE_SPECS) as SiegeMachineKind[]).map((kind) => [
    kind,
    MACHINE_SPECS[kind].name,
  ]),
) as Record<SiegeMachineKind, string>

/** The fewest crew on each kind of machine for it to be pushed or used (`CONTEXT.md`: Siege machine). */
export const MACHINE_CREW: Record<SiegeMachineKind, number> = Object.fromEntries(
  (Object.keys(MACHINE_SPECS) as SiegeMachineKind[]).map((kind) => [
    kind,
    MACHINE_SPECS[kind].crew,
  ]),
) as Record<SiegeMachineKind, number>

/** Damage each kind of machine takes before it breaks (`CONTEXT.md`: Siege machine). */
const MACHINE_STRENGTH: Record<SiegeMachineKind, number> = Object.fromEntries(
  (Object.keys(MACHINE_SPECS) as SiegeMachineKind[]).map((kind) => [
    kind,
    MACHINE_SPECS[kind].strength,
  ]),
) as Record<SiegeMachineKind, number>

/**
 * A siege machine's lines (`CONTEXT.md`: Siege machine): its owner, its crew against what it
 * needs to be pushed, whether it is being pushed, and the damage blows have done it.
 */
export function describeMachine(m: SeenMachine, rel: Relationship | undefined): string[] {
  const lines = [rel ? RELATIONSHIP_NAMES[rel] : 'Nobody’s']
  const crew = m.crewIds.length
  const needed = MACHINE_CREW[m.kind]
  const short = Math.max(0, needed - crew)
  lines.push(
    short > 0
      ? `Crew ${crew} of ${needed}: needs ${short} more to be pushed`
      : `Crew ${crew}: can be pushed`,
  )
  if (m.pusherId) lines.push('Being pushed')
  if (m.damage) lines.push(`Damaged: ${Math.round((100 * m.damage) / MACHINE_STRENGTH[m.kind])}%`)
  return lines
}

/** What each kind of vessel is called on its card (`CONTEXT.md`: Vessel). */
export const VESSEL_NAMES: Record<VesselKind, string> = Object.fromEntries(
  (Object.keys(VESSEL_SPECS) as VesselKind[]).map((kind) => [kind, VESSEL_SPECS[kind].label]),
) as Record<VesselKind, string>

/**
 * A boat or ship as rows and meters (`CONTEXT.md`: Vessel, Goods on cards): its load against what
 * it holds and its goods when the Player sees inside (its own realm and allies), else only how
 * heavily it is loaded; who is aboard.
 */
export function describeVessel(
  vessel: SeenVessel,
  rel: Relationship | undefined,
  t?: Pick<TileThings, 'residents' | 'strangers'>,
): CarriageView {
  // Its passengers, as many as are in sight, counted against what it holds (`CONTEXT.md`: Beside a
  // vessel).
  const named = (id: string) => {
    const r = t?.residents?.find((x) => x.id === id)
    return r ? [{ id: r.id, name: r.name, pick: !t?.strangers.some((s) => s.id === r.id) }] : []
  }
  const aboard = (vessel.passengerIds ?? []).flatMap(named)
  // Its rower is no passenger and weighs nothing against it (`CONTEXT.md`: Rowing).
  const [rower] = vessel.rowerId ? named(vessel.rowerId) : []
  const people = (vessel.passengerIds ?? []).length * PASSENGER_WEIGHT
  const weight = vessel.load ? stockWeight(vessel.load) + people : 0
  const capacity = vesselCapacity(vessel.kind)
  const view: CarriageView = {
    title: `${VESSEL_NAMES[vessel.kind]}${rel ? ` (${RELATIONSHIP_NAMES[rel].toLowerCase()})` : ''}`,
    load: vessel.load
      ? { text: `${Math.round(weight)} / ${capacity} kg`, share: weight / capacity }
      : { text: capital(LOAD_LEVEL_NAMES[vessel.loadLevel]) },
    ...(vessel.load ? { goods: vessel.load } : {}),
  }
  if (aboard.length > 0) {
    view.passengers = { residents: aboard, weight: `${Math.round(people)} kg of it people` }
  }
  if (rower) view.rower = rower
  if (vessel.kind === 'ship') {
    const short = crewShort(vessel)
    view.crew = {
      residents: (vessel.crewIds ?? []).flatMap(named),
      sail: short === 0 ? 'can sail' : `needs ${short} more crew to sail`,
    }
  }
  return view
}

/**
 * A carriage as rows and meters (`CONTEXT.md`: Goods on cards): its load against what it holds,
 * its passengers counted in, and its goods, when the Player sees inside, else only how heavily it
 * is loaded (`CONTEXT.md`: Seeing inside a storage); its horse as a row with its meters where the
 * Player knows how it fares, and how long the Food on board feeds it; its driver and passengers in
 * sight by name; and the haul route its driver drives, when the driver is the Player's.
 */
export function describeCarriage(
  carriage: SeenCarriage,
  rel: Relationship | undefined,
  t: TileThings,
): CarriageView {
  const pick = (r: SeenResident): NamedResident => ({
    id: r.id,
    name: r.name,
    pick: !t.strangers.some((s) => s.id === r.id),
  })
  // Its passengers, as many as are in sight (they are on its tile, `CONTEXT.md`: Passenger).
  const aboard = (carriage.passengerIds ?? []).flatMap((id) => {
    const r = t.residents?.find((x) => x.id === id)
    return r ? [pick(r)] : []
  })
  const people = aboard.length * PASSENGER_WEIGHT
  const capacity = carriageCapacity(t, carriage)
  const weight = carriage.load ? stockWeight(carriage.load) + people : 0
  const load = carriage.load
    ? { text: `${Math.round(weight)} / ${Math.round(capacity)} kg`, share: weight / capacity }
    : { text: capital(LOAD_LEVEL_NAMES[carriage.loadLevel]) }
  const view: CarriageView = {
    title: `Carriage${rel ? ` (${RELATIONSHIP_NAMES[rel].toLowerCase()})` : ''}`,
    load,
    ...(carriage.load ? { goods: carriage.load } : {}),
  }
  // Who pulls it, by name, when the horse is in sight (`CONTEXT.md`: Horse name), and how it
  // fares only for the Player's own and allies' (`CONTEXT.md`: Seeing how someone fares).
  const horse = t.horses.find((h) => h.id === carriage.horseId)
  if (horse) {
    const shares = faresShares(horse)
    let count = ''
    if (horseFaresKnown(horse)) {
      const food = carriage.load?.food ?? 0
      const days = Math.floor(food / (HORSE_FOOD_PER_DAY * horseFoodFactor(horse)) + 1e-9)
      count =
        food <= 0
          ? 'No Food on board'
          : days <= 0
            ? 'Food on board for less than a game day'
            : `Food on board for ${days} game ${days === 1 ? 'day' : 'days'}`
    }
    view.horse = {
      title: 'Horse',
      count,
      meters: FARES_METERS,
      rows: [
        {
          id: horse.id,
          name: horse.name,
          // A Down horse says so, as in a stable (`CONTEXT.md`: Down).
          detail: isDown(horse)
            ? `${horseDownLine(horse, t.tick)} · ${horseStatsText(horse, t.tick)}`
            : horseStatsText(horse, t.tick),
          ...(shares ? { shares } : {}),
          ...(rel === 'own' ? { opens: 'horse' as const } : {}),
        },
      ],
    }
  } else {
    const ours = rel === 'own' || rel === 'alliance'
    view.noHorse = carriage.horseId ? 'Horse hitched' : ours ? 'No horse hitched' : 'No horse'
  }
  const driver = t.residents?.find((r) => drivenCarriageId(r) === carriage.id)
  if (driver) view.driver = pick(driver)
  if (aboard.length > 0) {
    view.passengers = { residents: aboard, weight: `${Math.round(people)} kg of it people` }
  }
  // A route as the Doing line says it, only for the Player's own driver (`CONTEXT.md`: Doing).
  const o = driver?.order
  if (driver && view.driver?.pick && o?.kind === 'haul') view.route = haulRoute(driver, o, t)
  return view
}

/**
 * A haul route's stops by name and where along it the carriage is (`CONTEXT.md`: Haul route,
 * Estimates): leg 1 drives to the second stop, leg 2 back to the first, each with about when it
 * arrives; at a stop, what is done there.
 */
function haulRoute(driver: SeenResident, o: HaulOrder, t: TileThings): CarriageView['route'] {
  const from = stopName(o.from, t)
  const to = o.toArmy
    ? (t.armies?.find((a) => a.id === o.toArmy)?.name ?? 'the army')
    : stopName(o.to, t)
  const at = o.stop === 'from' ? from : to
  let leg: string
  if (o.phase === 'loading') {
    const both = o.returnGoods.length > 0
    leg = both
      ? `Unloading and loading at ${at}`
      : o.stop === 'from'
        ? `Loading at ${at}`
        : `Unloading at ${at}`
  } else {
    const ticks = o.path ? t.arrivesIn?.(driver) : undefined
    leg = `Leg ${o.stop === 'to' ? 1 : 2} of 2 · ${wayLeft(o.path, ticks)}`
  }
  return { stops: `${from} → ${to}`, leg }
}

/**
 * A haul route's stop by what stands there, as its card is named: "Eastmere storage", "Outpost
 * storage", "Mine"; else by its tile: "12, 40".
 */
function stopName(at: { x: number; y: number }, t: TileThings): string {
  const b = t.buildings.find((b) => !SHARES_A_TILE.includes(b.kind) && covers(b, at.x, at.y))
  if (!b) return `${at.x}, ${at.y}`
  const name = BUILDING_NAMES[b.kind]
  const city = t.cities.find((c) => c.id === b.cityId)
  if (b.site) return `${name} site`
  if (city) return `${city.name} ${name.toLowerCase()}`
  return isOutpostStorage(b) ? `Outpost ${name.toLowerCase()}` : name
}

/**
 * How far a road site has come (`CONTEXT.md`: Road), on `terrain` beneath it: "Road site · 25% of
 * the work done", and on Mountain how many times the work it takes there (`workFactor`).
 */
export function roadSiteLine(site: Building, terrain: number | undefined): string {
  const work = BUILD_WORK.road ?? 0
  const done = work > 0 ? Math.floor(((site.site?.work ?? 0) / work) * 100) : 100
  const factor = workFactor('road', terrain)
  const mountain = factor > 1 ? ` · ${factor}× the work on Mountain` : ''
  return `Road site · ${done}% of the work done${mountain}`
}

/** The explored terrain's name, undefined while it is unknown. */
export function groundName(terrain: number | undefined): string | undefined {
  return terrain === undefined || terrain === UNEXPLORED ? undefined : TERRAIN_NAMES[terrain]
}

/**
 * How the tile's ground walks and feeds (`CONTEXT.md`: Terrain, Road): "Hills · speed ~70% · food
 * 130%", or a finished road's speed on whatever it lies on.
 */
/**
 * What a tile gives by hand (`CONTEXT.md`: Gathering, Patch): "Gather by hand: wood, food", and
 * while its patch is in sight and not full how it stands: "· picked over, full again in about 2 h
 * (6 game days)" or "· 12 of 30 left". Undefined for a tile that gives nothing.
 */
export function gatherLine(
  terrain: number | undefined,
  patch: Pick<SeenPatch, 'left' | 'at'> | undefined,
  tick: number,
): string | undefined {
  const goods = gatheredOn(terrain as Terrain | undefined)
  if (goods.length === 0) return undefined
  const what = `Gather by hand: ${goods.join(', ')}`
  if (!patch) return what
  const left = patchLeft(patch, tick)
  if (left >= PATCH_SIZE) return what
  if (isPickedOver(patch, tick)) {
    return `${what} · picked over, full again in ${aboutTime(fullAt(patch) - tick)}`
  }
  return `${what} · ${Math.floor(left)} of ${PATCH_SIZE} left`
}

export function terrainLine(
  terrain: number | undefined,
  road: Building | undefined,
): string | undefined {
  const speed = (v: number) => `speed ${v === 1 ? '' : '~'}${Math.round(v * 100)}%`
  const food = (v: number) => `food ${Math.round(v * 100)}%`
  const name = groundName(terrain)
  if (road && !road.site) {
    const on = name ? ` on ${name.toLowerCase()}` : ''
    return `Road${on} · ${speed(TERRAIN_SPEED[Terrain.Road])} · ${food(TERRAIN_FOOD[Terrain.Road])}`
  }
  if (!name) return undefined
  const s = (TERRAIN_SPEED as Partial<Record<number, number>>)[terrain!]
  const f = (TERRAIN_FOOD as Partial<Record<number, number>>)[terrain!]
  return s === undefined || f === undefined
    ? `${name} · impassable`
    : `${name} · ${speed(s)} · ${food(f)}`
}

/**
 * A construction site as a work meter and a row per material (`SiteView`). With `t`, what is in
 * sight now, it says how long the work is left at the pace of those building it; a site only
 * remembered has none.
 */
export function describeSite(site: Building, t: TileThings | undefined): SiteView {
  const work = workOfKind(site.kind, site.material)
  const share = work > 0 ? Math.min(1, (site.site?.work ?? 0) / work) : 1
  const need = materialsOfKind(site.kind, site.material)
  const lacking = GOODS.some((g) => (site.site?.delivered[g] ?? 0) < (need[g] ?? 0))
  // The work alone can't finish a site that still lacks materials (play test 2026-12-13).
  const atPace =
    t?.tick === undefined
      ? undefined
      : workLeft(site, (t.residents ?? []) as Resident[], t.tick, { under: t.terrain })
  const left =
    atPace === undefined || !lacking || atPace.startsWith('nobody')
      ? atPace
      : share >= 1
        ? 'waiting for its materials'
        : `${atPace} of work, and it still needs materials`
  // Who builds it, by name (play test 2026-12-13).
  const builders = t ? workingOn(site, (t.residents ?? []) as Resident[], false) : []
  return {
    work: { text: `${Math.floor(share * 100)}%`, share, ...(left ? { left } : {}) },
    ...(builders.length > 0 ? { builders: builders.map((r) => r.name) } : {}),
    materials: GOODS.filter((g) => (need[g] ?? 0) > 0).map((good) => ({
      good,
      have: site.site?.delivered[good] ?? 0,
      need: need[good]!,
    })),
  }
}
