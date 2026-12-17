// The first-hour card and the gentle prompts after the first day (`CONTEXT.md`: First hour,
// Pairing prompt, Food prompt). The server ticks the card's steps from the world; what is here
// is how the card and the prompts read, and when a prompt shows. Only the UI.

import { FOOD_LOW_DAYS, TICKS_PER_GAME_DAY } from '@csp/balance'
import { canWork } from '@csp/lang-wasm'
import type { DrifterLine, FirstDay, FirstHour, FirstHourStep, Resident } from '@csp/shared-types'
import { FIRST_HOUR_STEPS } from '@csp/shared-types'
import { foodDaysLine } from '../screen/selection/building-lines.js'
import { firstDayShown } from './first-day.js'

/** What each step of the card says: what to do, why it matters, and where to click. */
const FIRST_HOUR_TEXT: Record<FirstHourStep, { label: string; why: string; where: string }> = {
  findStone: {
    label: 'Find Stone',
    why: 'Stone builds storages and goes into many topics, and none lies by your city.',
    where: 'A resident’s card → Explore. They take Food for the trip.',
  },
  buildAway: {
    label: 'Build a workplace away from the city',
    why: 'A quarry on a far node brings the Stone your land lacks.',
    where: 'Realm on the switch → Build → Quarry, on the Stone you found.',
  },
  storageAway: {
    label: 'Build a storage beside a far workplace',
    why: 'Its workers and builders otherwise walk home for every load and meal.',
    where: 'Realm on the switch → Build → Storage, next to the far workplace.',
  },
  academy: {
    label: 'Build an Academy',
    why: 'Mines, smithies, stone walls and more each need a topic, and scholars research them there.',
    where: 'Research tab → Build an Academy, or Realm on the switch → Build → Academy.',
  },
  research: {
    label: 'Research a topic',
    why: 'Mining is a good first one: it opens mines and leads to Iron and the smithy.',
    where: 'Research tab → Mining → Send scholars. The cleverest go first.',
  },
  pair: {
    label: 'Pair two residents',
    why: 'Children are how your city grows; each pair has one.',
    where: 'A resident’s card → Pair…, beside Work and Build.',
  },
  foodSurplus: {
    label: 'Reach a Food surplus so drifters come',
    why: 'Drifters join only a city with Food to spare, and pairs wait for it too.',
    where: 'Pick someone Idle, then the farm’s card → Send them to work here.',
  },
  script: {
    label: 'Write a script and run it',
    why: 'A script keeps a resident at a round of work while you are away.',
    where: 'Scripts tab → New script, then Run script on a resident’s card.',
  },
  trade: {
    label: 'Trade with an NPC city or a trading post',
    why: 'Trade gets you what you can’t make yet and raises your standing.',
    where: 'Cities tab → a city you know → its storage → Trade here.',
  },
}

/** Whether the card shows: once the first-day card is done, until every step is ticked, unless hidden. */
export function firstHourShown(card: FirstHour, firstDay: FirstDay): boolean {
  return !card.hidden && firstHourOpen(card, firstDay)
}

/** Whether the card has steps left once the first day is done, hidden or not: it can be reopened. */
export function firstHourOpen(card: FirstHour, firstDay: FirstDay): boolean {
  return !firstDayShown(firstDay) && FIRST_HOUR_STEPS.some((s) => !card.done.includes(s))
}

/** The card's steps in its order, each ticked or not, the first still to do, and how many are done. */
export function firstHourView(card: FirstHour): {
  steps: { step: FirstHourStep; done: boolean; label: string; why: string; where: string }[]
  next: FirstHourStep | undefined
  ticked: number
} {
  const steps = FIRST_HOUR_STEPS.map((step) => ({
    step,
    done: card.done.includes(step),
    ...FIRST_HOUR_TEXT[step],
  }))
  return {
    steps,
    next: steps.find((s) => !s.done)?.step,
    ticked: steps.filter((s) => s.done).length,
  }
}

/** "First hour · 2 of 7": how far along, for the button that opens the card again. */
export function firstHourCount(card: FirstHour): string {
  return `${card.done.length} of ${FIRST_HOUR_STEPS.length}`
}

/**
 * Two of the realm's residents who could pair (`CONTEXT.md`: Pairing): grown, of one city, not
 * carrying a child; only while nobody of the realm is paired or carrying, so the prompt goes once
 * a pair is set. `own` is the realm's residents.
 */
export function pairToSuggest(
  own: readonly Resident[],
  tick: number,
): [Resident, Resident] | undefined {
  if (own.some((r) => r.pair || r.carrying)) return undefined
  const free = own.filter((r) => r.cityId !== null && canWork(r, tick))
  for (const a of free) {
    const b = free.find((x) => x.id !== a.id && x.cityId === a.cityId)
    if (b) return [a, b]
  }
  return undefined
}

/**
 * What the Food prompt says, if it shows (`CONTEXT.md`: Food prompt): drifters stay away for want
 * of a Food surplus, or the Leader's city has Food for fewer than `FOOD_LOW_DAYS` game days.
 * `days` is the town hall's Food outlook (`foodDays`); `drifters` is its drifter line.
 */
export function foodPromptLine(
  days: number | undefined,
  drifters: DrifterLine | undefined,
): string | undefined {
  const low = days !== undefined && days < FOOD_LOW_DAYS
  const noSurplus = drifters?.state === 'none' && drifters.why === 'noFoodSurplus'
  if (!low && !noSurplus) return undefined
  const outlook = days === undefined ? '' : `${foodDaysLine(days)}. `
  return noSurplus
    ? `No drifters come: no food surplus. ${outlook}Put more residents on the farm.`
    : `${outlook}Put more residents on the farm before they go hungry.`
}

/** The game day a tick falls on, from 0: a prompt shows at most once in one. */
export const gameDayOf = (tick: number) => Math.floor(tick / TICKS_PER_GAME_DAY)

/** What is kept of a prompt: the game day it last came up, and whether it still shows. */
export interface PromptSeen {
  day: number
  open: boolean
}

/**
 * A prompt (`CONTEXT.md`: Pairing prompt, Food prompt) once its reason holds: it comes up at
 * most once a game day, stays until dismissed or its reason goes, and a prompt dismissed or gone
 * doesn't come back that day. Answers whether it shows and what is kept of it now.
 */
export function promptNow(
  wanted: boolean,
  seen: PromptSeen | undefined,
  day: number,
): { show: boolean; seen: PromptSeen | undefined } {
  if (!wanted) return { show: false, seen: seen && { ...seen, open: false } }
  if (seen && seen.day >= day) return { show: seen.open, seen }
  return { show: true, seen: { day, open: true } }
}

/**
 * The prompts that come up after the first day (`CONTEXT.md`: Pairing prompt, Food prompt,
 * Research prompt).
 */
export type PromptKind = 'pair' | 'food' | 'scholars' | 'topic'

/** What this browser keeps of each prompt for a realm. */
export type PromptsSeen = Partial<Record<PromptKind, PromptSeen>>

const promptsKey = (realmId: string) => `csp.prompts.${realmId}`

/** What this browser kept of the realm's prompts, if it lets us. */
export function rememberedPrompts(
  realmId: string,
  storage: () => Pick<Storage, 'getItem'> = () => localStorage,
): PromptsSeen {
  try {
    const kept = JSON.parse(storage().getItem(promptsKey(realmId)) ?? '{}') as unknown
    return kept && typeof kept === 'object' ? (kept as PromptsSeen) : {}
  } catch {
    // Storage can be off (a private window): a prompt then comes up again after a reload.
    return {}
  }
}

/** Keeps what was seen of the realm's prompts in this browser, if it lets us. */
export function rememberPrompts(
  realmId: string,
  seen: PromptsSeen,
  storage: () => Pick<Storage, 'setItem'> = () => localStorage,
): void {
  try {
    storage().setItem(promptsKey(realmId), JSON.stringify(seen))
  } catch {
    // Not kept, which only lets a prompt come up again after a reload.
  }
}
