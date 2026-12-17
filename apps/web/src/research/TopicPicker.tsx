import type { Topic } from '@csp/shared-types'
import { useState } from 'react'
import { topicLabel } from './research-view.js'

/**
 * Picks the topic an Academy's scholars research (`docs/context/research.md`: One topic per
 * Academy) among `topics`, and gives it with the button `action` names. `current`, the
 * Academy's topic now, is offered first as "keep"; with no topic left to pick it only keeps it.
 */
export function TopicPicker({
  action,
  topics,
  current,
  onPick,
}: {
  action: string
  topics: readonly Topic[]
  current: Topic | null
  /** The topic picked; undefined keeps the Academy's topic as it is. */
  onPick: (topic: Topic | undefined) => void
}) {
  const keep = current ? `Keep ${topicLabel(current)}` : undefined
  const [topic, setTopic] = useState<Topic | ''>(current ? '' : (topics[0] ?? ''))
  const none = !current && topics.length === 0
  return (
    <div className="order-buttons subject-pick">
      <select
        aria-label="Topic to research"
        value={topic}
        disabled={none}
        onChange={(e) => setTopic(e.target.value as Topic | '')}
      >
        {keep && <option value="">{keep}</option>}
        {topics
          .filter((t) => t !== current)
          .map((t) => (
            <option key={t} value={t}>
              {topicLabel(t)}
            </option>
          ))}
      </select>
      <button
        type="button"
        className="primary"
        disabled={none}
        onClick={() => onPick(topic === '' ? undefined : topic)}
      >
        {action}
      </button>
      {none && <p className="muted small">Your realm knows every topic it can research.</p>}
    </div>
  )
}
