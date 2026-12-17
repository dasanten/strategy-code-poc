import { useState } from 'react'
import type { FirstHour, FirstHourStep } from '@csp/shared-types'
import { Icon } from '../ui/Icon.js'
import { firstHourView, type PromptKind } from './first-hour.js'

/** A step's way in: a button that shows or opens where it is done. */
export type FirstHourActions = Partial<Record<FirstHourStep, { label: string; run: () => void }>>

/**
 * The first-hour card in the lane, after the first-day card (`CONTEXT.md`: First hour): the steps
 * a new Player otherwise finds on their own, each ticked once the server sees it done in the
 * world. The step in focus (the first still to do, or one pressed) says why it matters and where
 * to click; the others say it on hover. ✕ hides it for now; the top bar opens it again. On a
 * phone it is one line: how far along and the step in focus, which says why and where once
 * pressed.
 */
export function FirstHourCard({
  card,
  actions,
  onHide,
}: {
  card: FirstHour
  actions: FirstHourActions
  onHide: () => void
}) {
  const { steps, next, ticked } = firstHourView(card)
  const [picked, setPicked] = useState<FirstHourStep>()
  const focus = picked && !card.done.includes(picked) ? picked : next
  return (
    <aside className="pn notice first-day first-hour" aria-label="First hour">
      <div className="hd first-day-head">
        <span className="grow">
          First hour ·{' '}
          <span className="first-day-count">
            {ticked} of {steps.length}
          </span>
        </span>
        <button
          type="button"
          className="btn sm sq dk first-day-dismiss"
          aria-label="Hide for now"
          title="Hide for now (the top bar opens it again)"
          onClick={onHide}
        >
          <Icon name="close" size={16} />
        </button>
      </div>
      <div className="notice-text first-day-body">
        <ul>
          {steps.map((s) => {
            const open = s.step === focus
            const action = actions[s.step]
            return (
              <li
                key={s.step}
                className={
                  s.done ? 'done' : open ? (picked === s.step ? 'next picked' : 'next') : undefined
                }
                aria-label={s.done ? `${s.label}: done` : undefined}
              >
                <span className="first-hour-line">
                  <span className={`cb first-day-tick${s.done ? ' on' : ''}`} aria-hidden="true" />{' '}
                  {s.done ? (
                    s.label
                  ) : (
                    <button
                      type="button"
                      className="first-day-show"
                      title={`${s.why} ${s.where}`}
                      aria-expanded={open}
                      onClick={() => setPicked(s.step)}
                    >
                      {s.label}
                    </button>
                  )}
                </span>
                {open && (
                  <span className="first-hour-more small">
                    <span className="first-hour-why">{s.why}</span>
                    <span className="first-hour-where">
                      <span aria-hidden="true">→</span> {s.where}
                      {action && (
                        <>
                          {' '}
                          <button type="button" className="btn sm" onClick={action.run}>
                            {action.label}
                          </button>
                        </>
                      )}
                    </span>
                  </span>
                )}
              </li>
            )
          })}
        </ul>
      </div>
    </aside>
  )
}

/**
 * A gentle prompt after the first day (`CONTEXT.md`: Pairing prompt, Food prompt, Research prompt): one line, a
 * button that does or shows it, and ✕, which puts it away until the next game day at the soonest.
 */
export function PromptNotice({
  kind,
  line,
  action,
  onDismiss,
}: {
  kind: PromptKind
  line: string
  action?: { label: string; run: () => void }
  onDismiss: () => void
}) {
  return (
    <aside className={`pn notice prompt-notice ${kind}-prompt`} role="status">
      <span className="notice-text" title={line}>
        {line}
      </span>
      {action && (
        <button type="button" className="btn sm" onClick={action.run}>
          {action.label}
        </button>
      )}
      <button
        type="button"
        className="btn sm sq"
        aria-label="Not now"
        title="Not now (again tomorrow at the soonest)"
        onClick={onDismiss}
      >
        <Icon name="close" size={16} />
      </button>
    </aside>
  )
}
