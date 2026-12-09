import { useState } from 'react'
import { cityAlarms } from '../map/city-alarm.js'
import type { ClientWorld } from '../world/useWorld.js'
import { alarmNotices } from './alarm-notices.js'

/**
 * The notices of the cities with an alarm on (`CONTEXT.md`: Notices), until the Player puts one
 * away; a new alarm there shows again.
 */
export function useCityAlarms(world: ClientWorld | null, viewed: string | undefined) {
  const [putAway, setPutAway] = useState<ReadonlySet<string>>(new Set())
  const alarms = world ? alarmNotices(world, cityAlarms(world)) : []
  const still = [...putAway].filter((key) => alarms.some((a) => a.key === key))
  // An alarm that ended is forgotten, so the next one in that city shows.
  if (still.length < putAway.size) setPutAway(new Set(still))
  return {
    // In the city's own view the Player sees for themself.
    shown: alarms.filter((a) => !putAway.has(a.key) && a.cityId !== viewed),
    dismiss: (key: string) => setPutAway(new Set([...still, key])),
  }
}
