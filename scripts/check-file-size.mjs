// A step of `pnpm check` and CI (T129.1, Epic 129): big source files only shrink. A source file
// (`.rs`, `.ts`, `.tsx`; not generated, not a fixture) over its limit (`LIMITS`: one for code, a
// higher one for tests) must be in `scripts/big-files.json` with its line count. The check fails
// when a listed file is longer than its count, when a file not listed is over its limit, and when
// a listed file got shorter than its count or is gone: lower the count (or drop the file once it
// is under the limit), so the list only shrinks. `node scripts/check-file-size.mjs --lower` does
// that; it never raises a count. A file that fails is split by subject (`docs/recipes.md`).
import { execFileSync } from 'node:child_process'
import console from 'node:console'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import process from 'node:process'
import { fileURLToPath } from 'node:url'

/** The most lines a source file may have before it must be listed. */
export const LIMITS = { code: 800, test: 1500 }

/** The list of files over their limit, each with the line count it may not grow past. */
export const LIST = 'scripts/big-files.json'

/** Whether a source file is a test: a `.test.ts(x)`, a crate's `tests/` or a `tests.rs` module. */
export function isTest(file) {
  return (
    /\.test\.tsx?$/.test(file) ||
    /^crates\/[^/]+\/tests\//.test(file) ||
    /(^|\/)(tests|[\w]+_tests)\.rs$/.test(file)
  )
}

/** The limit of `file`. */
export const limitOf = (file) => (isTest(file) ? LIMITS.test : LIMITS.code)

/** The number of lines in `text`; a final newline does not start another. */
export function lineCount(text) {
  if (text === '') return 0
  const lines = text.split('\n').length
  return text.endsWith('\n') ? lines - 1 : lines
}

/**
 * What is wrong, one sentence each: `sizes` maps each source file to its line count, `listed`
 * maps each listed file to its count.
 */
export function sizeProblems(sizes, listed) {
  const problems = []
  const split = 'split it by subject (docs/recipes.md), never raise its count'
  for (const [file, lines] of Object.entries(sizes)) {
    const count = listed[file]
    const limit = limitOf(file)
    if (count === undefined) {
      if (lines > limit) {
        const kind = isTest(file) ? 'tests' : 'code'
        problems.push(
          `${file} has ${lines} lines, over the limit of ${limit} for ${kind}: ${split}`,
        )
      }
    } else if (lines > count) {
      problems.push(`${file} has ${lines} lines, over its count of ${count} in ${LIST}: ${split}`)
    } else if (lines <= limit) {
      problems.push(`${file} has ${lines} lines, under the limit of ${limit}: drop it from ${LIST}`)
    } else if (lines < count) {
      problems.push(
        `${file} has ${lines} lines: lower its count in ${LIST} from ${count} to ${lines}`,
      )
    }
  }
  for (const file of Object.keys(listed)) {
    if (!(file in sizes)) problems.push(`${file} is gone: drop it from ${LIST}`)
  }
  return problems
}

/** The list with every count lowered to its file's size and every file under its limit dropped. */
export function lowered(sizes, listed) {
  const list = {}
  for (const [file, count] of Object.entries(listed)) {
    const lines = sizes[file]
    if (lines === undefined || lines <= limitOf(file)) continue
    list[file] = Math.min(count, lines)
  }
  return list
}

const git = (...args) => execFileSync('git', args, { encoding: 'utf8', maxBuffer: 1 << 28 })
const filesOf = (...args) => git('ls-files', '-z', ...args).split('\0').filter(Boolean)

/** Whether `file` is a source file the check measures. */
export const isSource = (file) => /\.(rs|ts|tsx)$/.test(file) && !file.includes('/fixtures/')

/** The line count of every source file in the working tree, tracked or new, not generated. */
export function sourceSizes() {
  const generated = new Set(filesOf('--', ':(attr:linguist-generated)'))
  const files = filesOf('--cached', '--others', '--exclude-standard')
  const sizes = {}
  for (const file of files) {
    if (!isSource(file) || generated.has(file) || !existsSync(file)) continue
    sizes[file] = lineCount(readFileSync(file, 'utf8'))
  }
  return sizes
}

const readList = () => JSON.parse(readFileSync(LIST, 'utf8'))

/** `list` as the file holds it: sorted by path, one file a line. */
export function listText(list) {
  const sorted = Object.entries(list).sort(([a], [b]) => (a < b ? -1 : 1))
  return JSON.stringify(Object.fromEntries(sorted), null, 2) + '\n'
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const sizes = sourceSizes()
  if (process.argv.includes('--lower')) {
    writeFileSync(LIST, listText(lowered(sizes, readList())))
  }
  const problems = sizeProblems(sizes, readList())
  if (problems.length > 0) {
    for (const problem of problems) console.error(problem)
    console.error(`pnpm check: big source files only shrink (${LIST}, docs/recipes.md)`)
    process.exit(1)
  }
  const limits = `${LIMITS.code} lines, ${LIMITS.test} for tests`
  console.log(`pnpm check: no source file grew past its count or its limit (${limits})`)
}
