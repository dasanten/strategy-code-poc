// `pnpm test:random [seed]` (ADR 0048, T125.4): the long random run alone, `random_orders::long_run`
// (ignored for time; nightly in `pnpm test:ignored`), its output shown. With a seed it plays that
// one seed of the nightly report again and shrinks it, if it breaks, as far as it goes; without,
// fresh seeds for about ten minutes. Its summary is `target/random-orders/long-run.json`.
import { spawnSync } from 'node:child_process'
import console from 'node:console'
import process from 'node:process'

const seed = process.argv[2]
if (seed !== undefined && !/^\d+$/.test(seed)) {
  console.error('usage: pnpm test:random [seed]')
  process.exit(2)
}
const env = { ...process.env }
if (seed !== undefined) env.RANDOM_ORDERS_SEED = seed
const run = spawnSync(
  'cargo',
  [
    'nextest',
    'run',
    '--cargo-profile',
    'slow',
    '--profile',
    'slow',
    '-p',
    'csp-sim',
    '--lib',
    '--run-ignored',
    'only',
    '--no-capture',
    '-E',
    'test(=random_orders::long_run::fresh_seeds_keep_the_invariants)',
  ],
  { stdio: 'inherit', env },
)
process.exit(run.status ?? 1)
