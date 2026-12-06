import {
  Fragment,
  createContext,
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type FormEvent,
  type ReactNode,
} from 'react'
import { createPortal } from 'react-dom'
import { FEED_UNITS } from '@csp/balance'
import { ART_FILES } from '../map/art.js'
import { relationshipClass, type Relationship } from '../ui/theme.js'
import {
  actionForKey,
  feedTargetLabel,
  keepRows,
  type CardAction,
  type OrderGroup,
} from './selection-view.js'
import { orderTone } from './order-panel-view.js'
import { SHEET_OPENS_AT, nextSheet, snapSheet, stepSheet, type SheetHeight } from './sheet-view.js'

/**
 * A card in the dock (ADR 0044, `CONTEXT.md`: Screen): a tile card, the who-list or a realm order
 * card (the army card in the Armies tab too). A wood header bar with the owner's relationship
 * colour as a square, the icon of what it is, the title and close; under it the lines, `head`,
 * then the actions that fit as rows with their keys.
 */
export function SelectionCard({
  rel,
  icon,
  title,
  badge,
  lines,
  head,
  onClose,
  collapsed = false,
  children,
}: {
  rel: Relationship | undefined
  /** An SVG from the map's art registry, drawn in the relationship colour. */
  icon?: string
  title: string
  badge?: string
  lines: ReactNode[]
  /** More of the header under the title, such as a resident's health and hunger. */
  head?: ReactNode
  onClose: () => void
  /** Shrunk to its header while the map waits for a target (ADR 0012: pick mode). */
  collapsed?: boolean
  children: ReactNode
}) {
  const peek = useContext(SheetPeek)
  // How tall the card was before it shrank: while shrunk, the room it took stays dead, so a click
  // there gives no order by accident (`CONTEXT.md`: Picking a target). A bottom sheet at peek
  // shows the map instead; a tap there only previews.
  const ref = useRef<HTMLElement>(null)
  const tall = useRef(0)
  useLayoutEffect(() => {
    if (!collapsed && !peek && ref.current) tall.current = ref.current.offsetHeight
  })
  const dead = collapsed && !peek && tall.current > 0
  return (
    <aside
      ref={ref}
      className={`inspector pn sel-card${rel ? ` ${relationshipClass(rel)}` : ''}${dead ? ' sel-shrunk' : ''}`}
      aria-label="Selection"
      style={dead ? { minHeight: tall.current } : undefined}
    >
      <div className="hd sel-head">
        {rel && <span className="dot sel-owner" aria-hidden="true" />}
        {icon && ART_FILES[icon] && (
          <span
            className="sel-icon"
            aria-hidden="true"
            // The registry's own SVG source, stroked in currentColor.
            dangerouslySetInnerHTML={{ __html: ART_FILES[icon].replace('color="#fff"', '') }}
          />
        )}
        <h2 className="sel-title grow">{title}</h2>
        {badge && <span className="chip y">{badge}</span>}
        <button
          type="button"
          className="sel-close btn sm sq"
          aria-label="Close the selection card"
          onClick={onClose}
        >
          ✕
        </button>
      </div>
      <div className="sec sel-body">
        {lines.map((l, i) => (
          <div key={i} className="sel-line">
            {l}
          </div>
        ))}
        {head}
        {!collapsed && !peek && children}
        {dead && <div className="sel-dead" aria-hidden="true" />}
      </div>
    </aside>
  )
}

/** Whether the card is in a bottom sheet dropped to its header, so only the header shows. */
const SheetPeek = createContext(false)

/** Whether the card is in a phone's bottom sheet rather than over a desktop's map. */
const InSheet = createContext(false)

/** Whether the card is in a bottom sheet dropped to its header (`CardSheet`). */
export const useSheetPeek = () => useContext(SheetPeek)

/** Whether the card is in a phone's bottom sheet (`CardSheet`). */
export const useInSheet = () => useContext(InSheet)

/**
 * Whether the card's order keys are off: it is hidden behind the script workshop or the full Residents list (`cardHidden`), or
 * it is the command bar under an open tile card, whose keys win (`CardSheet`'s `keysOff`).
 */
const CardHidden = createContext(false)

const SHEET_LABELS: Record<SheetHeight, string> = {
  peek: 'header only',
  half: 'half the screen',
  full: 'full screen',
}

/** The gap, in pixels, between the command bar and the bottom of the screen (`.game-command`). */
const BAR_GAP = 8

/** How far, in pixels, the handle moves before a press counts as a drag rather than a tap. */
const DRAG_SLOP = 6

/**
 * Where the selection card sits over the map (ADR 0044): on a desktop in the dock on the right
 * (`dock`, a tile card, the who-list, a realm order card), or with `bar` the command bar along
 * the bottom; a bottom sheet on a phone (ADR 0012). The sheet opens at half; dragging its handle
 * moves it between peek (just the header), half and full, and a tap goes one height up. Pick mode
 * drops it to peek, and it comes back to where it was once the target is picked. A hidden card
 * keeps all that until it shows.
 */
export function CardSheet({
  phone,
  pinnedPeek,
  hidden = false,
  bar = false,
  dock,
  keysOff = false,
  children,
}: {
  phone: boolean
  /**
   * The command bar along the bottom on a desktop (`CONTEXT.md`: Screen): a resident's or a
   * group's card. Its height goes to the screen as `--command-h`, so the sidebar stops above it.
   */
  bar?: boolean
  /**
   * The dock on the right (`Dock`), which a card without `bar` goes into on a desktop; null until
   * it is mounted, when the card shows top right on its own.
   */
  dock?: HTMLElement | null
  /** Its order keys off, as under an open tile card, whose keys win; its buttons still work. */
  keysOff?: boolean
  /** Held at peek while the map waits for a target for this card. */
  pinnedPeek: boolean
  /** Hidden behind the script workshop or the full Residents list (`cardHidden`). */
  hidden?: boolean
  children: ReactNode
}) {
  const [height, setHeight] = useState<SheetHeight>(SHEET_OPENS_AT)
  // The sheet's height in pixels while its handle is dragged.
  const [dragged, setDragged] = useState<number>()
  const press = useRef<{ y: number; from: number; moved: boolean }>(undefined)
  const ref = useRef<HTMLDivElement>(null)
  // The map's buttons and readout sit above the sheet: its height goes to the screen as `--sheet-h`.
  // The command bar's, with the gap under it, goes as `--command-h` for the sidebar to stop above.
  const measured = phone ? '--sheet-h' : bar ? '--command-h' : undefined
  useEffect(() => {
    const sheet = ref.current
    const screen = sheet?.parentElement
    if (!sheet || !screen || !measured) return
    const observer = new ResizeObserver(() => {
      const tall = sheet.offsetHeight
      screen.style.setProperty(measured, `${tall > 0 && !phone ? tall + BAR_GAP : tall}px`)
    })
    observer.observe(sheet)
    return () => {
      observer.disconnect()
      screen.style.removeProperty(measured)
    }
  }, [phone, measured])
  if (!phone) {
    const card = (
      <div ref={ref} className={bar ? 'game-command' : 'game-selection'} hidden={hidden}>
        <CardHidden.Provider value={hidden || keysOff}>{children}</CardHidden.Provider>
      </div>
    )
    return !bar && dock ? createPortal(card, dock) : card
  }
  const shown = pinnedPeek ? 'peek' : height
  const screen = () => ref.current?.parentElement?.clientHeight ?? window.innerHeight
  const settle = (to: SheetHeight) => {
    setHeight(to)
    setDragged(undefined)
  }
  return (
    <div
      ref={ref}
      className={`game-selection sheet sheet-${dragged === undefined ? shown : 'dragged'}`}
      style={dragged === undefined ? undefined : { height: dragged }}
      hidden={hidden}
    >
      <button
        type="button"
        className="sheet-handle"
        aria-label={`Card height: ${SHEET_LABELS[shown]}. Drag or tap to change it.`}
        disabled={pinnedPeek}
        onPointerDown={(e) => {
          if (e.button !== 0) return
          e.currentTarget.setPointerCapture(e.pointerId)
          press.current = {
            y: e.clientY,
            from: ref.current?.getBoundingClientRect().height ?? 0,
            moved: false,
          }
        }}
        onPointerMove={(e) => {
          const p = press.current
          if (!p) return
          const dy = e.clientY - p.y
          if (!p.moved && Math.abs(dy) < DRAG_SLOP) return
          p.moved = true
          setDragged(Math.max(0, Math.min(screen(), p.from - dy)))
        }}
        onPointerUp={(e) => {
          const p = press.current
          if (!p?.moved) return
          settle(snapSheet(p.from - (e.clientY - p.y), screen()))
        }}
        onPointerCancel={() => {
          press.current = undefined
          setDragged(undefined)
        }}
        onClick={() => {
          // A drag ends in a click too; only a press that stayed put is a tap.
          const moved = press.current?.moved
          press.current = undefined
          if (!moved) settle(nextSheet(shown))
        }}
        onKeyDown={(e) => {
          if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return
          e.preventDefault()
          settle(stepSheet(shown, e.key === 'ArrowUp'))
        }}
      >
        <span aria-hidden="true" />
      </button>
      <SheetPeek.Provider value={dragged === undefined && shown === 'peek'}>
        <InSheet.Provider value={true}>
          <CardHidden.Provider value={hidden || keysOff}>{children}</CardHidden.Provider>
        </InSheet.Provider>
      </SheetPeek.Provider>
    </div>
  )
}

/** The tabs under a card's header (ADR 0012): one open at a time. */
export function CardTabs<T extends string>({
  tabs,
  labels,
  tab,
  onTab,
}: {
  tabs: readonly T[]
  labels: Record<T, string>
  tab: T
  onTab: (tab: T) => void
}) {
  return (
    <div className="tabs sel-tabs" role="tablist" aria-label="Card">
      {tabs.map((t) => (
        <button
          type="button"
          key={t}
          className="tab"
          role="tab"
          aria-selected={tab === t}
          onClick={() => onTab(t)}
        >
          {labels[t]}
        </button>
      ))}
    </div>
  )
}

/**
 * The card's actions as rows, each with its key; a row that opens a panel shows it pressed, and
 * `panel` opens right under it, scrolled into view when it opens. Each row is a button named by
 * its label, a greyed row's reason its description. With `grid` they are the command bar's order
 * buttons instead (`OrderGrid`), two to a row when `grid.wide`, the key cap after the label.
 */
export function ActionRows<Id extends string>({
  actions,
  open,
  onAction,
  label = 'Actions',
  keys = true,
  panel,
  beside,
  grid,
}: {
  actions: CardAction<Id>[]
  /** The action whose panel is open, if any. */
  open: string | undefined
  onAction: (a: CardAction<Id>) => void
  label?: string
  /** Whether the rows run on their keys; off where the card listens for all its actions itself. */
  keys?: boolean
  /** The open action's panel, shown under its row. */
  panel?: ReactNode
  /** A control beside a row, such as its Customise button. */
  beside?: (a: CardAction<Id>) => ReactNode
  /** The command bar's grid of order buttons (`OrderGrid`), two to a row when wide. */
  grid?: { wide: boolean }
}) {
  useActionKeys(keys ? actions : [], onAction)
  const ids = useId()
  return (
    <div
      className={grid ? `cmd-grid og${grid.wide ? ' og2' : ''}` : 'sel-actions'}
      role="group"
      aria-label={label}
    >
      {actions.map((a) => {
        const on = a.active || (a.opens && open === a.id)
        const why = `${ids}-${a.id}`
        const tone = orderTone(a.id)
        return (
          <Fragment key={a.id}>
            <div className={grid ? 'cmd-order' : 'sel-action'}>
              <button
                type="button"
                className={
                  grid
                    ? `btn sm fill${on ? ' on' : ''}${tone ? ` ${tone}` : ''}`
                    : `${on ? 'on' : ''}${tone ? ` btn ${tone}` : ''}`.trim()
                }
                aria-label={a.label}
                aria-describedby={a.reason ? why : undefined}
                aria-pressed={a.opens || a.active !== undefined ? !!on : undefined}
                aria-expanded={a.opens ? open === a.id : undefined}
                aria-keyshortcuts={a.key}
                disabled={a.disabled}
                onClick={() => onAction(a)}
              >
                <kbd>{a.key}</kbd>
                <span className={grid ? 'cmd-label' : undefined}>
                  {a.label}
                  {a.reason && (
                    <span className="sel-reason" id={why}>
                      {a.reason}
                    </span>
                  )}
                </span>
                {a.opens && (
                  <span className="sel-more" aria-hidden="true">
                    {on ? '▾' : '▸'}
                  </span>
                )}
              </button>
              {beside?.(a)}
            </div>
            {a.opens && open === a.id && panel && <PanelUnder>{panel}</PanelUnder>}
          </Fragment>
        )
      })}
    </div>
  )
}

/** An order's panel under the row that opened it, scrolled into view as it opens. */
function PanelUnder({ children }: { children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null)
  useEffect(() => {
    ref.current?.scrollIntoView?.({ block: 'nearest', behavior: 'smooth' })
  }, [])
  return (
    <div className="sel-panel-under" ref={ref}>
      {children}
    </div>
  )
}

/**
 * The rows a card shows while it stays open (`keepRows`, ADR 0019): each keeps its slot until
 * the card goes, so a card for something else picked starts sorted afresh.
 */
export function useKeptRows<Id extends string>(
  fresh: readonly CardAction<Id>[],
  missing: Partial<Record<Id, string>>,
  groupOf: (id: Id) => OrderGroup,
): CardAction<Id>[] {
  const kept = useRef<CardAction<Id>[]>(undefined)
  // Keeping the rows again from what it kept gives the same rows, however often React renders.
  const rows = keepRows(kept.current, fresh, missing, groupOf)
  kept.current = rows
  return rows
}

/**
 * What closes each panel open on the shown card, the one opened last at the end, which the
 * game's Escape calls before it leaves the card (`escapeStep`). With a tile card open beside the
 * command bar, the panel opened last on either closes first.
 */
const openPanels = new Set<() => void>()

/** Lets Escape close a card's panel while it is open (`closeOpenPanel`). */
export function useEscapeClosesPanel(open: boolean, close: () => void) {
  const latest = useRef(close)
  latest.current = close
  useEffect(() => {
    if (!open) return
    const closer = () => latest.current()
    openPanels.add(closer)
    return () => void openPanels.delete(closer)
  }, [open])
}

/** Whether a panel is open on the shown card (`useEscapeClosesPanel`). */
export const panelOpen = () => openPanels.size > 0

/** Closes the panel opened last on the shown card, if one is open. */
export const closeOpenPanel = () => [...openPanels].at(-1)?.()

/**
 * Runs an action on its key, unless the Player is typing somewhere or holds a modifier, or the
 * card is hidden.
 */
export function useActionKeys<Id extends string>(
  actions: readonly CardAction<Id>[],
  onAction: (a: CardAction<Id>) => void,
) {
  const hidden = useContext(CardHidden)
  const latest = useRef({ actions, onAction, hidden })
  latest.current = { actions, onAction, hidden }
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (latest.current.hidden) return
      if (e.ctrlKey || e.metaKey || e.altKey || e.repeat) return
      const typing =
        e.target instanceof Element && e.target.closest('input, textarea, select, .cm-editor')
      if (typing) return
      const a = actionForKey(latest.current.actions, e.key)
      if (!a) return
      e.preventDefault()
      latest.current.onAction(a)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])
}

/**
 * Feeding someone Down or a horse (`CONTEXT.md`: Reviving, Feeding a horse): whom, when there is
 * more than one, and how many units of the Food in the resident's hands to give them.
 */
export function FeedBlock({
  targets,
  food,
  onFeed,
  titled = true,
}: {
  targets: { id: string; name: string; horse?: true; down?: true }[]
  /** The Food in the feeding resident's hands. */
  food: number
  onFeed: (targetId: string, units: number) => void
  /** With its own heading; off in an order's panel, whose header says it (`OrderPanel`). */
  titled?: boolean
}) {
  const [targetId, setTargetId] = useState(targets[0]?.id ?? '')
  const [units, setUnits] = useState(Math.max(1, Math.min(FEED_UNITS, food)))
  const target = targets.find((t) => t.id === targetId) ?? targets[0]
  const fine = !!target && Number.isInteger(units) && units >= 1 && units <= food
  function submit(e: FormEvent) {
    e.preventDefault()
    if (fine) onFeed(target.id, units)
  }
  return (
    <section className="inspector-block" aria-label="Feed">
      {titled && (
        <div className="panel-head">
          <h3>Feed</h3>
          <span className="small muted">{food} Food in hand</span>
        </div>
      )}
      <form className="opanel-form" onSubmit={submit}>
        {targets.length > 1 && (
          <select
            aria-label="Whom to feed"
            value={target?.id ?? ''}
            onChange={(e) => setTargetId(e.target.value)}
          >
            {targets.map((t) => (
              <option key={t.id} value={t.id}>
                {feedTargetLabel(t)}
              </option>
            ))}
          </select>
        )}
        <div className="opanel-confirm order-buttons">
          <label className="opanel-units">
            Units
            <input
              className="amount mono"
              type="number"
              min={1}
              max={food}
              step={1}
              value={units}
              aria-label="Units of Food"
              onChange={(e) => setUnits(Number(e.target.value))}
            />
          </label>
          <button type="submit" className="primary" disabled={!fine}>
            {targets.length > 1 ? 'Feed' : `Feed ${target?.name}`}
          </button>
        </div>
        {!fine && (
          <span className="small muted">Units: a whole number from 1 to the {food} in hand.</span>
        )}
        <p className="small muted">
          {target?.horse
            ? 'It eats until it is full, up to that many units, and gets up if it was Down; the rest stays in hand.'
            : 'One unit is eaten at once and wakes them at low health; the rest goes in their hands.'}
        </p>
      </form>
    </section>
  )
}
