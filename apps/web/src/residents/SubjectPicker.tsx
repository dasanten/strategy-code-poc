import { type TrainingSubject, STAT_NAMES } from '@csp/shared-types'
import { useState } from 'react'
import { STAT_LABELS, SKILL_LABELS } from './resident-labels.js'
import { SKILL_NAMES } from '../world/world.js'

/**
 * Picks a subject to teach, a stat or a skill (`CONTEXT.md`: Training ground), and gives it with
 * the button `action` names.
 */
export function SubjectPicker({
  action,
  onPick,
  picked,
  disabled = false,
}: {
  action: string
  onPick: (subject: TrainingSubject) => void
  /** The subject chosen to start with, such as what they teach now. */
  picked?: TrainingSubject
  disabled?: boolean
}) {
  const [subject, setSubject] = useState<TrainingSubject>(picked ?? 'strength')
  return (
    <div className="order-buttons subject-pick">
      <select
        aria-label="Subject to teach"
        value={subject}
        disabled={disabled}
        onChange={(e) => setSubject(e.target.value as TrainingSubject)}
      >
        <optgroup label="Stats">
          {STAT_NAMES.map((s) => (
            <option key={s} value={s}>
              {STAT_LABELS[s]}
            </option>
          ))}
        </optgroup>
        <optgroup label="Skills">
          {SKILL_NAMES.map((s) => (
            <option key={s} value={s}>
              {SKILL_LABELS[s]}
            </option>
          ))}
        </optgroup>
      </select>
      <button type="button" className="primary" disabled={disabled} onClick={() => onPick(subject)}>
        {action}
      </button>
    </div>
  )
}
