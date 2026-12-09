import { describe, expect, it } from 'vitest'
import { alarmNotices } from './alarm-notices.js'

const cities = [
  { id: 'a', name: 'Ashford' },
  { id: 'b', name: 'Coldwater' },
  { id: 'c', name: 'Eastwick' },
]

describe('the notices of cities with an alarm on', () => {
  it('says which city, attacks first, and nothing of a quiet one', () => {
    const alarms = new Map([
      ['a', 'alarm'],
      ['c', 'attack'],
    ] as const)
    expect(alarmNotices({ cities }, alarms)).toEqual([
      { key: 'c:attack', cityId: 'c', line: 'Eastwick is under attack' },
      { key: 'a:alarm', cityId: 'a', line: 'An alarm has been raised in Ashford' },
    ])
  })

  it('tells an attack from the alarm it grew out of, so it shows again', () => {
    const before = alarmNotices({ cities }, new Map([['a', 'alarm']] as const))
    const after = alarmNotices({ cities }, new Map([['a', 'attack']] as const))
    expect(after[0]?.key).not.toBe(before[0]?.key)
  })
})
