import { zealShown } from '../realm/zeal.js'
import type { ControlMode } from '../realm/control-mode.js'

// The controls at the top bar's ends: the Unit | Realm switch, the Zeal meter and the button that
// opens the hidden first-hour card again; part of `Hud.tsx`.

/** The Unit | Realm switch as the top bar gets it (`CONTEXT.md`: Control mode). */
export interface ControlShown {
  mode: ControlMode
  onSwitch: (mode: ControlMode) => void
}

/** The hidden first-hour card, how far along (`2 of 7`), to open again (`CONTEXT.md`: First hour). */
export interface FirstHourShown {
  count: string
  onOpen: () => void
}

/**
 * Opens the hidden first-hour card again (`CONTEXT.md`: First hour), in the top bar and the
 * phone menu; `onBefore` closes the menu first.
 */
export function FirstHourButton({
  count,
  onOpen,
  className,
  onBefore,
}: FirstHourShown & { className: string; onBefore?: () => void }) {
  return (
    <button
      type="button"
      className={`hud-first-hour ${className}`}
      title="Open the first-hour card again"
      onClick={() => {
        onBefore?.()
        onOpen()
      }}
    >
      First hour {count}
    </button>
  )
}

/** The Player's Zeal in the top bar (`CONTEXT.md`: Zeal): how full, and about how long until full. */
export function ZealMeter({ zeal, draining = false }: { zeal: number; draining?: boolean }) {
  const shown = zealShown(zeal, draining)
  return (
    <span className={`hud-zeal${shown.draining ? ' draining' : ''}`} title={shown.title}>
      <span aria-hidden="true">Zeal</span>
      <span
        className="hud-zeal-bar mt bl"
        role="meter"
        aria-label="Zeal"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.floor(shown.share * 100)}
      >
        <span className="hud-zeal-fill" style={{ width: `${shown.share * 100}%` }} />
      </span>
      <span className="mono">{shown.label}</span>
    </span>
  )
}

/**
 * The Unit | Realm switch at the start of the top bar (`CONTEXT.md`: Control mode), on a phone
 * too; Tab flips it as well.
 */
export function ControlSwitch({ mode, onSwitch }: ControlShown) {
  const option = (m: ControlMode, label: string, title: string) => (
    <button
      type="button"
      role="radio"
      aria-checked={mode === m}
      className={mode === m ? 'btn sm on' : 'btn sm dk'}
      title={title}
      onClick={() => onSwitch(m)}
    >
      {label}
    </button>
  )
  return (
    <span className="hud-control" role="radiogroup" aria-label="Control mode (Tab)">
      {option('unit', 'Unit', 'Unit control: pick residents, then say what they do (Tab)')}
      {option('realm', 'Realm', 'Realm control: say what is to be done and where, then who (Tab)')}
      <span className="hud-control-key k" aria-hidden="true">
        Tab
      </span>
    </span>
  )
}
