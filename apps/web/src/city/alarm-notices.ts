import type { SeenCity } from '@csp/shared-types'
import type { CityAlarm } from '../map/city-alarm.js'

/** A city with an alarm on, as its notice says it; `key` is this alarm's, until it ends. */
interface AlarmNotice {
  key: string
  cityId: string
  line: string
}

/** The notices of the cities with an alarm on, attacks first (`CONTEXT.md`: Notices, Alarm). */
export function alarmNotices(
  world: { cities: readonly Pick<SeenCity, 'id' | 'name'>[] },
  alarms: ReadonlyMap<string, CityAlarm>,
): AlarmNotice[] {
  return world.cities
    .flatMap((c) => {
      const kind = alarms.get(c.id)
      if (!kind) return []
      const line =
        kind === 'attack' ? `${c.name} is under attack` : `An alarm has been raised in ${c.name}`
      return [{ key: `${c.id}:${kind}`, cityId: c.id, line, attack: kind === 'attack' }]
    })
    .sort((a, b) => Number(b.attack) - Number(a.attack))
    .map(({ key, cityId, line }) => ({ key, cityId, line }))
}
