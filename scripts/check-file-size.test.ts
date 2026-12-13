import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import {
  isSource,
  isTest,
  LIMITS,
  lineCount,
  listText,
  lowered,
  sizeProblems,
  sourceSizes,
  // @ts-expect-error: a plain module of `pnpm check`, with no types.
} from './check-file-size.mjs'

const code = 'crates/csp-sim/src/big.rs'
const test = 'apps/web/src/big.test.ts'

describe('the file size check of `pnpm check` (T129.1)', () => {
  it('passes on the repo as it is, and its list is sorted', () => {
    const text = readFileSync('scripts/big-files.json', 'utf8').replace(/\r\n/g, '\n')
    const listed = JSON.parse(text)
    expect(sizeProblems(sourceSizes(), listed)).toEqual([])
    expect(text).toBe(listText(listed))
  })

  it('fails when a listed file grows past its count, and says to split it', () => {
    expect(sizeProblems({ [code]: 1201 }, { [code]: 1200 })).toEqual([
      `${code} has 1201 lines, over its count of 1200 in scripts/big-files.json: ` +
        'split it by subject (docs/recipes.md), never raise its count',
    ])
  })

  it('fails when a file not listed is over its limit, with the higher limit for tests', () => {
    expect(sizeProblems({ [code]: LIMITS.code, [test]: LIMITS.test }, {})).toEqual([])
    expect(sizeProblems({ [code]: LIMITS.code + 1, [test]: LIMITS.test + 1 }, {})).toEqual([
      `${code} has 801 lines, over the limit of 800 for code: ` +
        'split it by subject (docs/recipes.md), never raise its count',
      `${test} has 1501 lines, over the limit of 1500 for tests: ` +
        'split it by subject (docs/recipes.md), never raise its count',
    ])
  })

  it('says to lower a count when a file shrank, and to drop a file under its limit or gone', () => {
    const sizes = { [code]: 900, [test]: 1400 }
    const listed = { [code]: 1000, [test]: 1600, 'crates/x/src/gone.rs': 900 }
    expect(sizeProblems(sizes, listed)).toEqual([
      `${code} has 900 lines: lower its count in scripts/big-files.json from 1000 to 900`,
      `${test} has 1400 lines, under the limit of 1500: drop it from scripts/big-files.json`,
      'crates/x/src/gone.rs is gone: drop it from scripts/big-files.json',
    ])
    expect(lowered(sizes, listed)).toEqual({ [code]: 900 })
  })

  it('never raises a count when lowering', () => {
    expect(lowered({ [code]: 1300 }, { [code]: 1200 })).toEqual({ [code]: 1200 })
  })

  it('tells tests from code, and measures only hand-written source', () => {
    for (const file of [
      'apps/web/src/a.test.tsx',
      'crates/csp-server/tests/app.rs',
      'crates/csp-sim/src/traders/tests.rs',
      'crates/csp-sim/src/npc_growth/needs_grow_tests.rs',
    ]) {
      expect(isTest(file)).toBe(true)
    }
    for (const file of ['apps/web/src/a.ts', 'crates/csp-sim/src/test_world.rs']) {
      expect(isTest(file)).toBe(false)
    }
    expect(isSource('crates/csp-sim/fixtures/x.ts')).toBe(false)
    expect(isSource('scripts/check.mjs')).toBe(false)
    expect(isSource('apps/web/src/a.tsx')).toBe(true)
  })

  it('counts lines as an editor shows them', () => {
    expect(lineCount('')).toBe(0)
    expect(lineCount('a\nb\n')).toBe(2)
    expect(lineCount('a\r\nb')).toBe(2)
  })
})
