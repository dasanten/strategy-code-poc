import { describe, expect, it } from 'vitest'
import {
  MOST_ORDERS,
  randomOrdersSection,
  seedList,
  // @ts-expect-error: a plain module of the nightly script, with no types.
} from './random-orders-report.mjs'

const HEADING = '## 2026-12-06 03:40 — dev 12345678: random orders'

const summary = (over: object = {}) => ({
  world: 'generated',
  size: 640,
  ticks: 150,
  minutes: 10,
  seeds: ['1764990000001', '1764990000002', '1764990000003'],
  running: null,
  failures: [],
  finished: true,
  ...over,
})

describe('the long random run in the nightly report (T125.4)', () => {
  it('names the night’s seeds, a run of consecutive ones by its ends', () => {
    expect(seedList([7, 8, 9, 10])).toBe('7 to 10')
    expect(seedList([7, 9])).toBe('7, 9')
    expect(seedList([])).toBe('none')
    // Clock seeds past 2^53 still count as consecutive.
    expect(seedList(['9007199254740993', '9007199254740994', '9007199254740995'])).toBe(
      '9007199254740993 to 9007199254740995',
    )
  })

  it('says the seeds kept the invariants', () => {
    expect(randomOrdersSection(summary(), HEADING)).toEqual([
      HEADING,
      '- 3 seeds of 150 ticks on the generated world (640 tiles): 1764990000001 to 1764990000003',
      '- every seed kept the invariants',
    ])
  })

  it('says how the cities rested and which came out too far from played in full', () => {
    const seen = (rested: number, wakes = {}) => ({ ticks: 720, rested, wakes, ends: {}, kept: {} })
    const worst = { of: 1.5, what: 'after 1 days 90 Food, played in full 60 to 70' }
    const rest = {
      cityDays: 4,
      rested: 0.25,
      census: {
        kinds: {
          'NPC village': seen(0, { Changed: 1 }),
          'trading post': seen(360, { Traveller: 3, Changed: 1 }),
        },
      },
      compared: 2,
      worst,
      worstSeed: 8,
      apart: [[8, { city: 'city5', kind: 'trading post', from: 99, days: 1, rested: 1, worst }]],
    }
    expect(randomOrdersSection(summary({ rest }), HEADING).slice(2)).toEqual([
      '- every seed kept the invariants',
      '- cities rested 25 % of 4 days: NPC village 0 %, trading post 50 %',
      '- woken by: Traveller 3, Changed 2',
      '- played on both rested and in full: 2, the furthest apart by 1.50 of the tolerance ' +
        '(seed 8: after 1 days 90 Food, played in full 60 to 70)',
      '  - too far: seed 8, trading post city5 from tick 99: after 1 days 90 Food, played in full ' +
        '60 to 70; play it again with `pnpm test:random 8` and file it as a bug',
    ])
  })

  it('lists each seed that broke, the first of each way with its replay file and orders', () => {
    const lines = randomOrdersSection(
      summary({
        failures: [
          {
            seed: 1764990000001,
            tick: 412,
            broke: { invariant: { name: 'down-do-nothing', message: 'r1 walks while Down' } },
            sameAs: null,
            replay: 'C:/target/random-orders/seed-1764990000001.json',
            note: null,
            orders: ['tick 3 player 1: {"kind":"walkTo"}'],
          },
          {
            seed: 1764990000003,
            tick: 400,
            broke: { invariant: { name: 'down-do-nothing', message: 'r2 walks while Down' } },
            sameAs: 1764990000001,
            replay: null,
            note: null,
            orders: [],
          },
        ],
      }),
      HEADING,
    )
    expect(lines.slice(2)).toEqual([
      '- broke: 2 of 3 seeds; file each way of breaking as a bug (docs/recipes.md, "A failure of the random-order run")',
      '  - seed 1764990000001 at tick 412: invariant `down-do-nothing`: r1 walks while Down',
      '    - replay file: `C:/target/random-orders/seed-1764990000001.json`',
      '    - shrunk to 1 orders:',
      '      - `tick 3 player 1: {"kind":"walkTo"}`',
      '  - seed 1764990000003 at tick 400: broke as seed 1764990000001 did',
    ])
  })

  it('shows a panic, a cut-short shrink and no more than its share of orders', () => {
    const orders = Array.from({ length: MOST_ORDERS + 3 }, (_, i) => `tick ${i} player 2: {}`)
    const lines = randomOrdersSection(
      summary({
        failures: [
          {
            seed: 5,
            tick: 9,
            broke: { panic: { message: 'no such vessel' } },
            sameAs: null,
            replay: 'seed-5.json',
            note: 'shrinking stopped at its time limit: more orders may go',
            orders,
          },
        ],
      }),
      HEADING,
    )
    expect(lines).toContain('  - seed 5 at tick 9: panicked: no such vessel')
    expect(lines).toContain(
      '    - replay file: `seed-5.json` (shrinking stopped at its time limit: more orders may go)',
    )
    expect(lines.filter((l: string) => l.startsWith('      - `'))).toHaveLength(MOST_ORDERS)
    expect(lines.at(-1)).toBe('      - and 3 more, in the replay file')
  })

  it('names the seed a killed run hung on', () => {
    const lines = randomOrdersSection(summary({ running: 42, finished: false }), HEADING)
    expect(lines).toContain('- killed while running seed 42 (a hang?): replay it with `pnpm test:random 42`')
    expect(lines.at(-1)).toBe('- none broke before it stopped')
  })

  it('says so when the run wrote no summary', () => {
    expect(randomOrdersSection(null, HEADING)[1]).toMatch(/^- no summary/)
  })
})
