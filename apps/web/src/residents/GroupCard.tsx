import type {
  Resident,
  ScriptSummary,
  Building,
  Carriage,
  SeenVessel,
  SeenResident,
  City,
  SeenHorse,
  Good,
} from '@csp/shared-types'
import { type ReactNode, useContext, useState, useRef, useEffect } from 'react'
import type { GroupPicking, GroupPickWith, GroupBuildTile } from './picking.js'
import {
  type GroupOrder,
  type GroupSeen,
  groupNumberParams,
  type GroupButton,
  groupRows,
  groupButtonGroup,
} from './group-orders.js'
import type { RelocateChoice } from './relocate-view.js'
import {
  groupCard,
  type GroupTab,
  rememberedTabOf,
  GROUP_TABS,
  rememberTabOf,
  busyAndIdle,
  TAB_LABELS,
  scriptsRun,
} from './residents-view.js'
import { labelled } from './name-labels.js'
import { FEED_UNITS, EQUIP_TICKS } from '@csp/balance'
import { foodParamsHint, NumberField } from '../script/ScriptParams.js'
import {
  useKeptRows,
  useEscapeClosesPanel,
  useInSheet,
  useActionKeys,
  CardTabs,
} from '../screen/SelectionCard.js'
import { type CardAction, rowGroups } from '../screen/selection-view.js'
import { isAt } from '../building/footprint.js'
import { PanelFoot, type OrderPanelSpec, CommandBar, OrderGrid } from '../screen/CommandBar.js'
import { groupSwapChoices } from './equipment-view.js'
import { GoodIcon } from '../ui/GoodsGrid.js'
import { orderableGoods } from '../research/own-research.js'
import { goodLabel } from '../ui/goods-grid.js'
import { GroupRelocateBlock } from './resident-blocks.js'
import { HaulBlock } from './HaulBlock.js'
import { SubjectPicker } from './SubjectPicker.js'
import { GroupBreed } from './horse-blocks.js'
import { horsesIn } from '@csp/lang-wasm'
import { panelTitle, panelSize } from '../screen/order-panel-view.js'
import { BUILDING_NAMES } from '../map/palette.js'
import { CustomiseButton, taskStart } from '../script/Customise.js'
import { BuildMenu } from '../building/BuildMenu.js'
import { GROUP_ROW_TASKS } from './row-tasks.js'
import { doingLine } from './doing-view.js'
import { InTheirDay } from './in-their-day.js'
import { scriptName } from './resident-labels.js'
import { RunScript, DefenceScript, AlarmScript } from './script-blocks.js'
import { groupDefenceScript, groupAlarmScript } from '../script/script-run-view.js'
import { GROUP_HINTS, useTouchScreen } from '../pick/pick-mode.js'
import { walkHint } from './walk-hint.js'

/**
 * The selection card for several of the Player's residents picked at once on the map (ADR 0012;
 * `CONTEXT.md`: Group, Resident card): a header with how many and who, then one open tab. Orders
 * gives each of them the same order, in rows as on a resident card (`groupRows`), each
 * to those who can take it; Queue plans a queue to give them all; Members lists what each is doing,
 * a click picking just that one; Script says what they run and gives them all one.
 */

export function GroupCard({
  residents,
  scripts,
  buildings,
  carriages = [],
  boats = [],
  inSight = [],
  cities,
  arrivesIn,
  horses = [],
  realmId,
  tick,
  picking,
  onPicking,
  buildAt,
  onOrder,
  orderError,
  onPick,
  onClose,
  planner,
  collapsed = false,
  relocate,
  seen = {},
  mapSize,
  creative,
}: {
  residents: Resident[]
  scripts: ScriptSummary[]
  buildings: Building[]
  /**
   * The realm's carriages someone of the group stands on, with how many more passengers fit on
   * each, to board (`CONTEXT.md`: Passenger).
   */
  carriages?: { carriage: Pick<Carriage, 'id' | 'x' | 'y' | 'realmId' | 'cityId'>; seats: number }[]
  /**
   * The realm's boats someone of the group stands beside, with how many more passengers fit in
   * each, to board (`CONTEXT.md`: Beside a vessel).
   */
  boats?: {
    vessel: Pick<SeenVessel, 'id' | 'x' | 'y'> & Partial<Pick<SeenVessel, 'kind' | 'dockedAt'>>
    seats: number
  }[]
  /** Everyone in sight, to say where a passenger's carriage is heading (`doingLine`). */
  inSight?: readonly SeenResident[]
  /** The cities the Player knows, to name where a resident relocates to (`doingLine`). */
  cities?: readonly Pick<City, 'id' | 'name'>[]
  /** About how many ticks until a resident arrives where they walk, ride or drive (`arrivalTicks`). */
  arrivesIn?: (r: Resident) => number | undefined
  /** The queue planner (`GroupPlanner`), on the Queue tab (`CONTEXT.md`: Planning for a group). */
  planner?: ReactNode
  /** Horses in sight, to pick two in a stable where some of them stand to breed. */
  horses?: SeenHorse[]
  /** The Player's realm, whose horses they breed. */
  realmId?: string
  tick?: number
  /** The map is waiting for a tile for one of the group's orders. */
  picking: GroupPicking
  /** Starts (or cancels) picking a tile for the group, with what the order needs besides. */
  onPicking: (picking: GroupPicking, with_?: GroupPickWith) => void
  /** The tile picked to build on: the site there to join, or the kinds that may go there. */
  buildAt: GroupBuildTile | undefined
  /** Gives each resident of the group the order (`CONTEXT.md`: Group). */
  onOrder: (order: GroupOrder) => void
  /** Why the last group order couldn't go out at all, such as no workplace on the tile. */
  orderError: string | undefined
  onPick: (id: string) => void
  onClose: () => void
  /** Shrunk to its head while the map waits for a target (ADR 0012: pick mode). */
  collapsed?: boolean
  /**
   * The realm's cities to relocate the group to (`groupRelocateChoices`) and why they can't be
   * told to at all, if they can't.
   */
  relocate?: { choices: RelocateChoice[]; problem: string | undefined }
  /**
   * The realm's free horses and carriages and the buildings in sight, to tell which orders some
   * of them can take where they stand (`groupRows`).
   */
  seen?: GroupSeen
  /** Tiles along each side of the map. */
  mapSize?: number
  /** The Creative section, for an admin on a creative server (`CreativeGroupMove`). */
  creative?: ReactNode
}) {
  // Two of one name are told apart by age and city (`CONTEXT.md`: Game-given names).
  const card = groupCard(tick === undefined ? residents : labelled(residents, tick, cities))
  const inTheirDay = useContext(InTheirDay)
  const touch = useTouchScreen()
  const [tab, setTab] = useState<GroupTab>(() => rememberedTabOf('group', GROUP_TABS))
  // The order whose panel is open under the rows: what it needs before it goes out.
  const [panel, setPanel] = useState<
    'haul' | 'fetch' | 'breed' | 'teach' | 'relocate' | 'board' | 'feed' | 'equip'
  >()
  const [feedUnits, setFeedUnits] = useState(FEED_UNITS)
  const [good, setGood] = useState<Good>('food')
  const numberParams = groupNumberParams(residents, scripts)
  const foodHint = foodParamsHint(numberParams.map((p) => p.name))
  const showTab = (t: GroupTab) => {
    setTab(t)
    rememberTabOf('group', t)
  }
  // A line's far end is still the line's button.
  const picked = picking === 'roadTo' ? 'roadFrom' : picking === 'wallTo' ? 'wallFrom' : picking
  const toggle = (p: Exclude<GroupPicking, false>, with_?: GroupPickWith) => {
    if (!with_) setPanel(undefined)
    onPicking(picked === p ? false : p, with_)
  }
  // The buttons that start picking a tile on the map, and what for.
  const picks: Partial<Record<GroupButton, Exclude<GroupPicking, false>>> = {
    walk: 'walk',
    drive: 'drive',
    row: 'row',
    work: 'work',
    build: 'build',
    roadTo: 'roadFrom',
    wallTo: 'wallFrom',
    tearDown: 'tearDown',
    storeAt: 'storeAt',
    attack: 'attack',
    climb: 'climb',
  }
  // The orders that go out as they are.
  const at_once: Partial<Record<GroupButton, GroupOrder>> = {
    stop: { kind: 'stop' },
    mount: { kind: 'mount' },
    dismount: { kind: 'dismount' },
    feedStable: { kind: 'feedStable' },
    train: { kind: 'train' },
    explore: { kind: 'explore' },
    gather: { kind: 'gather' },
    store: { kind: 'store' },
    drop: { kind: 'drop' },
    getOff: { kind: 'getOff' },
    unhitch: { kind: 'unhitch' },
  }
  const { actions, missing } = groupRows({
    residents,
    tick: tick ?? 0,
    size: mapSize ?? 0,
    seen,
    carriages: carriages.length,
    boats: boats.length,
    relocateProblem: relocate ? relocate.problem : 'your realm has no other city',
  })
  // Each row keeps its slot while the card is open (ADR 0019); a row picking a tile shows it.
  const rows = useKeptRows(actions, missing, groupButtonGroup).map((a) => {
    const p = picks[a.id]
    return p && picked === p ? { ...a, active: true as const } : a
  })
  const shown = actions.some((a) => a.id === panel) ? panel : undefined
  // The block opens under the orders, out of sight on all but the tallest card.
  const buildBlock = useRef<HTMLElement>(null)
  useEffect(() => {
    buildBlock.current?.scrollIntoView({ block: 'nearest' })
  }, [buildAt?.x, buildAt?.y, picking])
  const closePanel = () => {
    setPanel(undefined)
    if (buildAt) onPicking(false)
  }
  useEscapeClosesPanel(
    tab === 'orders' && (shown !== undefined || (!!buildAt && !picking)),
    closePanel,
  )
  const phone = useInSheet()
  const act = (a: CardAction<GroupButton>) => {
    if (tab !== 'orders' && a.id !== 'script') showTab('orders')
    // With one carriage or boat to board they board that; with several, or a ship (as crew or as
    // passengers, `CONTEXT.md`: Crew), a panel lists them.
    const ship = boats.some((b) => b.vessel.kind === 'ship')
    if (a.id === 'board' && carriages.length + boats.length === 1 && !ship) {
      if (boats[0]) return onOrder({ kind: 'boardBoat', ...boats[0] })
      const { carriage, seats } = carriages[0]!
      return onOrder({ kind: 'board', carriage, seats })
    }
    const p = picks[a.id]
    if (p) return toggle(p)
    const order = at_once[a.id]
    if (order) return onOrder(order)
    if (a.id === 'script') return showTab('script')
    const opens = a.id as NonNullable<typeof panel>
    onPicking(false)
    setPanel(shown === opens ? undefined : opens)
  }
  useActionKeys(rows, act)
  // The finished stables some of them stand in, to breed horses in.
  const stables = buildings.filter(
    (b) => b.kind === 'stable' && !b.site && residents.some((r) => isAt(r, b)),
  )
  const { busy, idle } = busyAndIdle(residents)
  // The open order's panel, above the command bar or on a phone under its order (`CommandBar`).
  const openPanel = shown && (
    <>
      {shown === 'board' && (
        <section className="inspector-block" aria-label="Board carriage">
          <div className="opanel-choices">
            {carriages.map(({ carriage, seats }) => (
              <button
                type="button"
                key={carriage.id}
                onClick={() => {
                  setPanel(undefined)
                  onOrder({ kind: 'board', carriage, seats })
                }}
              >
                Board at {carriage.x}, {carriage.y}
              </button>
            ))}
            {boats.flatMap(({ vessel, seats }) => {
              const board = (asCrew: boolean, label: string) => (
                <button
                  type="button"
                  key={`${vessel.id}-${asCrew}`}
                  onClick={() => {
                    setPanel(undefined)
                    onOrder({ kind: 'boardBoat', vessel, seats, ...(asCrew ? { asCrew } : {}) })
                  }}
                >
                  {label}
                </button>
              )
              const at = `${vessel.x}, ${vessel.y}`
              return vessel.kind === 'ship'
                ? [board(true, `Crew the ship at ${at}`), board(false, `Board the ship at ${at}`)]
                : [board(false, `Board the boat at ${at}`)]
            })}
          </div>
          <p className="muted small">
            Those standing on the carriage, or beside the boat, board it, until it is full; a ship's
            from the haven it is docked at, as its crew (who take no room) or as passengers.
          </p>
        </section>
      )}
      {shown === 'feed' && (
        <section className="inspector-block" aria-label="Feed">
          <PanelFoot>
            <label className="opanel-units">
              Units each
              <input
                className="amount mono"
                type="number"
                min={1}
                step={1}
                value={feedUnits}
                aria-label="Units of Food each"
                onChange={(e) => setFeedUnits(Number(e.target.value))}
              />
            </label>
            <button
              type="button"
              className="primary"
              disabled={!Number.isInteger(feedUnits) || feedUnits < 1}
              onClick={() => {
                setPanel(undefined)
                onOrder({ kind: 'feed', units: feedUnits })
              }}
            >
              Feed
            </button>
          </PanelFoot>
          {(!Number.isInteger(feedUnits) || feedUnits < 1) && (
            <span className="muted small">Units: a whole number, 1 or more.</span>
          )}
          <p className="muted small">
            Each with Food in hand next to someone Down or a horse that isn’t full feeds them, one
            for each: someone Down eats a unit at once and wakes at low health, a horse eats until
            it is full.
          </p>
        </section>
      )}
      {shown === 'equip' && (
        <section className="inspector-block" aria-label="Equip">
          <div className="opanel-choices">
            {groupSwapChoices(residents).map((c) => (
              <button
                key={c.good}
                type="button"
                onClick={() => {
                  setPanel(undefined)
                  onOrder({ kind: 'equip', good: c.good })
                }}
              >
                <GoodIcon good={c.good} />
                {c.label}
              </button>
            ))}
          </div>
          <p className="muted small">
            Each who carries it puts it on in its slot, the one there staying carried. It takes{' '}
            {EQUIP_TICKS} s, and they strike no blows meanwhile.
          </p>
        </section>
      )}
      {shown === 'fetch' && (
        <section className="inspector-block" aria-label="Fetch">
          <label className="fld">
            <span className="lb">Good</span>
            <select
              aria-label="Good to fetch"
              value={good}
              onChange={(e) => setGood(e.target.value as Good)}
            >
              {orderableGoods().map((g) => (
                <option key={g} value={g}>
                  {goodLabel(g)}
                </option>
              ))}
            </select>
          </label>
          <PanelFoot>
            <button
              type="button"
              className="primary"
              onClick={() => onOrder({ kind: 'fetch', good })}
            >
              Fetch
            </button>
            <button
              type="button"
              aria-pressed={picking === 'fetchFrom'}
              onClick={() => toggle('fetchFrom', { good })}
            >
              Fetch from…
            </button>
          </PanelFoot>
          <p className="muted small">
            Each fetches as much as fits from the nearest storage or carriage holding it, or from
            the storage, stable or carriage picked on the map.
          </p>
        </section>
      )}
      {shown === 'relocate' && (
        <GroupRelocateBlock
          count={residents.length}
          choices={relocate?.choices ?? []}
          problem={relocate ? relocate.problem : 'your realm has no other city'}
          onRelocate={(cityId) => {
            setPanel(undefined)
            onOrder({ kind: 'relocate', cityId })
          }}
        />
      )}
      {shown === 'haul' && (
        <HaulBlock
          adult
          onRoute={false}
          picking={picking === 'haul'}
          onHaulTo={(haul) => toggle('haul', { haul })}
        />
      )}
      {shown === 'teach' && (
        <section className="inspector-block" aria-label="Teach">
          <SubjectPicker action="Teach" onPick={(subject) => onOrder({ kind: 'teach', subject })} />
          <p className="muted small">
            The first of them on each training ground teaches it there; one teacher per ground.
          </p>
        </section>
      )}
      {shown === 'breed' && (
        <section className="inspector-block" aria-label="Breed horses">
          {stables.length === 0 && (
            <p className="muted small">None of them stands in a finished stable.</p>
          )}
          {stables.map((s) => (
            <GroupBreed
              key={s.id}
              stable={s}
              horses={horsesIn(horses, s).filter((h) => h.realmId === realmId)}
              tick={tick ?? 0}
              onBreed={(horseIds) => onOrder({ kind: 'breed', stable: s, horseIds })}
            />
          ))}
          <p className="muted small">
            One of them standing there who isn’t breeding yet tends the two; pick two more for the
            next one.
          </p>
        </section>
      )}
    </>
  )
  const shownRow = rows.find((a) => a.id === shown)
  // The open order's panel as the shell shows it (`OrderPanel`).
  const shownSpec: OrderPanelSpec | undefined =
    shown && openPanel
      ? {
          title: panelTitle(shownRow?.label ?? ''),
          ...(shownRow ? { keyCap: shownRow.key } : {}),
          size: panelSize(shown),
          body: openPanel,
          onClose: closePanel,
        }
      : undefined
  // Build's tile picked: its menu opens where an order's panel does (`CommandBar`).
  const buildPanel = tab === 'orders' && buildAt && !picking && (
    <section className="inspector-block" aria-label="Build" ref={buildBlock}>
      {buildAt.site ? (
        <PanelFoot>
          <button
            type="button"
            className="primary"
            onClick={() =>
              onOrder({
                kind: 'build',
                building: buildAt.site!.kind,
                at: { x: buildAt.site!.x, y: buildAt.site!.y },
                ...(buildAt.site!.material === 'stone' ? { material: 'stone' as const } : {}),
              })
            }
          >
            All help build the {BUILDING_NAMES[buildAt.site.kind].toLowerCase()}
          </button>
          <CustomiseButton
            order={taskStart('build')}
            of="Build"
            give={() =>
              onOrder({
                kind: 'build',
                building: buildAt.site!.kind,
                at: { x: buildAt.site!.x, y: buildAt.site!.y },
                ...(buildAt.site!.material === 'stone' ? { material: 'stone' as const } : {}),
              })
            }
          />
        </PanelFoot>
      ) : (
        <BuildMenu
          // Another tile starts with nothing tapped.
          key={`${buildAt.x},${buildAt.y}`}
          node={buildAt.node}
          terrain={buildAt.terrain}
          buildProblem={buildAt.problem}
          onBuild={(kind, material) =>
            onOrder({
              kind: 'build',
              building: kind,
              at: { x: buildAt.x, y: buildAt.y },
              ...(material ? { material } : {}),
            })
          }
        />
      )}
      <p className="muted small">
        Each walks there; the first lays out the site and the others join it.
      </p>
    </section>
  )
  return (
    <CommandBar
      rel="own"
      title={card.title}
      lines={[
        card.names,
        <strong key="doing">{busy === 0 ? 'All idle' : `${busy} busy, ${idle} idle`}</strong>,
      ]}
      onClose={onClose}
      collapsed={collapsed}
      tall={tab === 'queue'}
      tabs={<CardTabs tabs={GROUP_TABS} labels={TAB_LABELS} tab={tab} onTab={showTab} />}
      panel={
        tab === 'orders' && ((shown && openPanel) || buildPanel)
          ? {
              ...(buildPanel
                ? {
                    title: 'Build',
                    note: `at ${buildAt!.x}, ${buildAt!.y}`,
                    size: panelSize('build'),
                  }
                : (shownSpec ?? { title: '' })),
              body: (
                <>
                  {shown && openPanel}
                  {buildPanel}
                </>
              ),
              onClose: closePanel,
            }
          : undefined
      }
      status={
        (orderError || picking || tab === 'orders') && (
          <p className="muted small" role="status">
            {orderError
              ? `Order turned down: ${orderError}`
              : picking
                ? `${GROUP_PICKING_HINTS[picking]} Tap a tile on the map.`
                : walkHint(touch, true)}
          </p>
        )
      }
    >
      {tab === 'orders' && (
        <OrderGrid
          groups={rowGroups(rows, groupButtonGroup)}
          open={shown}
          onAction={act}
          panel={shownSpec}
          beside={(a) => {
            const task = GROUP_ROW_TASKS[a.id]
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
      {phone && buildPanel}
      {tab === 'queue' && planner}
      {tab === 'members' && (
        <ul className="sel-facts sel-group" aria-label="Selected residents">
          {card.rows.map((r) => (
            <li key={r.id}>
              <button type="button" onClick={() => onPick(r.id)}>
                <strong>{r.name}</strong> ·{' '}
                {doingLine(r, {
                  scripts,
                  buildings,
                  residents: inSight,
                  horses,
                  cities,
                  arrives: arrivesIn?.(r),
                  inTheirDay: inTheirDay(r.id),
                })}
              </button>
            </li>
          ))}
          {card.more > 0 && <li>and {card.more} more</li>}
        </ul>
      )}
      {tab === 'script' && (
        <div className="script-tab">
          <div className="script-col">
            <section className="sec script-runs" aria-label="Run script">
              <ul className="sel-facts" aria-label="Scripts they run">
                {scriptsRun(residents.map((r) => scriptName(r, scripts))).map((l) => (
                  <li key={l}>{l}</li>
                ))}
              </ul>
              <RunScript
                script={undefined}
                scripts={scripts}
                label="Script for all of them to run"
                customisable
                onRunScript={(scriptId) => onOrder({ kind: 'runScript', scriptId })}
              />
            </section>
          </div>
          <div className="script-col">
            <DefenceScript
              picked={groupDefenceScript(residents)}
              scripts={scripts}
              label="Defence script for all of them"
              onPick={(scriptId) => onOrder({ kind: 'setDefenceScript', scriptId })}
            />
            <AlarmScript
              picked={groupAlarmScript(residents)}
              scripts={scripts}
              label="Alarm script for all of them"
              onPick={(scriptId) => onOrder({ kind: 'setAlarmScript', scriptId })}
            />
          </div>
          {numberParams.length > 0 && (
            <div className="script-col">
              <section className="sec" aria-label="Script params">
                <div className="script-params">
                  <h3 className="px t16">Params</h3>
                  {numberParams.map(({ name, scriptIds, default: fallback }) => (
                    <div key={name} className="script-param">
                      <span className="script-param-name">
                        <strong className="mono">{name}</strong>{' '}
                        <span className="chip">number</span>
                      </span>
                      <span className="buttons">
                        <NumberField
                          name={name}
                          value={undefined}
                          fallback={fallback}
                          onSet={(v) =>
                            onOrder({ kind: 'setNumber', name, value: v ?? null, scriptIds })
                          }
                        />
                        <button
                          type="button"
                          className="btn sm"
                          onClick={() =>
                            onOrder({ kind: 'setNumber', name, value: null, scriptIds })
                          }
                        >
                          Clear
                        </button>
                      </span>
                    </div>
                  ))}
                </div>
                <p className="muted small">
                  Sets it for each one running a script with it. Type a number and press Enter.
                </p>
                {foodHint && <p className="muted small">{foodHint}</p>}
              </section>
            </div>
          )}
        </div>
      )}
      {creative}
    </CommandBar>
  )
}

/** What picking a tile does for a group, said while the map waits for it. */
const GROUP_PICKING_HINTS: Record<Exclude<GroupPicking, false>, string> = {
  ...GROUP_HINTS,
  build: 'Where to build, or a site to join.',
}
