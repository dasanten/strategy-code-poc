import { describe, expect, it } from 'vitest'
import { CityWatch } from './city-watch.js'

const watching = () => {
  const sent: (string | null)[] = []
  return { sent, watch: new CityWatch((id) => sent.push(id)) }
}

describe('CityWatch', () => {
  it('tells the server each city once, and again on a new socket', () => {
    const { sent, watch } = watching()
    watch.again()
    watch.watch('a')
    watch.watch('a')
    watch.again()
    expect(sent).toEqual(['a', 'a'])
  })

  it('keeps the city entered since when the end of an earlier one comes late', () => {
    const { sent, watch } = watching()
    watch.watch('a')
    watch.watch('b')
    expect(watch.endedBy({ cityId: null, ended: 'a', reason: 'gone' })).toBeUndefined()
    watch.again()
    expect(sent).toEqual(['a', 'b', 'b'])
  })

  it('tells the server it watches none once the view it ended is left', () => {
    const { sent, watch } = watching()
    watch.watch('a')
    const ended = watch.endedBy({ cityId: null, ended: 'a', reason: 'gone' })
    expect(ended).toEqual({ cityId: 'a', reason: 'gone' })
    watch.watch(undefined)
    expect(sent).toEqual(['a', null])
  })

  it('takes a plain answer for no end', () => {
    const { watch } = watching()
    watch.watch('a')
    expect(watch.endedBy({ cityId: 'a' })).toBeUndefined()
  })
})
