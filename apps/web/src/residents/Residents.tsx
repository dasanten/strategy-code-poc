import {
  type ResidentGroup,
  residentsCount,
  residentLines,
  carryLine,
  type ResidentLines,
} from './residents-view.js'
import type {
  Resident,
  ScriptSummary,
  Building,
  SeenResident,
  City,
  SeenHorse,
} from '@csp/shared-types'
import { useContext, useRef, useEffect } from 'react'
import { PanelHead } from '../ui/panel-head.js'
import { doingLine, interruptedLine, scriptLine } from './doing-view.js'
import { InTheirDay } from './in-their-day.js'
import { stockWeight } from '@csp/lang-wasm'
import { carryCapacity } from '@csp/balance'
import { pct, meterClass } from './resident-labels.js'

// What other parts of the client import from here, kept where it was before the split (T129.2).
export { GOOD_LABELS, goodLabel } from '../ui/goods-grid.js'
export { orderDoing } from './order-doing.js'
export { RunScript } from './script-blocks.js'
export { SKILL_LABELS, STAT_LABELS, subjectLabel } from './resident-labels.js'
export { GroupBreed } from './horse-blocks.js'
export { SubjectPicker } from './SubjectPicker.js'
export { type GroupPicking, type Picking, type GroupPickWith, type HaulSetup } from './picking.js'
export { CityPicker } from './resident-blocks.js'
export { GroupCard } from './GroupCard.js'
export { TileGoods } from './TileGoods.js'
export { HaulBlock } from './HaulBlock.js'

/**
 * The Player's residents, one row each under the city they live in (see `groupResidents`); click
 * a row to inspect that resident and show them on the map. Picking one elsewhere, such as on the
 * map, scrolls their row into view. Each row is two lines (`residentLines`), on a phone as on a
 * desktop: name with the Leader or Heir mark, age and what they carry; then Doing, with the script
 * they run under it, and the hunger meter. `onOpenFull` opens the full list in its place
 * (`ResidentsFullList`).
 */
export function ResidentsList({
  groups,
  leaderId,
  heirId,
  tick,
  scripts = [],
  buildings = [],
  inSight = [],
  cities = [],
  horses = [],
  arrivesIn,
  selectedId,
  onSelect,
  onOpenFull,
}: {
  groups: ResidentGroup<Resident>[]
  leaderId: string
  /** The realm's heir, marked in their row (`CONTEXT.md`: Heir). */
  heirId?: string | null
  tick: number
  /** The Player's script library, to name the script each runs and the task it is for. */
  scripts?: ScriptSummary[]
  /** The buildings in sight, to name where residents store or fetch goods. */
  buildings?: Building[]
  /** Everyone in sight, to say where a passenger's carriage is heading (`doingLine`). */
  inSight?: readonly SeenResident[]
  /** The cities the Player knows, to name where a resident relocates to (`doingLine`). */
  cities?: readonly Pick<City, 'id' | 'name'>[]
  /** The horses the Player knows, to name the two being bred (`doingLine`). */
  horses?: readonly SeenHorse[]
  /** About how many ticks until a resident arrives where they walk, ride or drive (`arrivalTicks`). */
  arrivesIn?: (r: Resident) => number | undefined
  selectedId: string | undefined
  onSelect: (id: string) => void
  onOpenFull: () => void
  /** A phone's narrow screen: the rows are the same two lines there. */
  phone?: boolean
}) {
  const inTheirDay = useContext(InTheirDay)
  const tableRef = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!selectedId) return
    const row = tableRef.current?.querySelector(`[data-resident="${CSS.escape(selectedId)}"]`)
    // Its heading first, then the row itself, which wins when both don't fit.
    row?.closest('.residents-group')?.firstElementChild?.scrollIntoView({ block: 'nearest' })
    row?.scrollIntoView({ block: 'nearest' })
  }, [selectedId])
  return (
    <section className="residents" aria-label="Residents">
      <PanelHead title="Residents">{residentsCount(groups.flatMap((g) => g.residents))}</PanelHead>
      <div className="residents-tools fx">
        <span className="grow" />
        <button type="button" className="btn sm" onClick={onOpenFull}>
          Open full list
        </button>
      </div>
      <div className="residents-table" ref={tableRef}>
        {groups.map((g) => (
          <div className="residents-group" key={g.key} role="group" aria-label={g.label}>
            <div className="rw grp">
              <span className="lb grow">{g.label}</span>
              <span className="mono">{g.residents.length}</span>
            </div>
            {g.residents.map((r) => (
              <ResidentLinesRow
                key={r.id}
                id={r.id}
                lines={residentLines(r, {
                  leaderId,
                  heirId,
                  tick,
                  doing: doingLine(r, {
                    scripts,
                    buildings,
                    residents: inSight,
                    horses,
                    cities,
                    arrives: arrivesIn?.(r),
                    inTheirDay: inTheirDay(r.id),
                  }),
                })}
                under={
                  interruptedLine(r, { scripts, buildings, residents: inSight, horses }) ??
                  scriptLine(r, scripts)
                }
                carrying={carryLine(stockWeight(r.carried), carryCapacity(r, tick))}
                selected={r.id === selectedId}
                onSelect={onSelect}
              />
            ))}
          </div>
        ))}
      </div>
    </section>
  )
}

/**
 * A resident's row in the Residents tab: name, Leader or Heir mark, age and what they carry; then
 * Doing, with the script they run under it, and the hunger meter.
 */
function ResidentLinesRow({
  id,
  lines,
  under,
  carrying,
  selected,
  onSelect,
}: {
  id: string
  lines: ResidentLines
  /** The script they run or the order waiting behind a defence script, under Doing. */
  under: string | undefined
  /** "12 / 30 kg" (`carryLine`). */
  carrying: string
  selected: boolean
  onSelect: (id: string) => void
}) {
  return (
    <button
      type="button"
      data-resident={id}
      className={`rw people-row${selected ? ' sel' : ''}`}
      aria-pressed={selected}
      onClick={() => onSelect(id)}
    >
      <span className="fx">
        <span className="b grow">
          {lines.name}
          {lines.leader && <span className="chip y">Leader</span>}
          {lines.heir && <span className="chip bl">Heir</span>}
        </span>
        <span className="mono mu">
          {lines.age} · {carrying}
        </span>
      </span>
      <span className="fx">
        <span className="grow doing">
          {lines.doing}
          {under && <span className="mu under">{under}</span>}
        </span>
        <span className="mt" aria-label={`Hunger ${pct(lines.fed)} fed`}>
          <i className={meterClass(lines.fed)} style={{ width: pct(lines.fed) }} />
        </span>
      </span>
    </button>
  )
}
