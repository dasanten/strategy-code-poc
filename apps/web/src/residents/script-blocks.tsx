import type { ScriptSummary } from '@csp/shared-types'
import {
  defenceChoices,
  alarmChoices,
  runScriptPick,
  rememberedLastScript,
  rememberLastScript,
} from '../script/script-run-view.js'
import { useState } from 'react'
import { CustomiseButton } from '../script/Customise.js'

/**
 * The script a resident runs, such as the default script of the task they were given
 * (`CONTEXT.md`: Default script), with a button to open it in the library.
 */
export function TaskScript({
  scriptId,
  scripts,
  onEdit,
}: {
  scriptId: number
  scripts: ScriptSummary[]
  onEdit: (scriptId: number) => void
}) {
  const script = scripts.find((s) => s.id === scriptId)
  const note = !script?.task ? '' : script.followsDefault ? 'the game’s default' : 'edited by you'
  return (
    <div className="task-script">
      <span className="grow">
        Runs <strong>{script?.name ?? 'a script'}</strong>
        {script && script.activeVersion !== null && ` · version ${script.activeVersion}`}
        {note && <span className="muted small"> · {note}</span>}
      </span>
      <button type="button" className="btn sm" onClick={() => onEdit(scriptId)} disabled={!script}>
        Edit
      </button>
    </div>
  )
}

/**
 * Picks the script a resident runs when struck (`CONTEXT.md`: Defence script): Defend (default)
 * first, then the Player's scripts. For a group, `picked` is the one all of them keep, or
 * undefined while they differ; picking sets it for all of them.
 */
export function DefenceScript({
  picked,
  scripts,
  onPick,
  label = 'Defence script',
}: {
  picked: number | null | undefined
  scripts: readonly ScriptSummary[]
  onPick: (scriptId: number | null) => void
  label?: string
}) {
  const choices = defenceChoices(scripts, picked)
  const value = picked === undefined ? '' : picked === null ? 'defend' : String(picked)
  return (
    <section className="sec script-pick" aria-label="Defence script">
      <label className="fld">
        <span className="lb">Defence script</span>
        <select
          aria-label={label}
          value={value}
          onChange={(e) => onPick(e.target.value === 'defend' ? null : Number(e.target.value))}
        >
          {picked === undefined && (
            <option value="" disabled>
              They differ
            </option>
          )}
          <option value="defend">Defend (default)</option>
          {choices.map((s) => (
            <option key={s.id} value={s.id}>
              {s.name}
            </option>
          ))}
        </select>
      </label>
      <p className="muted small">
        What they run when struck. Once it ends, they go on with what they were doing.
      </p>
    </section>
  )
}

/**
 * Picks what a resident runs when an alarm reaches them (`CONTEXT.md`: Alarm script): Alarm
 * (default) first, then None, then the Player's scripts. For a group, `picked` is the one all of
 * them keep, or undefined while they differ; picking sets it for all of them.
 */
export function AlarmScript({
  picked,
  scripts,
  onPick,
  label = 'Alarm script',
}: {
  picked: number | 'none' | null | undefined
  scripts: readonly ScriptSummary[]
  onPick: (scriptId: number | 'none' | null) => void
  label?: string
}) {
  const choices = alarmChoices(scripts, picked)
  const value = picked === undefined ? '' : picked === null ? 'alarm' : String(picked)
  const pick = (v: string) => onPick(v === 'alarm' ? null : v === 'none' ? 'none' : Number(v))
  return (
    <section className="sec script-pick" aria-label="Alarm script">
      <label className="fld">
        <span className="lb">Alarm script</span>
        <select aria-label={label} value={value} onChange={(e) => pick(e.target.value)}>
          {picked === undefined && (
            <option value="" disabled>
              They differ
            </option>
          )}
          <option value="alarm">Alarm (default)</option>
          <option value="none">None</option>
          {choices.map((s) => (
            <option key={s.id} value={s.id}>
              {s.name}
            </option>
          ))}
        </select>
      </label>
      <p className="muted small">
        What they run when an alarm reaches them at home. Alarm (default) is for the armed. Once it
        ends, they go on with what they were doing.
      </p>
    </section>
  )
}

/**
 * Gives a resident or an army the run-script order with one of the Player's scripts
 * (`CONTEXT.md`: Running a script). Only scripts with an active version can run; any other
 * order ends it. The picker starts on the script they run now or last ran (`runScriptPick`).
 */
export function RunScript({
  script,
  scripts,
  onRunScript,
  label = 'Script to run',
  of,
  customisable = false,
}: {
  /** The script the resident or army runs now, if any. */
  script: { scriptId: number } | undefined
  scripts: ScriptSummary[]
  onRunScript: (scriptId: number) => void
  label?: string
  /** The resident's or army's id, to start on the script they last ran. */
  of?: string
  /** Offers Customise beside it (`CONTEXT.md`: Before it starts); an army's scripts have no form. */
  customisable?: boolean
}) {
  const runnable = scripts.filter((s) => s.activeVersion !== null)
  const [picked, setPicked] = useState<number>()
  const scriptId = runScriptPick(runnable, {
    picked,
    running: script?.scriptId,
    last: of === undefined ? undefined : rememberedLastScript(of),
  })
  const running = script && scripts.find((s) => s.id === script.scriptId)
  return (
    <div className="run-script">
      {script && (
        <div className="small">
          Runs {running ? <strong>{running.name}</strong> : 'a script'}
          {running && ` · version ${running.activeVersion}`}
        </div>
      )}
      {runnable.length === 0 ? (
        <p className="muted small">Save a script without errors in the library to run it here.</p>
      ) : (
        <div className="order-buttons">
          <select
            aria-label={label}
            value={scriptId ?? ''}
            onChange={(e) => setPicked(Number(e.target.value))}
          >
            {scriptId === undefined && (
              <option value="" disabled>
                Pick a script…
              </option>
            )}
            {runnable.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name}
              </option>
            ))}
          </select>
          <button
            type="button"
            disabled={scriptId === undefined}
            onClick={() => {
              if (scriptId === undefined) return
              if (of !== undefined) rememberLastScript(of, scriptId)
              onRunScript(scriptId)
            }}
          >
            Run script
          </button>
          {customisable && scriptId !== undefined && (
            <CustomiseButton
              order={{ kind: 'runScript', scriptId }}
              of="Run script"
              give={() => {
                if (of !== undefined) rememberLastScript(of, scriptId)
                onRunScript(scriptId)
              }}
            />
          )}
        </div>
      )}
    </div>
  )
}
