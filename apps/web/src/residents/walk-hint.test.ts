import { describe, expect, it } from 'vitest'
import { walkHint } from './walk-hint.js'

describe('the Orders tab’s walk hint', () => {
  it('speaks of right-click and Shift with a mouse', () => {
    expect(walkHint(false)).toBe(
      'Right-click the map to walk there. Hold Shift with any order to queue it.',
    )
    expect(walkHint(false, true)).toMatch(/^Right-click the map to walk them there\./)
  })

  it('speaks of a long-press on a touch screen, with no Shift to hold', () => {
    // Play test 2026-12-12: the phone's card said "Right-click the map".
    expect(walkHint(true)).toBe(
      'Long-press the map to walk there. Orders queue from the Queue tab.',
    )
    expect(walkHint(true, true)).not.toMatch(/Right-click|Shift/)
  })
})
