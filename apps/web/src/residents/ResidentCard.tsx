import { type SkillName, STAT_NAMES } from '@csp/shared-types'
import { equipmentLine } from './equipment-view.js'
import { type ReactNode, useContext, useEffect } from 'react'
import { carryLine, CARD_TABS, CARD_TAB_LABELS, statLine } from './residents-view.js'
import {
  type ActionId,
  residentRows,
  NO_STORAGE_TO_FETCH,
  orderGroupOf,
  type CardAction,
  riddenHorseLine,
  DOWN_NO_ORDERS,
  rowGroups,
} from '../screen/selection-view.js'
import { ageInYears, canWork, inContact, stockWeight, horsesIn } from '@csp/lang-wasm'
import {
  SKILL_LABELS,
  goodsIn,
  familyLine,
  pct,
  capitalised,
  STAT_LABELS,
  STAT_SCALE,
} from './resident-labels.js'
import { useKeepGivenQueue } from '../queue/useKeepGivenQueue.js'
import { DefenceScript, AlarmScript, TaskScript } from './script-blocks.js'
import { grownIn } from './estimates.js'
import { isDown } from '../world/world.js'
import { horsesInNeed } from '../transport/reviving.js'
import { rallyProblem } from '../realm/zeal.js'
import { useKeptRows, useEscapeClosesPanel, useActionKeys } from '../screen/SelectionCard.js'
import { rememberLastScript } from '../script/script-run-view.js'
import { interruptedLine, scriptLine, doingLine } from './doing-view.js'
import { InTheirDay } from './in-their-day.js'
import { type OrderPanelSpec, CommandBar, OrderGrid } from '../screen/CommandBar.js'
import { GOOD_LABELS, carriedItems } from '../ui/goods-grid.js'
import { GoodsGrid } from '../ui/GoodsGrid.js'
import {
  carryCapacity,
  TRAINING_GROUND_MAX_TRAINEES,
  MAX_HEALTH,
  MAX_HUNGER,
  trainedCap,
} from '@csp/balance'
import { isVesselId } from '../transport/vessels.js'
import { bestWeapon } from './stats.js'
import { MAX_WORKERS, traineesOf } from '../building/building.js'
import { panelTitle, panelSize } from '../screen/order-panel-view.js'
import { Meter } from './Meter.js'
import { ROW_TASKS } from './row-tasks.js'
import { CustomiseButton, taskStart } from '../script/Customise.js'
import { ResidentPlanner } from '../queue/ResidentPlanner.js'
import type { ResidentCardProps } from './resident-card-props.js'
import { ResidentOrderPanel } from './ResidentOrderPanel.js'
import { useTouchScreen } from '../pick/pick-mode.js'
import { walkHint } from './walk-hint.js'

/**
 * The selection card for one of the Player's residents (ADRs 0008, 0012; `CONTEXT.md`: Resident, Stats,
 * Skill, Resident card): a header that always shows who they are, what they do, their
 * health, hunger and what they carry, then one open tab. Orders lists the orders they can take
 * now, grouped by kind, as rows with keys; one that needs more (goods, a partner, a target, a
 * script) opens its panel. Queue, Stats and Script show the rest.
 */
export function ResidentCard(card: ResidentCardProps) {
  const inTheirDay = useContext(InTheirDay)
  const touch = useTouchScreen()
  const {
    resident: r,
    arrivesIn,
    leaderId,
    cities,
    tick,
    picking,
    onWalkTo,
    orderError,
    pile,
    storage,
    building,
    road,
    carriageSite,
    node,
    workers,
    realmId,
    onFeedStable,
    onTrain,
    onExplore,
    onGather,
    horses,
    residents,
    others,
    mapSize,
    walls,
    carriage,
    carriageTheirs,
    onDriveTo,
    driveOff,
    onDriveOff,
    hitchOff,
    onHitchOff,
    stealHorse,
    onStealHorse,
    onRoadTo,
    onWallTo,
    onStop,
    onRally,
    zeal,
    horseToRide,
    carriageToBoard,
    boatToBoard,
    boatToRow,
    rowOff,
    onRowOff,
    onRowTo,
    onBoard,
    carriageToUnhitch,
    onUnhitch,
    toHitch,
    onRide,
    scripts,
    buildings = [],
    lastSeen,
    waypoints,
    onSetDefenceScript,
    onSetAlarmScript,
    onEditScript,
    makeLeader,
    relocate,
    rename,
    onClose,
    sections,
    onSections,
    scriptParams,
    scriptRun,
    scriptMemory,
    scriptLog,
    onEditQueue,
    queuePlan,
    onPlanQueue,
    onGivePlan,
    onDraftQueue,
    addStep,
    creative,
    collapsed = false,
  } = card
  const setPanel = (panel: ActionId | undefined) => onSections({ ...sections, panel })
  const age = Math.floor(ageInYears(r, tick))
  const skills = (Object.keys(SKILL_LABELS) as SkillName[]).filter((s) => (r.skills[s] ?? 0) > 0)
  const carried = goodsIn(r.carried)
  const child = !canWork(r, tick)
  const family = familyLine(r, residents, tick)
  useKeepGivenQueue(r, realmId)
  // Only the owning Player picks it (`CONTEXT.md`: Defence script).
  const defenceScript = onSetDefenceScript && r.owner === realmId && (
    <DefenceScript
      picked={r.defenceScriptId ?? null}
      scripts={scripts}
      onPick={onSetDefenceScript}
    />
  )
  // Only the owning Player picks it (`CONTEXT.md`: Alarm script).
  const alarmScript = onSetAlarmScript && r.owner === realmId && (
    <AlarmScript picked={r.alarmScriptId ?? null} scripts={scripts} onPick={onSetAlarmScript} />
  )
  const grown = grownIn(r, tick)
  // Anyone in sight Down on or next to their tile, and any horse there that isn't full, of any
  // realm, to Feed (`CONTEXT.md`: Reviving, Feeding a horse).
  const toFeedNear = [
    ...[...residents, ...others].filter(
      (x) => x.id !== r.id && isDown(x) && inContact(mapSize, r, x),
    ),
    ...horsesInNeed(horses.filter((h) => inContact(mapSize, r, h))).map((h) => ({
      id: h.id,
      name: h.name,
      horse: true as const,
      ...(isDown(h) ? { down: true as const } : {}),
    })),
  ]
  // Anyone Down on their tile, whose goods they can take as from a pile (`CONTEXT.md`: Down).
  const downHere = [...residents, ...others].filter(
    (d) =>
      d.id !== r.id && isDown(d) && d.x === r.x && d.y === r.y && goodsIn(d.carried).length > 0,
  )
  const {
    rows: fixed,
    actions,
    missing,
  } = residentRows({
    adult: !child,
    busy: !!(r.order || r.script),
    inCity: r.cityId !== null,
    carriage,
    carriageHorseDown: horses.some((h) => h.id === carriage?.horseId && isDown(h)),
    ...(carriageTheirs ? { carriageTheirs } : {}),
    ...(driveOff ? { driveOff } : {}),
    ...(rowOff ? { rowOff } : {}),
    ...(hitchOff ? { hitchOff } : {}),
    ...(stealHorse ? { stealHorse } : {}),
    pile,
    storage,
    building,
    road,
    carriageSite,
    node,
    othersInSight: others.length,
    wallsInSight: walls.length,
    picking,
    makeLeader,
    ...(relocate ? { relocate: { problem: relocate.problem } } : {}),
    renamable: !!rename,
    ...(card.fetchFrom
      ? { fetch: { problem: card.fetchFrom.length > 0 ? undefined : NO_STORAGE_TO_FETCH } }
      : {}),
    // Only the Player's own Leader rallies the crew (`CONTEXT.md`: Rallying the crew).
    ...(r.id === leaderId && r.owner === realmId && zeal !== undefined
      ? { rally: { problem: rallyProblem(building, zeal, r.order) } }
      : {}),
    riding: r.riding !== undefined,
    horseToRide: !!horseToRide,
    aboard: r.aboard !== undefined,
    driving: r.order?.kind === 'drive' || r.order?.kind === 'haul',
    carriageToBoard: !!carriageToBoard,
    boatToBoard: !!boatToBoard,
    shipToBoard: boatToBoard?.kind === 'ship',
    ...(boatToRow
      ? {
          boatToRow: {
            ...(boatToRow.problem ? { problem: boatToRow.problem } : {}),
            ...(boatToRow.ship ? { ship: true } : {}),
          },
        }
      : {}),
    carriageToUnhitch: !!carriageToUnhitch,
    horseToHitch: !!toHitch,
    carrying: !!r.carrying,
    carries: carried.length > 0,
    down: isDown(r),
    toFeedNear: toFeedNear.length,
    carriesFood: (r.carried.food ?? 0) > 0,
    downCarrying: downHere.map((d) => d.carried),
  })
  // Each row keeps its slot while the card is open (ADR 0019).
  const rows = useKeptRows(fixed, missing, orderGroupOf)
  const tab = sections.tab
  const shown = actions.some((a) => a.id === sections.panel) ? sections.panel : undefined
  useEscapeClosesPanel(tab === 'orders' && shown !== undefined, () => setPanel(undefined))
  const act = (a: CardAction) => {
    // An order's key opens its panel from any tab, on the Orders tab.
    if (a.opens) {
      const open = tab === 'orders' && shown === a.id ? undefined : a.id
      return onSections({ ...sections, tab: 'orders', panel: open })
    }
    if (a.id === 'walk') onWalkTo()
    if (a.id === 'drive') onDriveTo()
    if (a.id === 'row') onRowTo?.()
    if (a.id === 'driveOff') onDriveOff?.()
    if (a.id === 'rowOff') onRowOff?.()
    if (a.id === 'hitchOff') onHitchOff?.()
    if (a.id === 'stealHorse') onStealHorse?.()
    if (a.id === 'roadTo') onRoadTo()
    if (a.id === 'wallTo') onWallTo()
    if (a.id === 'stop') onStop()
    if (a.id === 'rally') onRally?.()
    if (a.id === 'ride') onRide(r.riding === undefined ? horseToRide?.id : undefined)
    if (a.id === 'unhitch' && carriageToUnhitch) onUnhitch(carriageToUnhitch.id)
    if (a.id === 'board')
      onBoard(r.aboard === undefined ? (carriageToBoard ?? boatToBoard)?.id : undefined)
    if (a.id === 'feedStable' && building) onFeedStable(building.id)
    if (a.id === 'train' && building) onTrain(building.id)
    if (a.id === 'explore') onExplore()
    if (a.id === 'gather') onGather()
  }
  useActionKeys(rows, act)
  // Run script later starts on the script they were last seen running (`runScriptPick`).
  const running = r.script?.scriptId
  useEffect(() => {
    if (running) rememberLastScript(r.id, running)
  }, [r.id, running])
  const ridden = riddenHorseLine(r, horses, tick)
  // The script they run, or what they go on with after their defence script, under Doing.
  const under =
    interruptedLine(r, { scripts, buildings, residents, horses }) ?? scriptLine(r, scripts)
  // The city they live in, or none (`CONTEXT.md`: Homeless).
  const home =
    r.cityId === null
      ? 'Homeless'
      : (cities.find((c) => c.id === r.cityId)?.name ?? 'a city out of sight')
  // The open order's panel, above the command bar or on a phone under its order (`CommandBar`).
  const openPanel = shown && (
    <ResidentOrderPanel
      card={card}
      shown={shown}
      setPanel={setPanel}
      toFeedNear={toFeedNear}
      downHere={downHere}
    />
  )
  const shownRow = rows.find((a) => a.id === shown)
  const weapon = bestWeapon(r)
  // What the panel's header says beside its title.
  const notes: Partial<Record<ActionId, ReactNode>> = {
    goods: (
      <span className="mono">{carryLine(stockWeight(r.carried), carryCapacity(r, tick))}</span>
    ),
    feed: `${r.carried.food ?? 0} Food in hand`,
    hitch: toHitch && `${toHitch.horses.length} free here`,
    relocate: `from ${home}`,
    rename: 'free, at once',
    walls: 'break or climb',
    attack: weapon ? `fights with a ${GOOD_LABELS[weapon].toLowerCase()}` : 'unarmed',
    work: building && !building.site && MAX_WORKERS[building.kind] !== undefined && (
      <span className="mono">
        {workers} / {MAX_WORKERS[building.kind]} workers
      </span>
    ),
    teach: shown === 'teach' && building && (
      <span className="mono">
        {traineesOf(building, residents, mapSize).length} / {TRAINING_GROUND_MAX_TRAINEES} trainees
      </span>
    ),
    breed:
      shown === 'breed' &&
      building &&
      `${horsesIn(horses, building).filter((h) => h.realmId === realmId).length} of yours here`,
  }
  const panelSpec: OrderPanelSpec | undefined =
    tab === 'orders' && shown && openPanel
      ? {
          title:
            shown === 'makeLeader' && makeLeader?.heir
              ? 'Leader and heir'
              : panelTitle(shownRow?.label ?? ''),
          note: notes[shown] || undefined,
          ...(shownRow ? { keyCap: shownRow.key } : {}),
          size: panelSize(shown),
          body: openPanel,
          onClose: () => setPanel(undefined),
        }
      : undefined
  return (
    <CommandBar
      rel={r.owner === realmId ? 'own' : 'alliance'}
      title={r.name}
      badge={r.id === leaderId ? 'Leader' : makeLeader?.heir?.named ? 'Heir' : undefined}
      lines={[
        <strong key="doing">
          {doingLine(r, {
            scripts,
            buildings,
            residents,
            horses,
            cities,
            arrives: arrivesIn?.(r),
            inTheirDay: inTheirDay(r.id),
            tick,
          })}
        </strong>,
        ...(under
          ? [
              <span key="under" className="muted">
                {under}
              </span>,
            ]
          : []),
      ]}
      head={
        <>
          <div className="vitals">
            <Meter
              label="Health"
              value={`${Math.round(r.health)} / ${MAX_HEALTH}`}
              share={r.health / MAX_HEALTH}
            />
            <Meter
              label="Hunger"
              value={r.hunger / MAX_HUNGER < 0.25 ? 'hungry' : `${pct(r.hunger / MAX_HUNGER)} fed`}
              share={r.hunger / MAX_HUNGER}
            />
          </div>
          <div className="carried-line">
            <GoodsGrid label="Carried" {...carriedItems(r.carried)} />
            <span className="mono">
              {carryLine(stockWeight(r.carried), carryCapacity(r, tick))}
            </span>
          </div>
          <div className="sel-line muted">{equipmentLine(r.equipped, r.condition)}</div>
          {ridden && <div className="sel-line">{ridden}</div>}
        </>
      }
      onClose={onClose}
      collapsed={collapsed}
      tall={tab === 'queue'}
      tabs={
        <div className="tabs sel-tabs" role="tablist" aria-label="Card">
          {CARD_TABS.map((t) => (
            <button
              type="button"
              className="tab"
              key={t}
              role="tab"
              aria-selected={tab === t}
              onClick={() => onSections({ ...sections, tab: t })}
            >
              {CARD_TAB_LABELS[t]}
            </button>
          ))}
        </div>
      }
      panel={panelSpec}
      status={
        (orderError || tab === 'orders') && (
          <p className="muted small" role="status">
            {orderError
              ? `Order turned down: ${orderError}`
              : isDown(r)
                ? `${DOWN_NO_ORDERS}.`
                : walkHint(touch)}
          </p>
        )
      }
    >
      {tab === 'orders' && (
        <OrderGrid
          groups={rowGroups(rows, orderGroupOf)}
          open={shown}
          onAction={act}
          panel={panelSpec}
          beside={(a) => {
            const task = ROW_TASKS[a.id]
            return (
              task && (
                <CustomiseButton
                  order={taskStart(task)}
                  of={a.label}
                  disabled={a.disabled}
                  give={() => act(a)}
                  small
                />
              )
            )
          }}
        />
      )}
      {tab === 'queue' && (
        <ResidentPlanner
          queue={r.queue}
          doing={doingLine(r, {
            scripts,
            buildings,
            residents,
            horses,
            cities,
            arrives: arrivesIn?.(r),
            inTheirDay: inTheirDay(r.id),
          })}
          queuePlan={queuePlan}
          onPlanQueue={onPlanQueue}
          onGivePlan={onGivePlan}
          onEditQueue={onEditQueue}
          onDraftQueue={onDraftQueue}
          addStep={addStep}
          scripts={scripts}
          buildings={buildings}
          lastSeen={lastSeen}
          waypoints={waypoints}
          cities={cities}
          realm={realmId}
        />
      )}
      {tab === 'script' && (
        <div className="script-tab">
          <div className="script-col">
            <section className="sec script-runs" aria-label="Script they run">
              {r.script ? (
                <>
                  <TaskScript
                    scriptId={r.script.scriptId}
                    scripts={scripts}
                    onEdit={onEditScript}
                  />
                  {scriptRun}
                </>
              ) : (
                <>
                  <p className="muted small">Runs no script.</p>
                  {actions.some((a) => a.id === 'script') && (
                    <div className="order-buttons">
                      <button
                        type="button"
                        className="btn sm"
                        onClick={() => onSections({ ...sections, tab: 'orders', panel: 'script' })}
                      >
                        Run script…
                      </button>
                    </div>
                  )}
                </>
              )}
            </section>
            {defenceScript}
            {alarmScript}
          </div>
          {r.script && <div className="script-col">{scriptParams}</div>}
          <div className="script-col">
            {r.script && scriptMemory}
            {scriptLog}
          </div>
        </div>
      )}
      {tab === 'stats' && (
        <div className="stats-tab">
          <section className="sec" aria-label="About them">
            <ul className="sel-facts">
              <li className="b">
                {child ? 'Child' : 'Adult'} · {age} years · {home}
                {r.riding ? ' · on horseback' : ''}
                {r.aboard
                  ? isVesselId(r.aboard)
                    ? ' · aboard a boat'
                    : ' · aboard a carriage'
                  : ''}
              </li>
              {grown && <li>{capitalised(grown)}</li>}
              {family && <li>{family}</li>}
            </ul>
          </section>
          <section className="sec" aria-label="Stats">
            <div className="fx">
              <h3 className="px t16 grow">Stats</h3>
              <span className="small muted">base + trained (cap)</span>
            </div>
            {STAT_NAMES.map((s) => {
              const { base, trained } = r.stats[s]
              const cap = trainedCap(base)
              return (
                <div className="stat" key={s}>
                  <span>{STAT_LABELS[s]}</span>
                  <span className="mt stat-bar" aria-hidden="true">
                    <i className="stat-base" style={{ width: pct(base / STAT_SCALE) }} />
                    <i className="stat-trained" style={{ width: pct(trained / STAT_SCALE) }} />
                    <i className="stat-room" style={{ width: pct((cap - trained) / STAT_SCALE) }} />
                  </span>
                  <span className="mono">{statLine(base, trained, cap)}</span>
                </div>
              )
            })}
            <div className="stat-legend small muted" aria-hidden="true">
              <span>
                <span className="dot stat-base" /> base
              </span>
              <span>
                <span className="dot stat-trained" /> trained
              </span>
              <span>
                <span className="dot stat-room" /> room to the cap
              </span>
            </div>
          </section>
          <section className="sec" aria-label="Skills">
            <h3 className="px t16">Skills</h3>
            <div className="chips">
              {skills.length === 0 && <span className="chip">None yet</span>}
              {skills.map((s) => (
                <span className="chip" key={s}>
                  {SKILL_LABELS[s]}{' '}
                  <span className="mono accent">{Math.floor(r.skills[s]! * 10) / 10}</span>
                </span>
              ))}
            </div>
          </section>
        </div>
      )}
      {creative}
    </CommandBar>
  )
}
