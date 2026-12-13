// `pnpm check [base]` (ADR 0013): the ADRs are numbered and listed (T124.4), the generated files
// are current, every path the docs and module headers name exists (T124.5), no big source file
// grew past its count (T129.1), lint, no unused exports, files or dependencies (knip, T123.1),
// typecheck, and the tests the change affects.
// `base` is the branch the change goes into (default origin/dev).
import { spawnSync } from 'node:child_process'
import process from 'node:process'
import { checkAdrs } from './check-adrs.mjs'
import { checkGenerated } from './check-generated.mjs'

const base = process.argv[2] ?? 'origin/dev'

function run(command) {
  const { status } = spawnSync(command, { stdio: 'inherit', shell: true })
  if (status !== 0) process.exit(status ?? 1)
}

checkAdrs()
checkGenerated(base)
run('node scripts/check-paths.mjs')
run('node scripts/check-file-size.mjs')
run('pnpm exec eslint . --cache --cache-location node_modules/.cache/eslint/')
run('pnpm knip')
run('pnpm typecheck')
run(`node scripts/check-tests.mjs "${base}"`)
