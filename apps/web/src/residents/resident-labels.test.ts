import { describe, expect, it } from 'vitest'
import {
  capitalised,
  holding,
  kg,
  meterClass,
  pct,
  stockText,
  subjectLabel,
} from './resident-labels.js'

describe('resident labels', () => {
  it('names a subject, a stat or a skill', () => {
    expect(subjectLabel('strength')).toBe('Strength')
    expect(subjectLabel('combat')).toBe('Combat')
  })

  it('writes weights, shares and goods', () => {
    expect(kg(12.345)).toBe('12.3 kg')
    expect(pct(0.456)).toBe('46%')
    expect(pct(2)).toBe('100%')
    expect(stockText({ food: 2, wood: 3 }, 2)).toBe('4 food, 6 wood')
    expect(capitalised('about a day')).toBe('About a day')
  })

  it('colours a meter by how full it is', () => {
    expect(meterClass(0.1)).toBe('low')
    expect(meterClass(0.3)).toBe('mid')
    expect(meterClass(0.9)).toBe('ok')
  })

  it('says who holds a workplace', () => {
    expect(holding([], 'r1')).toMatch(/^Nobody/)
    expect(holding(['r1'], 'r1')).toBe('Held by your realm.')
    expect(holding(['r2'], 'r1')).toMatch(/^Held by another realm/)
    expect(holding(['r1', 'r2'], 'r1')).toMatch(/^Held by your realm and another/)
  })
})
