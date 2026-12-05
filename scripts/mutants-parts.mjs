// The parts of `pnpm mutants` (`scripts/mutants.mjs`) and its nightly section
// (`scripts/nightly-ignored.mjs`) that run no cargo, so `scripts/mutants-parts.test.ts` can test them.
import fs from 'node:fs'
import path from 'node:path'

/**
 * The value of `--minutes`: the default when the flag is not given, `null` when it is given without
 * a positive number after it (the caller prints the usage line).
 */
export function parseMinutes(argv, fallback) {
  const at = argv.indexOf('--minutes')
  if (at === -1) return fallback
  const value = argv[at + 1]
  if (value === undefined || value.trim() === '' || value.startsWith('--')) return null
  const minutes = Number(value)
  return Number.isFinite(minutes) && minutes > 0 ? minutes : null
}

/**
 * Whether `name` is a scratch copy cargo-mutants made of the tree named `tree`: exactly
 * `cargo-mutants-<tree>-<6 random characters>.tmp` (its `copy_tree`, the `tempfile` default), so a
 * run in a worktree named `<tree>-something` is not taken for this one.
 */
export function isScratchCopyOf(name, tree) {
  const escaped = tree.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  return new RegExp(`^cargo-mutants-${escaped}-[A-Za-z0-9]{6}\\.tmp$`).test(name)
}

/**
 * Removes the scratch copies of `tree` in `tmpDir` made since `since` (ms). Returns the ones it
 * could not remove (on Windows a file can stay locked a moment after its process was killed), each
 * with why, instead of throwing: the report still has to be written.
 */
export function removeScratchCopies(tmpDir, tree, since, rm = fs.rmSync) {
  const left = []
  for (const entry of fs.readdirSync(tmpDir, { withFileTypes: true })) {
    if (!entry.isDirectory() || !isScratchCopyOf(entry.name, tree)) continue
    const dir = path.join(tmpDir, entry.name)
    try {
      if (fs.statSync(dir).birthtimeMs < since) continue
      rm(dir, { recursive: true, force: true, maxRetries: 5 })
    } catch (error) {
      left.push(`${dir} (${error.code ?? error.message})`)
    }
  }
  return left
}

/** How many mutants `mutants.json` lists; `null` when it is missing or cut short by the cap. */
export function countListed(file) {
  if (!fs.existsSync(file)) return 0
  try {
    const listed = JSON.parse(fs.readFileSync(file, 'utf8'))
    return Array.isArray(listed) ? listed.length : null
  } catch {
    return null
  }
}

/** A commit hash shortened to 8 characters for a title; any other ref as it is. */
export const shortRef = (ref) => (/^[0-9a-f]{40}$/.test(ref) ? ref.slice(0, 8) : ref)

/**
 * The commit the next night's mutation run starts from. It moves to `head` once this night's run
 * wrote its section (also when the cap stopped it: the section says how far it got) or when there
 * was nothing to run; otherwise (cargo-mutants missing, a crash) it stays at `base`, so those
 * commits are tested the next night.
 */
export function nextMutantsBase({ base, head, reported }) {
  if (!base || base === head || reported) return head
  return base
}
