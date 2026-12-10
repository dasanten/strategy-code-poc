// The long random run's section of the nightly report (T125.4, ADR 0048): `scripts/nightly-ignored.mjs`
// has the run (`random_orders::long_run`, among the ignored tests) write its summary to a file and
// turns it into this section, which `scripts/random-orders-report.test.ts` tests without cargo.

/** The most orders of a shrunk list the report shows; the replay file has them all. */
export const MOST_ORDERS = 20

/** The seeds as the report names them: a run of consecutive ones as `first to last`. */
export function seedList(seeds) {
  if (seeds.length === 0) return 'none'
  const consecutive = seeds.every((s, i) => i === 0 || BigInt(s) === BigInt(seeds[i - 1]) + 1n)
  if (seeds.length > 2 && consecutive) return `${seeds[0]} to ${seeds.at(-1)}`
  return seeds.join(', ')
}

/** What broke, from a finding's `broke` (an invariant, or a panic). */
export function brokeText(broke) {
  if (broke?.invariant) return `invariant \`${broke.invariant.name}\`: ${broke.invariant.message}`
  if (broke?.panic) return `panicked: ${broke.panic.message}`
  return JSON.stringify(broke)
}

const percent = (share) => `${Math.round(100 * share)} %`

/** The causes of a census field (`{ cause: count }`), the most first. */
const causes = (of) =>
  Object.entries(of)
    .sort((a, b) => b[1] - a[1])
    .map(([cause, n]) => `${cause} ${n}`)
    .join(', ')

/**
 * How the cities rested (T134.9): the share of their days by kind of city, what woke them, and the
 * cities played on both rested and in full, with the one furthest apart and each too far.
 */
export function restLines(rest) {
  if (!rest || rest.cityDays === 0) return []
  const kinds = Object.entries(rest.census.kinds)
  const shares = kinds.map(([kind, s]) => `${kind} ${percent(s.rested / Math.max(s.ticks, 1))}`)
  const wakes = {}
  for (const [, s] of kinds) {
    for (const [why, n] of Object.entries(s.wakes)) wakes[why] = (wakes[why] ?? 0) + n
  }
  const lines = [
    `- cities rested ${percent(rest.rested)} of ${Math.round(rest.cityDays)} days: ${shares.join(', ')}`,
    `- woken by: ${causes(wakes) || 'nothing'}`,
    `- played on both rested and in full: ${rest.compared}` +
      (rest.worst.of > 0
        ? `, the furthest apart by ${rest.worst.of.toFixed(2)} of the tolerance (seed ${rest.worstSeed}: ${rest.worst.what})`
        : ', all as in full'),
  ]
  for (const [seed, s] of rest.apart) {
    lines.push(
      `  - too far: seed ${seed}, ${s.kind} ${s.city} from tick ${s.from}: ${s.worst.what}; ` +
        `play it again with \`pnpm test:random ${seed}\` and file it as a bug`,
    )
  }
  return lines
}

/**
 * The section's lines under `heading`, from the summary the run wrote (`null` when it wrote none):
 * the seeds, and each seed that broke with what broke, its replay file and shrunk order list. A
 * summary still naming a running seed is a run killed there.
 */
export function randomOrdersSection(summary, heading) {
  const lines = [heading]
  if (!summary) {
    lines.push('- no summary: the long random run did not run (a build failure, or filtered out?)')
    return lines
  }
  const { seeds, failures = [] } = summary
  lines.push(
    `- ${seeds.length} seeds of ${summary.ticks} ticks on the ${summary.world} world ` +
      `(${summary.size} tiles): ${seedList(seeds)}`,
  )
  if (summary.running !== null && summary.running !== undefined) {
    lines.push(
      `- killed while running seed ${summary.running} (a hang?): ` +
        `replay it with \`pnpm test:random ${summary.running}\``,
    )
  }
  const rest = restLines(summary.rest)
  if (failures.length === 0) {
    lines.push(summary.finished ? '- every seed kept the invariants' : '- none broke before it stopped')
    return [...lines, ...rest]
  }
  lines.push(
    `- broke: ${failures.length} of ${seeds.length} seeds; file each way of breaking as a bug ` +
      '(docs/recipes.md, "A failure of the random-order run")',
  )
  for (const f of failures) {
    if (f.sameAs !== null && f.sameAs !== undefined) {
      lines.push(`  - seed ${f.seed} at tick ${f.tick}: broke as seed ${f.sameAs} did`)
      continue
    }
    lines.push(`  - seed ${f.seed} at tick ${f.tick}: ${brokeText(f.broke)}`)
    if (f.replay) lines.push(`    - replay file: \`${f.replay}\`${f.note ? ` (${f.note})` : ''}`)
    const orders = f.orders ?? []
    lines.push(`    - shrunk to ${orders.length} orders:`)
    for (const order of orders.slice(0, MOST_ORDERS)) lines.push(`      - \`${order}\``)
    if (orders.length > MOST_ORDERS) {
      lines.push(`      - and ${orders.length - MOST_ORDERS} more, in the replay file`)
    }
  }
  return [...lines, ...rest]
}
