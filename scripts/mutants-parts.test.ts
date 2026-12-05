import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { afterEach, describe, expect, it } from 'vitest'
import {
  countListed,
  isScratchCopyOf,
  nextMutantsBase,
  parseMinutes,
  removeScratchCopies,
  shortRef,
  // @ts-expect-error: a plain module of `pnpm mutants`, with no types.
} from './mutants-parts.mjs'

const A = 'a'.repeat(40)
const B = 'b'.repeat(40)

describe('the base of the nightly mutation run (T130.3)', () => {
  it('moves to HEAD once pnpm mutants wrote its section, also after a capped run', () => {
    expect(nextMutantsBase({ base: A, head: B, reported: true })).toBe(B)
  })

  it('stays when pnpm mutants wrote no section, so those commits are tested the next night', () => {
    expect(nextMutantsBase({ base: A, head: B, reported: false })).toBe(A)
  })

  it('moves to HEAD when there was nothing to run', () => {
    expect(nextMutantsBase({ base: B, head: B, reported: false })).toBe(B)
    expect(nextMutantsBase({ base: '', head: B, reported: false })).toBe(B)
  })
})

describe('the arguments of pnpm mutants', () => {
  it('takes the cap from --minutes, or the default without it', () => {
    expect(parseMinutes(['node', 'mutants.mjs', 'dev'], 30)).toBe(30)
    expect(parseMinutes(['node', 'mutants.mjs', 'dev', '--minutes', '5'], 30)).toBe(5)
    expect(parseMinutes(['node', 'mutants.mjs', 'dev', '--minutes', '0.5'], 30)).toBe(0.5)
  })

  it('rejects --minutes with no number after it', () => {
    for (const rest of [[], ['abc'], ['--report', 'r.md'], [''], ['0'], ['-3']]) {
      expect(parseMinutes(['node', 'mutants.mjs', 'dev', '--minutes', ...rest], 30)).toBeNull()
    }
  })

  it('shortens a commit hash for the title and leaves a branch name', () => {
    expect(shortRef(A)).toBe('aaaaaaaa')
    expect(shortRef('origin/dev')).toBe('origin/dev')
  })
})

describe('the scratch copies of pnpm mutants', () => {
  let dir = ''
  afterEach(() => rmSync(dir, { recursive: true, force: true }))

  it('are this tree’s copies only, not those of a worktree whose name starts the same', () => {
    expect(isScratchCopyOf('cargo-mutants-wt-Ab12Cd.tmp', 'wt')).toBe(true)
    expect(isScratchCopyOf('cargo-mutants-wt-other-Ab12Cd.tmp', 'wt')).toBe(false)
    expect(isScratchCopyOf('cargo-mutants-wt-Ab12Cd', 'wt')).toBe(false)
    expect(isScratchCopyOf('cargo-mutants-a.b-Ab12Cd.tmp', 'a.b')).toBe(true)
    expect(isScratchCopyOf('cargo-mutants-axb-Ab12Cd.tmp', 'a.b')).toBe(false)
  })

  it('are removed, and one that cannot be is named instead of throwing', () => {
    dir = mkdtempSync(path.join(tmpdir(), 'mutants-parts-'))
    for (const name of ['cargo-mutants-wt-aaaaaa.tmp', 'cargo-mutants-wt-bbbbbb.tmp', 'other']) {
      mkdirSync(path.join(dir, name))
    }
    const removed: string[] = []
    const rm = (target: string) => {
      if (target.endsWith('bbbbbb.tmp')) throw Object.assign(new Error('busy'), { code: 'EBUSY' })
      removed.push(path.basename(target))
    }
    const left = removeScratchCopies(dir, 'wt', 0, rm)
    expect(removed).toEqual(['cargo-mutants-wt-aaaaaa.tmp'])
    expect(left).toEqual([`${path.join(dir, 'cargo-mutants-wt-bbbbbb.tmp')} (EBUSY)`])
  })

  it('made before this run started are left alone', () => {
    dir = mkdtempSync(path.join(tmpdir(), 'mutants-parts-'))
    mkdirSync(path.join(dir, 'cargo-mutants-wt-aaaaaa.tmp'))
    const removed: string[] = []
    removeScratchCopies(dir, 'wt', Date.now() + 60_000, (target: string) => removed.push(target))
    expect(removed).toEqual([])
  })
})

describe('the list of mutants', () => {
  let dir = ''
  afterEach(() => rmSync(dir, { recursive: true, force: true }))

  it('counts the listed mutants, none without the file, and null for a file cut short', () => {
    dir = mkdtempSync(path.join(tmpdir(), 'mutants-parts-'))
    const file = path.join(dir, 'mutants.json')
    expect(countListed(file)).toBe(0)
    writeFileSync(file, '[{"a":1},{"b":2}]')
    expect(countListed(file)).toBe(2)
    writeFileSync(file, '[{"a":1},{"b"')
    expect(countListed(file)).toBeNull()
  })
})
