import { describe, expect, it } from 'vitest'
import { logOut } from './logout.js'

describe('logOut', () => {
  it('leaves the screen and waits for its terrain before it ends the session (#1734)', async () => {
    const steps: string[] = []
    let answerTerrain = () => {}
    const terrain = new Promise<void>((resolve) => (answerTerrain = resolve))
    const done = logOut({
      leave: () => steps.push('leave'),
      settled: async () => {
        steps.push('wait for terrain')
        await terrain
      },
      endSession: async () => void steps.push('end session'),
      clearKept: async () => void steps.push('clear kept terrain'),
    })
    // Leaving comes first, before anything is awaited.
    expect(steps).toEqual(['leave'])
    await new Promise((resolve) => setTimeout(resolve))
    await new Promise((resolve) => setTimeout(resolve))
    // A terrain request still on its way holds the session open.
    expect(steps).toEqual(['leave', 'wait for terrain'])
    answerTerrain()
    await done
    expect(steps).toEqual(['leave', 'wait for terrain', 'end session', 'clear kept terrain'])
  })

  it('still clears what was kept when ending the session fails', async () => {
    const steps: string[] = []
    await logOut({
      leave: () => steps.push('leave'),
      settled: async () => {},
      endSession: () => Promise.reject(new Error('offline')),
      clearKept: async () => void steps.push('clear kept terrain'),
    })
    expect(steps).toEqual(['leave', 'clear kept terrain'])
  })
})
