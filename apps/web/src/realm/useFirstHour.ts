import { useEffect, useState } from 'react'
import type { Resident } from '@csp/shared-types'
import { canWork } from '@csp/lang-wasm'
import { knownOf } from '../residents/relocate-view.js'
import { isIdle } from '../residents/residents-view.js'
import { academyPlaces } from '../research/research-screen.js'
import { scholarsPromptLine, topicPromptLine } from '../research/research-prompts.js'
import { api } from '../world/api.js'
import { foodDays } from '../screen/selection/building-lines.js'
import type { ClientWorld } from '../world/useWorld.js'
import { firstDayShown } from './first-day.js'
import {
  foodPromptLine,
  gameDayOf,
  pairToSuggest,
  promptNow,
  rememberPrompts,
  rememberedPrompts,
  type PromptKind,
  type PromptsSeen,
} from './first-hour.js'

/**
 * The town hall's Food outlook for the city drifters come to (`CONTEXT.md`: Food outlook): the
 * Leader's city, else the home city; with its name. Undefined while unknown.
 */
export function foodOutlook(world: ClientWorld | null): { days: number; city: string } | undefined {
  if (!world) return undefined
  const cityId = world.drifters?.cityId ?? world.home.cityId
  const city = cityId ? world.cities.find((c) => c.id === cityId) : undefined
  if (!city) return undefined
  const days = foodDays(city.id, world)
  return days === undefined ? undefined : { days, city: city.name }
}

/**
 * The research prompts' lines (`CONTEXT.md`: Research prompt): idle grown residents of the realm
 * while an Academy has room or there is none, and an Academy with no topic.
 */
function researchLines(world: ClientWorld, own: readonly Resident[]) {
  const cities = knownOf(world.cities, world.lastSeen.cities)
  const seen = { buildings: world.buildings, lastSeen: world.lastSeen.buildings }
  const places = academyPlaces(world.research, seen, cities, world.home.realmId)
  const idle = own.filter((r) => isIdle(r) && canWork(r, world.tick)).length
  const topic = topicPromptLine(world.research, places, world.buildings)
  // An Academy with no topic wants one first: one prompt, not two that say nearly the same.
  return { scholars: topic ? undefined : scholarsPromptLine(world.research, places, idle), topic }
}

/**
 * The first-hour card (`CONTEXT.md`: First hour), hidden for now or opened again, and the Pairing,
 * Food and research prompts after the first day, each up at most once a game day (`promptNow`), kept per
 * browser. `own` is the realm's residents.
 */
export function useFirstHour(
  world: ClientWorld | null,
  setFirstHour: (card: ClientWorld['firstHour']) => void,
  own: readonly Resident[],
) {
  const realmId = world?.home.realmId ?? null
  const [kept, setKept] = useState<{ realmId: string | null; seen: PromptsSeen }>({
    realmId: null,
    seen: {},
  })
  const seen = kept.realmId === realmId ? kept.seen : realmId ? rememberedPrompts(realmId) : {}
  const day = world ? gameDayOf(world.tick) : 0
  const after = world !== null && !firstDayShown(world.firstDay)
  const pair = after ? pairToSuggest(own, world.tick) : undefined
  const outlook = foodOutlook(world)
  const foodLine = after ? foodPromptLine(outlook?.days, world.drifters?.line) : undefined
  const research = after ? researchLines(world, own) : { scholars: undefined, topic: undefined }
  const pairNow = promptNow(pair !== undefined, seen.pair, day)
  const foodNow = promptNow(foodLine !== undefined, seen.food, day)
  const scholarsNow = promptNow(research.scholars !== undefined, seen.scholars, day)
  const topicNow = promptNow(research.topic !== undefined, seen.topic, day)
  const next: PromptsSeen = {
    ...(pairNow.seen ? { pair: pairNow.seen } : {}),
    ...(foodNow.seen ? { food: foodNow.seen } : {}),
    ...(scholarsNow.seen ? { scholars: scholarsNow.seen } : {}),
    ...(topicNow.seen ? { topic: topicNow.seen } : {}),
  }
  const changed = JSON.stringify(next) !== JSON.stringify(seen)
  useEffect(() => {
    if (!realmId || (!changed && kept.realmId === realmId)) return
    setKept({ realmId, seen: next })
    rememberPrompts(realmId, next)
  })
  /** Puts a prompt away until the next game day at the soonest. */
  const dismissPrompt = (kind: PromptKind) => {
    if (!realmId) return
    const put = { ...next, [kind]: { day, open: false } }
    setKept({ realmId, seen: put })
    rememberPrompts(realmId, put)
  }
  /** Hides the card for now, or opens it again; the server keeps which. */
  const hideFirstHour = (hidden: boolean) => {
    if (world) setFirstHour({ ...world.firstHour, hidden })
    api.hideFirstHour(hidden).then(setFirstHour, () => {})
  }
  return {
    pairPrompt: pairNow.show ? pair : undefined,
    foodPrompt: foodNow.show ? foodLine : undefined,
    scholarsPrompt: scholarsNow.show ? research.scholars : undefined,
    topicPrompt: topicNow.show ? research.topic : undefined,
    dismissPrompt,
    hideFirstHour,
  }
}

/** The first-hour card and the prompts (`useFirstHour`). */
export type FirstHourState = ReturnType<typeof useFirstHour>
