import { describe, expect, it } from 'vitest'
import { armyCandidates } from './army-form.js'

describe('who Form an army offers (play test 2026-12-13)', () => {
  it('leaves out a Down resident, who takes no orders', () => {
    const own = [{ id: 'a' }, { id: 'b', downUntil: 900 }, { id: 'c', down: true as const }]
    expect(armyCandidates(own).map((r) => r.id)).toEqual(['a'])
  })
})
