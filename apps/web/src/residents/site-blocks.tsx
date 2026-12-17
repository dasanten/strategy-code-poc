import {
  type Resident,
  type Building,
  type BuildingKind,
  type WallMaterial,
  type KnownNode,
  type Good,
  NODE_GOOD,
  type TrainingSubject,
} from '@csp/shared-types'
import {
  canWork,
  workOfKind,
  materialsOfKind,
  buildingWork,
  workFactor,
  teardownWork,
  teardownReturns,
} from '@csp/lang-wasm'
import { BUILDING_NAMES } from '../map/palette.js'
import {
  goodsIn,
  pct,
  holding,
  stockText,
  SKILL_LABELS,
  capitalised,
  subjectLabel,
} from './resident-labels.js'
import { isStone, MAX_WORKERS, recipeGood, BUILDABLE, teacherAt } from '../building/building.js'
import { Meter } from './Meter.js'
import { workLeft } from './estimates.js'
import { GoodIcon } from '../ui/GoodsGrid.js'
import { goodLabel } from '../ui/goods-grid.js'
import { PanelFoot } from '../screen/CommandBar.js'
import { CustomiseButton, taskStart } from '../script/Customise.js'
import { workSpan } from '../building/build-menu-view.js'
import { MEND } from './equipment-view.js'
import {
  WORKPLACE_SKILL,
  RECIPES,
  BATCHES_PER_DAY,
  WORK_OUTPUT_PER_DAY,
} from '../world/narrowed.js'
import { Icon } from '../ui/Icon.js'
import { TICKS_PER_GAME_DAY } from '@csp/balance'
import { SubjectPicker } from './SubjectPicker.js'
import { makeLock } from '../research/locks.js'

/**
 * Who works on a building or site as far as the Player sees, for how long it has left
 * (`workLeft`), and the terrain beneath it where that slows the work.
 */
export interface OnSite {
  residents: readonly Resident[]
  mapSize: number
  terrain?: number
}

/**
 * A construction site on the resident's tile (`CONTEXT.md`: Construction site): see what it still
 * needs and help build it. A tile can hold a building's site, a carriage site and a road site.
 */
export function SiteBlock({
  resident,
  tick,
  site,
  terrain,
  at,
  onBuild,
}: {
  resident: Resident
  tick: number
  site: Building
  /** The explored terrain beneath the site, if known (`buildingWork`). */
  terrain?: number
  at: OnSite
  onBuild: (kind: BuildingKind, material?: WallMaterial) => void
}) {
  const adult = canWork(resident, tick)
  const o = resident.order
  const name = BUILDING_NAMES[site.kind]
  const work = workOfKind(site.kind, site.material)
  const materials = goodsIn(materialsOfKind(site.kind, site.material))
  const stone = isStone(site.kind, site.material)
  const help = () => onBuild(site.kind, stone ? 'stone' : undefined)
  const joined = o?.kind === 'build' && o.siteId === site.id
  return (
    <section className="inspector-block" aria-label="Construction site">
      <div className="panel-head">
        <h3>Construction site</h3>
        <span className="small muted">{name}</span>
      </div>
      <Meter
        label="Work"
        value={pct(work > 0 ? site.site!.work / work : 1)}
        share={work > 0 ? site.site!.work / work : 1}
        left={workLeft(site, at.residents, tick, { under: terrain, size: at.mapSize })}
      />
      {materials.length === 0 && <p className="muted small">Needs no materials.</p>}
      {materials.map(([good, units]) => (
        <div className="fx site-material-row" key={good}>
          <GoodIcon good={good} />
          <span className="grow">{goodLabel(good)}</span>
          <span className="mono">
            {site.site!.delivered[good] ?? 0} / {units}
          </span>
        </div>
      ))}
      <PanelFoot>
        <button type="button" className="primary" disabled={!adult || joined} onClick={help}>
          {joined ? 'Building…' : 'Help build'}
        </button>
        <CustomiseButton
          order={taskStart('build')}
          of="Help build"
          disabled={!adult || joined}
          give={help}
        />
      </PanelFoot>
      <p className="muted small">
        It becomes a {stone ? 'stone ' : ''}
        {name.toLowerCase()} once its materials are delivered and the work is done: about{' '}
        {workSpan(buildingWork(site.kind, terrain, site.material))} of one resident’s work in all
        {workFactor(site.kind, terrain) > 1 &&
          `, on Mountain ${workFactor(site.kind, terrain)} times as much as elsewhere`}
        .
      </p>
    </section>
  )
}

/**
 * Working the workplace on the resident’s tile (`CONTEXT.md`: Workplace): how
 * many work it, who holds it (`CONTEXT.md`: Holding a workplace), and a button to join them.
 * The output goes into the workers’ hands.
 */
export function WorkBlock({
  resident,
  tick,
  building,
  node,
  workers,
  holders,
  realmId,
  onWork,
}: {
  resident: Resident
  tick: number
  building: Building | undefined
  node: KnownNode | undefined
  workers: number
  holders: string[]
  realmId: string
  onWork: (makes?: Good | typeof MEND) => void
}) {
  const max = building && !building.site ? MAX_WORKERS[building.kind] : undefined
  const skill = building && WORKPLACE_SKILL[building.kind]
  const recipes = (building && RECIPES[building.kind]) ?? []
  const recipe = recipes.length === 1 ? recipes[0] : undefined
  const good = building?.kind === 'farm' ? 'food' : node && NODE_GOOD[node.kind]
  if (!building || max === undefined || !skill || (!good && recipes.length === 0)) return null
  const batches = BATCHES_PER_DAY[building.kind] ?? 0
  const o = resident.order
  // Working by the task's script; one working by a bare order (as the starting residents do) can
  // still be given the task, and so can one working as a queue step, to queue it again.
  const working =
    o?.kind === 'workAt' && o.buildingId === building.id && !!resident.script && !resident.queue
  const blocked = !canWork(resident, tick) || (!working && workers >= max)
  return (
    <section className="inspector-block" aria-label="Work">
      <p className="small">{holding(holders, realmId)}</p>
      {recipes.length > 1 ? (
        // A smithy: each worker says what they make (`CONTEXT.md`: Smithy), or mends (Mending).
        <div className="work-recipes">
          {recipes.map((r) => {
            const made = recipeGood(r)
            const making = working && !o.mends && o.makes === made
            // A good whose topic the realm doesn't know can't be made (`research/locks.ts`).
            const locked = makeLock(made, building.kind)
            return (
              <div key={made} className="fx work-recipe">
                <GoodIcon good={made} />
                <span className="grow">
                  <strong>{goodLabel(made)}</strong>{' '}
                  <span className="muted small">· {stockText(r.input)}</span>
                  {locked && <span className="bad small"> · {locked}</span>}
                </span>
                <button
                  type="button"
                  className="btn sm"
                  disabled={blocked || making || !!locked}
                  onClick={() => onWork(made)}
                >
                  {making ? 'Making…' : working ? 'Make instead' : 'Make'}
                </button>
                <CustomiseButton
                  order={taskStart('work', building.id)}
                  of={`Make ${goodLabel(made).toLowerCase()}`}
                  disabled={blocked || making || !!locked}
                  give={() => onWork(made)}
                />
              </div>
            )
          })}
          <div className="fx work-recipe">
            <Icon name="build" size={16} />
            <span className="grow">
              <strong>Mend</strong>{' '}
              <span className="muted small">· worn gear here, for a share of its recipe</span>
            </span>
            <button
              type="button"
              className="btn sm"
              disabled={blocked || (working && !!o.mends)}
              onClick={() => onWork(MEND)}
            >
              {working && o.mends ? 'Mending…' : working ? 'Mend instead' : 'Mend'}
            </button>
            <CustomiseButton
              order={taskStart('work', building.id)}
              of="Mend"
              disabled={blocked || (working && !!o.mends)}
              give={() => onWork(MEND)}
            />
          </div>
        </div>
      ) : (
        <PanelFoot>
          <button
            type="button"
            className="primary"
            disabled={blocked || working}
            onClick={() => onWork()}
          >
            {working ? 'Working…' : 'Work here'}
          </button>
          <CustomiseButton
            order={taskStart('work', building.id)}
            of="Work here"
            disabled={blocked || working}
            give={() => onWork()}
          />
        </PanelFoot>
      )}
      <p className="muted small">
        {recipes.length > 1 ? (
          <>
            A worker of average Strength makes about {batches} of them a game day, more with{' '}
            {SKILL_LABELS[skill]} skill. They use what the workers carry, then what lies on the
            ground here; without it they stand idle. The output goes
          </>
        ) : recipe ? (
          <>
            A worker of average Strength turns about {stockText(recipe.input, batches)} into{' '}
            {stockText(recipe.output, batches)} a game day, more with {SKILL_LABELS[skill]} skill.
            It uses what the workers carry, then what lies on the ground here; without it they stand
            idle. The output goes
          </>
        ) : (
          <>
            A worker of average Strength makes about {WORK_OUTPUT_PER_DAY[good!] ?? 0}{' '}
            {goodLabel(good!).toLowerCase()} a game day, more with {SKILL_LABELS[skill]} skill. It
            goes
          </>
        )}{' '}
        into the workers’ hands as far as they can carry; the rest is left on the ground here.
      </p>
    </section>
  )
}

/**
 * Tearing down the building or construction site on the resident's tile (`CONTEXT.md`: Tearing
 * down): how far it has come, what it leaves on the tile, and a button to start or join.
 */
export function TearDownBlock({
  resident,
  tick,
  building,
  at,
  onTearDown,
}: {
  resident: Resident
  tick: number
  building: Building | undefined
  at: OnSite
  onTearDown: (buildingId: string) => void
}) {
  if (!building || !BUILDABLE.includes(building.kind)) return null
  const name = BUILDING_NAMES[building.kind].toLowerCase()
  const what = building.site ? `${name} site` : name
  const work = teardownWork(building)
  const share = work > 0 ? (building.teardown ?? 0) / work : 0
  const leaves = goodsIn(teardownReturns(building))
  const o = resident.order
  const joined = o?.kind === 'tearDown' && o.buildingId === building.id
  return (
    <section className="inspector-block" aria-label="Tear down">
      {/* The panel's header says Tear down; each section names what it tears down, as up to
          three can stand on one tile (a building, a carriage site, a road). */}
      <div className="panel-head">
        <h3>{capitalised(what)}</h3>
      </div>
      {building.teardown !== undefined && (
        <Meter
          label="Torn down"
          value={pct(share)}
          share={share}
          left={workLeft(building, at.residents, tick, {
            tearingDown: true,
            under: at.terrain,
            size: at.mapSize,
          })}
        />
      )}
      <p className="muted small">
        Takes about {Math.ceil((work / TICKS_PER_GAME_DAY) * 10) / 10} game days of one resident’s
        work and leaves{' '}
        {leaves.length === 0
          ? 'nothing'
          : leaves.map(([g, n]) => `${n} ${goodLabel(g).toLowerCase()}`).join(', ')}{' '}
        on the tile.
      </p>
      <PanelFoot>
        <button
          type="button"
          className="btn dng"
          disabled={!canWork(resident, tick) || joined}
          onClick={() => onTearDown(building.id)}
        >
          {joined ? 'Tearing down…' : `Tear down ${what}`}
        </button>
        <CustomiseButton
          order={taskStart('tearDown')}
          of={`Tear down ${what}`}
          disabled={!canWork(resident, tick) || joined}
          give={() => onTearDown(building.id)}
        />
      </PanelFoot>
    </section>
  )
}

/**
 * Teaching (`CONTEXT.md`: Teacher): pick the subject the training ground on the resident's tile
 * teaches, or switch it while they teach there. One teacher per ground: with another there, it
 * says who and teaches nothing.
 */
export function TeachBlock({
  resident,
  ground,
  residents,
  mapSize,
  onTeach,
}: {
  resident: Resident
  ground: Building
  residents: readonly Resident[]
  mapSize: number
  onTeach: (subject: TrainingSubject) => void
}) {
  const teacher = teacherAt(ground, residents, mapSize)
  const other = teacher && teacher.id !== resident.id ? teacher : undefined
  const o = resident.order
  const teaching = o?.kind === 'teach' && o.buildingId === ground.id ? o.subject : undefined
  const otherTeaches = other?.order?.kind === 'teach' ? other.order.subject : undefined
  return (
    <section className="inspector-block" aria-label="Teach">
      <p className="small">
        {otherTeaches
          ? `${other!.name} teaches ${subjectLabel(otherTeaches)} here: one teacher per ground.`
          : teaching
            ? `Teaching ${subjectLabel(teaching)}. Pick another subject to switch.`
            : 'Trainees here learn the subject while you teach, never past your own value.'}
      </p>
      <SubjectPicker
        key={teaching}
        action={teaching ? 'Teach instead' : 'Teach'}
        picked={teaching}
        disabled={!!other}
        onPick={onTeach}
      />
    </section>
  )
}
