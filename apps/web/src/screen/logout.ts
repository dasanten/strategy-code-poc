import { chunkLoadsSettled } from '../map/chunks.js'

/** What logging out does; `logOut` does it in a safe order. */
export interface LogOutSteps {
  /** Leaves the screen the session was for, so its map stops loading terrain. */
  leave: () => void
  /** Ends the session on the server. */
  endSession: () => Promise<void>
  /** Clears what this browser kept for the Player (the explored terrain, ADR 0034). */
  clearKept?: () => Promise<void>
  /** Resolves when nothing the left screen asked for is on its way any more. */
  settled?: () => Promise<void>
}

/**
 * Logs out without a request that needs the session after it has ended (#1734): the screen is left
 * first, so its map stops asking for terrain; the requests already on their way are waited for;
 * only then is the session ended and what was kept cleared.
 */
export async function logOut(steps: LogOutSteps): Promise<void> {
  const { leave, endSession, clearKept, settled = chunkLoadsSettled } = steps
  leave()
  // The screen unmounts, and its map's `ChunkStore` stops, once React has committed the change.
  await new Promise((resolve) => setTimeout(resolve))
  await settled()
  await endSession().catch(() => {})
  await clearKept?.()
}
