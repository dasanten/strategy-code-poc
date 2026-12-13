// `pnpm nightly:ignored [--report <file>]` (ADR 0040, T111.4): runs `pnpm test:ignored`, every test
// ignored for time, in this checkout and appends to the nightly report whether it passed, the names
// of the tests that failed and how long it took. The scheduled task `nightly-year-run` calls it after
// the year run, in its worktree on `origin/dev`.
//
// The long random run (ADR 0048, T125.4: `random_orders::long_run`, about 10 minutes of fresh
// seeds) is one of those tests. It writes its summary to `nightly-random-orders.json` beside the
// report (`RANDOM_ORDERS_SUMMARY`), which this turns into a section of its own: the night's seeds,
// and each seed that broke with its replay file and shrunk order list, to be filed as a bug.
//
// Then (ADR 0048, T130.3) it runs `pnpm mutants` on what reached this commit since the last night's
// commit, which it keeps in `nightly-mutants-base.txt` beside the report, and appends that section
// too: the count and the missed mutants, "no Rust change" on a night without one, and how far it got
// when it stopped at its 30 min cap. The first night, with no file yet, starts from the commit of 24
// hours before. The base moves on only once `pnpm mutants` wrote its section (a run the cap stopped
// too); a night it wrote none (cargo-mutants missing, a crash) keeps it, so those commits are tested
// the next night. `--skip-mutants` leaves it out. It blocks nothing: the exit code is the ignored
// tests', also when the mutation section throws (its error is then the section).
//
// The report defaults to `.claude/worktrees/nightly-year-report.md` of the main checkout (found from
// git, so it is the same file from any worktree). The whole nextest output goes to
// `nightly-ignored.log` beside it.
import { spawn, spawnSync } from 'node:child_process'
import console from 'node:console'
import fs from 'node:fs'
import path from 'node:path'
import process from 'node:process'
import { fileURLToPath } from 'node:url'
import { nextMutantsBase } from './mutants-parts.mjs'
import { randomOrdersSection } from './random-orders-report.mjs'

const scriptDir = path.dirname(fileURLToPath(import.meta.url))
const git = (...args) => spawnSync('git', args, { encoding: 'utf8' }).stdout.trim()

function reportPath() {
  const flag = process.argv.indexOf('--report')
  if (flag !== -1 && process.argv[flag + 1]) return path.resolve(process.argv[flag + 1])
  const commonDir = path.resolve(git('rev-parse', '--git-common-dir'))
  return path.join(path.dirname(commonDir), '.claude', 'worktrees', 'nightly-year-report.md')
}

/** Which commit this is, named `dev` when it is origin/dev. */
function commitLabel() {
  const head = git('rev-parse', 'HEAD')
  const short = head.slice(0, 8)
  return head === git('rev-parse', 'origin/dev') ? `dev ${short}` : `HEAD ${short} (not origin/dev)`
}

/** Test names nextest reported as failing, in order, each once. */
function failedTests(output) {
  const failed = new Set()
  for (const line of output.split(/\r?\n/)) {
    const match =
      /^\s*(?:FAIL|TIMEOUT|SIG\w+|ABORT|LEAK-FAIL)\s+\[[^\]]*\]\s+(?:\(\d+\/\d+\)\s+)?\S+\s+(\S+)/.exec(
        line,
      )
    if (match) failed.add(match[1])
  }
  return [...failed]
}

/** `Summary [ 420.1s] 69 tests run: 68 passed, 1 failed, ...` → its counts. */
function summary(output) {
  const match = /Summary \[[^\]]*\]\s+(\d+) tests? run: (\d+) passed/.exec(output)
  return match ? { run: Number(match[1]), passed: Number(match[2]) } : null
}

/** Now, as `2026-12-05 03:14`. */
const stampNow = () => new Date().toLocaleString('sv-SE', { hour12: false }).slice(0, 16)

const minutes = (ms) => {
  const s = Math.round(ms / 1000)
  return `${Math.floor(s / 60)} min ${s % 60} s`
}

const report = reportPath()
const log = path.join(path.dirname(report), 'nightly-ignored.log')
const label = commitLabel()
const randomSummary = path.join(path.dirname(report), 'nightly-random-orders.json')
fs.mkdirSync(path.dirname(report), { recursive: true })
fs.rmSync(randomSummary, { force: true })
const started = Date.now()

const child = spawn(
  'cargo',
  [
    'nextest',
    'run',
    '--cargo-profile',
    'slow',
    '--profile',
    'ignored',
    '--workspace',
    '--run-ignored',
    'only',
  ],
  {
    stdio: ['ignore', 'pipe', 'pipe'],
    env: { ...process.env, RANDOM_ORDERS_SUMMARY: randomSummary },
  },
)
let output = ''
for (const stream of [child.stdout, child.stderr]) {
  stream.on('data', (chunk) => {
    output += chunk
    process.stdout.write(chunk)
  })
}
const code = await new Promise((resolve) => child.on('close', resolve))
const took = Date.now() - started

fs.writeFileSync(log, output)

const counts = summary(output)
const failed = failedTests(output)
const passed = code === 0 && counts !== null
const stamp = stampNow()
const lines = [
  `## ${stamp} — ${label}: ignored tests`,
  passed
    ? `- ignored: pass, ${counts.run} tests`
    : `- ignored: FAIL${counts ? `, ${counts.passed} of ${counts.run} passed` : ', no summary (build failed?)'}`,
  ...failed.map((name) => `  - failed: \`${name}\``),
  `- duration: ${minutes(took)} (exit ${code}; log: ${path.basename(log)})`,
]
appendSection(lines.join('\n'))
console.log(`\n${lines.join('\n')}\n→ ${report}`)
randomOrdersReport()
if (!process.argv.includes('--skip-mutants')) {
  try {
    await mutationReport()
  } catch (error) {
    console.error(error)
    try {
      appendSection(`## ${stampNow()} — ${label}: mutants\n- the mutation section failed: ${error.message}`)
    } catch {
      // The report cannot be written either; the error is in the log above.
    }
  }
}
process.exit(code ?? 1)

/** Appends a section to the report, a blank line before it. */
function appendSection(text) {
  if (!fs.existsSync(report)) fs.writeFileSync(report, '# Nightly year run on dev\n')
  const before = fs.readFileSync(report, 'utf8')
  fs.appendFileSync(
    report,
    `${before.endsWith('\n\n') ? '' : before.endsWith('\n') ? '\n' : '\n\n'}${text.trimEnd()}\n`,
  )
}

/**
 * The long random run's section, from the summary it wrote (none when it did not run). It blocks
 * nothing: an error reading it becomes the section.
 */
function randomOrdersReport() {
  const heading = `## ${stampNow()} — ${label}: random orders`
  try {
    const written = fs.existsSync(randomSummary)
      ? JSON.parse(fs.readFileSync(randomSummary, 'utf8'))
      : null
    const section = randomOrdersSection(written, heading).join('\n')
    appendSection(section)
    console.log(section)
  } catch (error) {
    console.error(error)
    appendSection(`${heading}\n- the random-order section failed: ${error.message}`)
  }
}

/**
 * `pnpm mutants` against the last night's commit, its section appended to the report. The commit it
 * ran on becomes the next night's base once it wrote that section, also after a run the cap stopped:
 * the report says how far that one got, and the next night starts at what is new. When it wrote none
 * the base stays (`nextMutantsBase`).
 */
async function mutationReport() {
  const baseFile = path.join(path.dirname(report), 'nightly-mutants-base.txt')
  const head = git('rev-parse', 'HEAD')
  const kept = fs.existsSync(baseFile) ? fs.readFileSync(baseFile, 'utf8').trim() : ''
  const base =
    kept && git('cat-file', '-t', kept) === 'commit'
      ? kept
      : git('rev-list', '-1', '--before=24 hours ago', 'HEAD')
  const heading = `## ${stampNow()} — ${label}: mutants`
  let reported = false
  if (!base || base === head) {
    appendSection(`${heading}\n- no new commit since last night${base ? '' : ' (no base found)'}`)
  } else {
    const section = path.join(path.dirname(report), 'nightly-mutants.md')
    fs.rmSync(section, { force: true })
    const run = spawn(
      process.execPath,
      [path.join(scriptDir, 'mutants.mjs'), base, '--report', section],
      { stdio: 'inherit' },
    )
    const status = await new Promise((resolve) => run.on('close', resolve))
    reported = fs.existsSync(section)
    appendSection(
      reported
        ? fs.readFileSync(section, 'utf8').replace(/^## Mutants: /, `${heading}, `)
        : `${heading}\n- pnpm mutants wrote no report (exit ${status}); ` +
            `the next night starts from ${base.slice(0, 8)} again`,
    )
  }
  fs.writeFileSync(baseFile, `${nextMutantsBase({ base, head, reported })}\n`)
}
