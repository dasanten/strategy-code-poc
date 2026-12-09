import type { MapWorld } from './map-world.js'

/**
 * What a city's emblem warns of (`CONTEXT.md`: Alarm): `attack`, someone attacking its walls or
 * its people, or `alarm`, anything else its residents run their Alarm script for (an outsider, a
 * theft). An occupation shows as the occupier's flag.
 */
export type CityAlarm = 'attack' | 'alarm'

/**
 * The cities with an alarm on now. Of their own and their allies' cities the server tells the
 * Player when one is under attack; the rest shows in what their own residents run.
 */
export function cityAlarms(
  world: Pick<MapWorld, 'cities' | 'residents'>,
): ReadonlyMap<string, CityAlarm> {
  const out = new Map<string, CityAlarm>()
  for (const r of world.residents)
    if (r.cityId !== null && r.script?.task === 'alarm') out.set(r.cityId, 'alarm')
  for (const c of world.cities) if (c.underAttack) out.set(c.id, 'attack')
  return out
}
