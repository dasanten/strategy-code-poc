// Who Form an army offers (`CONTEXT.md`: Army, Down).

import { isDown } from '../world/world.js'

/**
 * The Player's residents Form an army lists: a Down resident takes no orders, so it isn't offered
 * (play test 2026-12-13).
 */
export function armyCandidates<R extends { downUntil?: number; down?: true }>(
  own: readonly R[],
): R[] {
  return own.filter((r) => !isDown(r))
}
