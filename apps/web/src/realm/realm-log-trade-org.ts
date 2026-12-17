/**
 * The realm log's lines about the Trade Organization's claims on the realm: its debt and the
 * army it sends (`CONTEXT.md`: Trade Org debt, Punishment trip); and the deliveries it carries.
 */
import type { DeliveryView, PunishmentEnd, RealmEvent } from '@csp/shared-types'
import type { EventLine } from './realm-log.js'
import { goodText } from './realm-log-goods.js'

/** Why the army headed home, to end a sentence about `city`; nothing if it got what it came for. */
function punishmentEnd(why: PunishmentEnd | undefined, city: string): string {
  switch (why) {
    case 'empty':
      return `: the storages of ${city} held nothing`
    case 'gaveUp':
      return ': it ran out of time there'
    case 'cityLost':
      return `: ${city} is no longer yours`
    case 'directiveLifted':
      return ': the admin directive was lifted'
    case 'noWay':
      return `: it found no way to ${city}`
    case 'paid':
      return ': your debt is paid'
    case 'noWorkplaces':
      return `: ${city} has no workplaces left to tear down`
    case 'tookCity':
      return `: ${city} is a trading post of the Trade Organization now`
    default:
      return ''
  }
}

/** A line about what the realm owes the Trade Organization (`CONTEXT.md`: Trade Org debt). */
export function debtLine(e: Extract<RealmEvent, { kind: 'debt' }>): EventLine {
  switch (e.what) {
    case 'owed':
      return {
        text: `You owe the Trade Organization ${e.owed} Coins, what its army came for and couldn't take. Pay at any of its warehouses.`,
        tone: 'bad',
      }
    case 'postOwed':
      return {
        text: `The Trade Organization heard you took its trading post: you owe it ${e.owed} Coins, its worth. Pay at any of its warehouses.`,
        tone: 'bad',
      }
    case 'rose':
      return {
        text: `What you cost the Trade Organization adds ${e.coins} Coins to your debt: you owe it ${e.owed} Coins.`,
        tone: 'bad',
      }
    case 'postReturned':
      return {
        text:
          e.owed > 0
            ? `Giving back its trading post took ${e.coins} Coins off your debt. You still owe the Trade Organization ${e.owed} Coins.`
            : `Giving back its trading post settled your debt. You no longer owe the Trade Organization anything.`,
        tone: 'info',
      }
    case 'collected':
      return {
        text:
          e.owed > 0
            ? `A caravan brought ${e.coins} Coins of your debt to the Trade Organization. You still owe it ${e.owed} Coins.`
            : `A caravan brought ${e.coins} Coins of your debt to the Trade Organization. You no longer owe it anything.`,
        tone: 'info',
      }
    case 'overdue':
      return {
        text: `You still owe the Trade Organization ${e.owed} Coins and its demand is over: its next army comes for your workplaces. Paying in full at any of its warehouses stops it.`,
        tone: 'bad',
      }
    case 'cityTaken':
      return {
        text: `Taking your city settled your debt of ${e.coins} Coins to the Trade Organization.`,
        tone: 'bad',
      }
    case 'ended':
      return {
        text: `Your debt of ${e.coins} Coins ended with the fall of the Trade Org HQ.`,
        tone: 'info',
      }
  }
}

/** A line about the Trade Organization's army (`CONTEXT.md`: Punishment trip). */
export function punishedLine(e: Extract<RealmEvent, { kind: 'punished' }>): EventLine {
  const army = "The Trade Organization's army"
  const taking = `${e.took ?? 0} of the ${e.worth} Coins' worth it came for`
  const tornDown = `having torn down ${e.took ?? 0} of the ${e.worth} Coins' worth you owed`
  switch (e.what) {
    case 'coming':
      return {
        text: e.takes
          ? `The Trade Organization is sending its army to ${e.city} to hold its town hall and take the city for the ${e.worth} Coins you owe. Paying in full at any of its warehouses stops it.`
          : e.wrecks
            ? `The Trade Organization is sending its army to ${e.city} to tear down workplaces for the ${e.worth} Coins you owe.`
            : e.directive === undefined
              ? `The Trade Organization is sending its army to ${e.city} to take back ${e.worth} Coins' worth.`
              : `By admin directive (${e.directive}), the Trade Organization is sending its army to ${e.city} to take ${e.worth} Coins' worth.`,
        tone: 'bad',
      }
    case 'arrived':
      return { text: `${army} has arrived at ${e.city}.`, tone: 'bad' }
    case 'left':
      return {
        text: e.takes
          ? `${army} left ${e.city}${punishmentEnd(e.why, e.city)}.`
          : `${army} left ${e.city}, ${e.wrecks ? tornDown : `taking ${taking}`}${punishmentEnd(e.why, e.city)}.`,
        tone: 'warn',
      }
    case 'turnedBack':
      return {
        text: `${army} turned back without reaching ${e.city}${punishmentEnd(e.why, e.city)}.`,
        tone: 'info',
      }
    case 'lost':
      return {
        text:
          e.where === 'wayThere'
            ? `${army} was lost on its way to ${e.city}.`
            : e.where === 'atCity'
              ? e.takes
                ? `${army} was lost at ${e.city}.`
                : `${army} was lost at ${e.city}, ${e.wrecks ? tornDown : `having taken ${taking}`}.`
              : e.wrecks || e.takes
                ? `${army} was lost on its way home from ${e.city}.`
                : `${army} was lost on its way home from ${e.city}, with ${taking}.`,
        tone: 'info',
      }
  }
}

/**
 * An open delivery or pick-up in the game's words (`CONTEXT.md`: Delivery), for the list above
 * the realm log.
 */
export function describeDelivery(d: DeliveryView): string {
  const what = `${d.units} ${goodText(d.good)}`
  const job = d.kind === 'delivery' ? `${what} to ${d.city}` : `up to ${what} from ${d.city}`
  const state = d.underway ? 'a caravan is on it' : 'waiting for a caravan at the warehouse'
  return `${d.kind === 'delivery' ? 'Delivery' : 'Pick-up'} of ${job}: ${state}.`
}
