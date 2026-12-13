import { CHUNK_SIZE } from '@csp/shared-types'
import { describe, expect, it } from 'vitest'
import { ChunkStore, chunkLoadsSettled, type ChunkSource } from './chunks.js'

// Its own file: `chunkLoadsSettled` watches every store in the module, and the stores of
// `chunks.test.ts` leave requests unanswered.

describe('chunkLoadsSettled', () => {
  it('settles only once the requests on their way have answered (#1734)', async () => {
    const pending: Array<() => void> = []
    const source: ChunkSource = {
      batch: 1,
      load: (indices) =>
        new Promise((resolve) =>
          pending.push(() => resolve(indices.map((i) => [i, new Uint8Array(CHUNK_SIZE ** 2)]))),
        ),
    }
    const chunks = new ChunkStore(() => new Set([0, 1]), 2, () => {}, source)
    await chunkLoadsSettled()
    chunks.want([0, 1])
    expect(pending).toHaveLength(2)
    chunks.stop()
    let settled = false
    const waiting = chunkLoadsSettled().then(() => (settled = true))
    pending.shift()!()
    await new Promise((resolve) => setTimeout(resolve))
    expect(settled).toBe(false)
    pending.shift()!()
    await waiting
    // A stopped store asks for nothing more.
    chunks.want([0, 1])
    expect(pending).toHaveLength(0)
  })
})
