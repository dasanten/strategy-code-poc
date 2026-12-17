/**
 * The horses a planned step's card lists to pick (part of `plan-step.ts`): two to breed in the
 * stable picked, or one to hitch on the carriage's tile.
 */
import { horsesIn } from '@csp/lang-wasm'
import type { SeenHorse } from '@csp/shared-types'
import type { Plan, PlanWorld } from './plan-step.js'

/** The realm's horses in sight standing in the stable picked (`horsesIn`), to pick two to breed. */
export function ownHorsesIn(
  w: Pick<PlanWorld, 'buildings' | 'realmId'>,
  horses: readonly SeenHorse[],
  stableId: string | undefined,
): SeenHorse[] {
  const stable = w.buildings.find((b) => b.id === stableId)
  return stable
    ? horsesIn(
        horses.filter((h) => h.realmId === w.realmId),
        stable,
      )
    : []
}

/**
 * The horses the plan's card lists: for Hitch a horse the realm's in sight on the carriage's tile,
 * any of them, as whether it can be hitched is checked when the step's turn comes; else those in
 * the stable picked (`horsesIn`).
 */
export function planHorses(
  w: Pick<PlanWorld, 'buildings' | 'size' | 'realmId'>,
  horses: readonly SeenHorse[],
  plan: Plan | undefined,
): SeenHorse[] {
  const at = plan?.picked[0]
  if (plan?.kind !== 'hitch') return ownHorsesIn(w, horses, at?.id)
  return horses.filter((h) => h.realmId === w.realmId && h.x === at?.x && h.y === at?.y)
}
