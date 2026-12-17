import { describe, expect, it } from 'vitest'
import { buildLock, makeLock, topicToBuild, topicToMake } from './locks.js'

describe('the locks', () => {
  it('lock what needs a topic and nothing of the starting set', () => {
    expect(topicToBuild('farm')).toBeUndefined()
    expect(topicToBuild('wall')).toBeUndefined()
    expect(topicToBuild('wall', 'stone')).toBe('masonry')
    expect(topicToBuild('smithy')).toBe('smithing')
    expect(topicToMake('food')).toBeUndefined()
    expect(topicToMake('steelSword')).toBe('steel')
  })

  it('say which topic the Build menu waits for, and nothing once it is known', () => {
    expect(buildLock('mine', undefined, {})).toBe('needs Mining: research it on the Research tab')
    expect(buildLock('mine', undefined, { mining: 1 })).toBeUndefined()
    expect(buildLock('gate', 'wood', {})).toBeUndefined()
  })

  it('let a taken-over workplace make what its own topic makes and no more', () => {
    expect(makeLock('spear', 'smithy', {})).toBeUndefined()
    expect(makeLock('sword', 'smithy', {})).toBe('needs Arms: research it on the Research tab')
    const smiths = { mining: 1, smelting: 1, smithing: 1 }
    expect(makeLock('sword', 'smithy', smiths)).toBe('needs Arms: research it on the Research tab')
    expect(makeLock('steel', 'smelter', smiths)).toBe(
      'needs Steel: research it on the Research tab',
    )
    expect(makeLock('iron', 'smelter', smiths)).toBeUndefined()
  })
})
