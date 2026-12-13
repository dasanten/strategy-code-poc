// The actions a tile's card offers, and who among the residents there runs them (part of
// `selection-view.ts`).

import { feedProblem, canWork } from '@csp/lang-wasm'
import { MAP_SIZE } from '@csp/balance'
import { feedHorseProblem } from '../../transport/reviving.js'
import type { Resident } from '@csp/shared-types'
import { BUILDING_NAMES } from '../../map/palette.js'
import { ACTION_KEYS, type CardAction } from './actions.js'
import { DRIVE_OFF_LABEL, HITCH_OFF_LABEL, STEAL_HORSE_LABEL } from './resident-orders.js'
import { type TileCard, aOrAn } from './tile-card.js'
import { feedTargets } from './building-lines.js'

/**
 * The actions a tile's card offers: send the resident picked last there, or have them build an
 * unbuilt node's workplace there (`buildHere`), open or close an own gate, open the city
 * inspector at the city the card links to, and trade at a warehouse or storage (`tradeHere`), and
 * have them Feed someone Down there or a horse that isn't full (`feedTargets`), greyed with the
 * reason while they can't (`feedProblem`, `feedHorseProblem`). Everything else a resident does on the tile is on
 * their own card once they stand there. `tick` tells whether the resident is still a child;
 * `size` is the map's.
 */
export function tileActions(
  card: TileCard,
  actor: Resident | undefined,
  tick = 0,
  size = MAP_SIZE,
): CardAction[] {
  const actions: CardAction[] = []
  // At a workplace, Work here first; walking there alone is named as only walking, so nobody is
  // sent to stand Idle at a farm by mistake (`CONTEXT.md`: Work here).
  const work = card.workHere
  if (actor && work) {
    const reason = !canWork(actor, tick)
      ? 'children can’t work'
      : work.smithy
        ? 'pick what to make on their card once they stand there'
        : undefined
    actions.push({
      id: 'workHere',
      label: `Send ${actor.name} to work here`,
      key: ACTION_KEYS.workHere,
      ...(reason ? { disabled: true as const, reason } : {}),
    })
  }
  if (actor)
    actions.push({
      id: 'sendHere',
      label: work ? `Only walk ${actor.name} here` : `Send ${actor.name} here`,
      key: ACTION_KEYS.sendHere,
    })
  const toFeed = actor ? feedTargets(card, actor) : []
  if (actor && toFeed.length > 0) {
    const first = toFeed[0]!
    const reason = first.horse
      ? feedHorseProblem(actor, first, tick, size)
      : feedProblem(actor, { ...first, down: true }, tick, size)
    actions.push({
      id: 'feed',
      label: toFeed.length === 1 ? `Feed ${first.name}…` : 'Feed…',
      key: ACTION_KEYS.feed,
      opens: true,
      ...(reason ? { disabled: true as const, reason } : {}),
    })
  }
  if (actor && card.buildHere) {
    const name = BUILDING_NAMES[card.buildHere.kind].toLowerCase()
    const reason = !card.buildHere.at
      ? `no room for ${aOrAn(name)} here`
      : !canWork(actor, tick)
        ? 'children can’t build'
        : undefined
    actions.push({
      id: 'build',
      label: `Build ${aOrAn(name)} here`,
      key: ACTION_KEYS.build,
      ...(reason ? { disabled: true as const, reason } : {}),
    })
  }
  if (actor && card.repair) {
    const reason = canWork(actor, tick) ? undefined : 'children can’t repair buildings'
    actions.push({
      id: 'repair',
      label: `${card.repair.rebuild ? 'Rebuild' : 'Repair'} ${card.repair.name}`,
      key: ACTION_KEYS.repair,
      ...(reason ? { disabled: true as const, reason } : {}),
    })
  }
  // The Leader's order, from the building's card too (`CONTEXT.md`: Rallying the crew).
  if (card.rally?.rallying)
    actions.push({ id: 'stop', label: 'Stop rallying the crew', key: ACTION_KEYS.stop })
  else if (card.rally) {
    const reason = card.rally.problem
    actions.push({
      id: 'rally',
      label: 'Rally the crew',
      key: ACTION_KEYS.rally,
      ...(reason ? { disabled: true as const, reason } : {}),
    })
  }
  if (card.unhitch)
    actions.push({ id: 'unhitch', label: 'Unhitch horse', key: ACTION_KEYS.unhitch })
  const boater = boaterOf(card, actor)
  if (boater) {
    actions.push({
      id: 'board',
      label: boater.getOff ? 'Get off' : `Board ${(card.boat?.name ?? 'Boat').toLowerCase()}`,
      key: ACTION_KEYS.board,
      ...(boater.problem ? { disabled: true as const, reason: boater.problem } : {}),
    })
  }
  const thief = thiefOf(card, actor)
  if (thief) {
    actions.push({
      id: 'driveOff',
      label: DRIVE_OFF_LABEL,
      key: ACTION_KEYS.driveOff,
      ...(thief.problem ? { disabled: true as const, reason: thief.problem } : {}),
    })
  }
  const hitcher = thiefAmong(card.hitchOff?.residents, actor)
  if (hitcher) {
    actions.push({
      id: 'hitchOff',
      label: HITCH_OFF_LABEL,
      key: ACTION_KEYS.hitchOff,
      ...(hitcher.problem ? { disabled: true as const, reason: hitcher.problem } : {}),
    })
  }
  const rider = thiefAmong(card.stealHorse?.residents, actor)
  if (rider) {
    actions.push({
      id: 'stealHorse',
      label: STEAL_HORSE_LABEL,
      key: ACTION_KEYS.stealHorse,
      ...(rider.problem ? { disabled: true as const, reason: rider.problem } : {}),
    })
  }
  // A siege machine of the realm (`CONTEXT.md`: Siege machine): the resident picked last joins its
  // crew, walking onto it; one of its crew pushes it, with enough of them on it; one of the realm
  // on its tile tears it down.
  const machine = card.machine
  if (machine?.own) {
    const name = machine.name
    if (actor && !machine.crewIds.includes(actor.id)) {
      const reason = !canWork(actor, tick) ? `children don’t crew a ${name}` : undefined
      actions.push({
        id: 'crew',
        label: `Crew the ${name}`,
        key: ACTION_KEYS.crew,
        ...(reason ? { disabled: true as const, reason } : {}),
      })
    }
    if (pusherOf(card, actor)) {
      const reason = machine.short > 0 ? machinePushProblem(machine) : undefined
      actions.push({
        id: 'push',
        label: `Push the ${name} to…`,
        key: ACTION_KEYS.push,
        ...(reason ? { disabled: true as const, reason } : {}),
      })
    }
    // One of its crew swings a ram at the wall or gate of another realm next to it (`CONTEXT.md`:
    // Ram), with its whole crew there.
    if (machine.ramAt && pusherOf(card, actor)) {
      const reason =
        machine.short > 0 ? `the ram needs ${machine.short} more crew to strike` : undefined
      actions.push({
        id: 'ram',
        label: `Ram the ${machine.ramAt.name}`,
        key: ACTION_KEYS.ram,
        ...(reason ? { disabled: true as const, reason } : {}),
      })
    }
    // One of its crew aims a catapult at a wall, gate or tower picked on the map (`CONTEXT.md`:
    // Catapult), with its whole crew there.
    if (machine.throws && pusherOf(card, actor)) {
      const reason =
        machine.short > 0 ? `the catapult needs ${machine.short} more crew to shoot` : undefined
      actions.push({
        id: 'throw',
        label: 'Throw Stone at…',
        key: ACTION_KEYS.throw,
        ...(reason ? { disabled: true as const, reason } : {}),
      })
    }
    if (actor && actor.x === machine.x && actor.y === machine.y && canWork(actor, tick)) {
      actions.push({ id: 'tearDown', label: `Tear down the ${name}`, key: ACTION_KEYS.tearDown })
    }
  }
  if (card.gate)
    actions.push({
      id: 'gate',
      label: card.gate.closed ? 'Open the gate' : 'Close the gate',
      key: ACTION_KEYS.gate,
    })
  if (card.city) actions.push({ id: 'openCity', label: card.city.label, key: ACTION_KEYS.openCity })
  if (card.tradeHere)
    actions.push({ id: 'tradeHere', label: 'Trade here', key: ACTION_KEYS.tradeHere })
  if (card.renameCity)
    actions.push({
      id: 'renameCity',
      label: 'Rename the city…',
      key: ACTION_KEYS.renameCity,
      opens: true,
    })
  const horses = card.renameHorses ?? []
  if (horses.length > 0)
    actions.push({
      id: 'renameHorse',
      label: horses.length === 1 ? `Rename ${horses[0]!.name}…` : 'Rename a horse…',
      key: ACTION_KEYS.renameHorse,
      opens: true,
    })
  // Any tile can carry a waypoint (`CONTEXT.md`: Waypoint).
  actions.push({
    id: 'addWaypoint',
    label: 'Add waypoint…',
    key: ACTION_KEYS.addWaypoint,
    opens: true,
  })
  return actions
}

/**
 * Who boards the tile card's boat or gets off it (`TileCard.boat`): the resident picked last when
 * they are aboard it or beside it, or else the first of the Player's beside it, or else the first
 * of their passengers.
 */
export function boaterOf(
  card: TileCard,
  actor: { id: string } | undefined,
): { id: string; getOff: boolean; problem: string | undefined } | undefined {
  const boat = card.boat
  if (!boat) return undefined
  const off = boat.getOff.find((r) => r.id === actor?.id)
  if (off) return { id: off.id, getOff: true, problem: undefined }
  const on = boat.board.find((r) => r.id === actor?.id) ?? boat.board[0]
  if (on) return { id: on.id, getOff: false, problem: on.problem }
  const first = boat.getOff[0]
  return first && { id: first.id, getOff: true, problem: undefined }
}

/** Why the card's siege machine can't be pushed for want of crew (`CONTEXT.md`: Siege machine). */
const machinePushProblem = (m: { name: string; short: number }) =>
  `the ${m.name} needs ${m.short} more crew to be pushed`

/**
 * Who pushes the tile card's siege machine (`TileCard.machine`): the resident picked last when
 * they are one of its crew, or else the first of its crew.
 */
export function pusherOf(card: TileCard, actor: { id: string } | undefined): string | undefined {
  const crew = card.machine?.crewIds ?? []
  return crew.find((id) => id === actor?.id) ?? crew[0]
}

/**
 * Who unhitches the horse from the tile card's carriage (`TileCard.unhitch`): the resident picked
 * last when they may, or else the first of the Player's residents on its tile who may.
 */
export function unhitcherOf(card: TileCard, actor: { id: string } | undefined): string | undefined {
  const residents = card.unhitch?.residents ?? []
  return (residents.find((r) => r.id === actor?.id) ?? residents[0])?.id
}

/**
 * Who drives off the tile card's carriage (`TileCard.driveOff`): the resident picked last when they
 * stand on its tile, or else the first of the Player's there who can, or else the first of them.
 */
export function thiefOf(
  card: TileCard,
  actor: { id: string } | undefined,
): { id: string; problem: string | undefined } | undefined {
  return thiefAmong(card.driveOff?.residents, actor)
}

/**
 * Who of those on the tile takes what the card offers: the resident picked last when they stand on
 * its tile, or else the first of the Player's there who can, or else the first of them.
 */
export function thiefAmong(
  residents: readonly { id: string; problem: string | undefined }[] = [],
  actor: { id: string } | undefined,
): { id: string; problem: string | undefined } | undefined {
  return (
    residents.find((r) => r.id === actor?.id) ?? residents.find((r) => !r.problem) ?? residents[0]
  )
}
