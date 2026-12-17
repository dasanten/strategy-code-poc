import type {
  Stock,
  StatName,
  SkillName,
  TrainingSubject,
  Resident,
  ScriptSummary,
} from '@csp/shared-types'
import { GOODS } from '../world/world.js'
import { GOOD_LABELS } from '../ui/goods-grid.js'
import { STAT_BASE_MAX, TRAINED_CAP_SHARE } from '@csp/balance'
import { bornIn } from './estimates.js'

/** A weight in kg, to one decimal (coins weigh little). */
export const kg = (weight: number) => `${Math.round(weight * 10) / 10} kg`

/** The goods in a stock that are there, in the usual order. */
export const goodsIn = (stock: Stock | undefined) =>
  GOODS.filter((g) => (stock?.[g] ?? 0) > 0).map((g) => [g, stock![g]!] as const)

/** Some goods in words, each times `times`: "4 iron ore". */
export const stockText = (stock: Stock, times = 1) =>
  goodsIn(stock)
    .map(([g, n]) => `${n * times} ${GOOD_LABELS[g].toLowerCase()}`)
    .join(', ')

export const STAT_LABELS: Record<StatName, string> = {
  strength: 'Strength',
  endurance: 'Endurance',
  agility: 'Agility',
  intellect: 'Intellect',
}

/** Skill names as the UI shows them. */
export const SKILL_LABELS: Record<SkillName, string> = {
  mining: 'Mining',
  woodcutting: 'Woodcutting',
  smelting: 'Smelting',
  smithing: 'Smithing',
  construction: 'Construction',
  farming: 'Farming',
  combat: 'Combat',
  driving: 'Driving',
  seafaring: 'Seafaring',
  scholarship: 'Scholarship',
}

/** A stat or skill a training ground teaches, as the UI names it: "Strength", "Combat". */
export function subjectLabel(subject: TrainingSubject): string {
  return subject in STAT_LABELS
    ? STAT_LABELS[subject as StatName]
    : SKILL_LABELS[subject as SkillName]
}

/** The longest a stat bar can be: the highest base plus the most training could add to it. */
export const STAT_SCALE = STAT_BASE_MAX * (1 + TRAINED_CAP_SHARE)

/** Meter colour by how full it is: low is a warning, half-empty a caution. */
export function meterClass(share: number): string {
  return share < 0.25 ? 'low' : share < 0.5 ? 'mid' : 'ok'
}

export const pct = (share: number) => `${Math.round(Math.max(0, Math.min(1, share)) * 100)}%`

/**
 * A resident's pair and the child they carry (`CONTEXT.md`: Pairing, Carrying): who carries, and
 * about how long until it is born; undefined for one who is neither.
 */
export function familyLine(r: Resident, residents: Resident[], tick: number): string | undefined {
  if (r.carrying) {
    return `Carrying ${r.carrying.partnerName}’s child · ${bornIn(r.carrying.since, tick)}`
  }
  if (!r.pair) return undefined
  const partnerId = r.pair.partnerId
  const partner = residents.find((x) => x.id === partnerId)
  const name = partner?.name ?? 'someone out of sight'
  if (partner?.carrying) {
    return `${name} is carrying their child · ${bornIn(partner.carrying.since, tick)}`
  }
  return `Paired with ${name}`
}

/** The name of the script a resident runs, for the small line under their Doing line. */
export function scriptName(r: Resident, scripts: readonly ScriptSummary[]): string | undefined {
  if (!r.script) return undefined
  return scripts.find((s) => s.id === r.script!.scriptId)?.name ?? 'a script'
}

export const capitalised = (text: string) => text.charAt(0).toUpperCase() + text.slice(1)

/** Who holds a workplace, in the Player's words (`CONTEXT.md`: Holding a workplace). */
export function holding(holders: string[], realmId: string): string {
  const others = holders.filter((h) => h !== realmId).length
  if (holders.length === 0) return 'Nobody holds it: whoever works it gets its output.'
  if (others === 0) return 'Held by your realm.'
  if (others === holders.length) return 'Held by another realm: its workers get the output.'
  return 'Held by your realm and another: their workers share the output.'
}
