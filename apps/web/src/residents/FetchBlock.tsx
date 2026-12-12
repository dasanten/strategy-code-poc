import { useState } from 'react'
import type { Good } from '@csp/shared-types'
import { PanelFoot } from '../screen/CommandBar.js'
import { GOOD_LABELS } from '../ui/goods-grid.js'
import type { FetchChoice } from './fetch-view.js'

/**
 * A single resident's Fetch panel (`CONTEXT.md`: Fetch, Errand): a storage of the realm, nearest
 * first, then one of the goods it holds. Fetched from the card, it is an errand: they go back to
 * what they were doing once it is done.
 */
export function FetchBlock({
  choices,
  onFetch,
}: {
  choices: readonly FetchChoice[]
  onFetch: (storageId: string, good: Good) => void
}) {
  const [storageId, setStorageId] = useState(choices[0]?.id)
  const storage = choices.find((c) => c.id === storageId) ?? choices[0]
  const [picked, setPicked] = useState<Good | undefined>(undefined)
  const good = storage?.goods.find((g) => g.good === picked)?.good ?? storage?.goods[0]?.good
  if (!storage || !good) {
    return (
      <section className="inspector-block" aria-label="Fetch">
        <p className="muted small">No storage of your realm in sight holds goods they can carry.</p>
      </section>
    )
  }
  return (
    <section className="inspector-block" aria-label="Fetch">
      <label className="fld">
        <span className="lb">From</span>
        <select
          aria-label="Storage to fetch from"
          value={storage.id}
          onChange={(e) => setStorageId(e.target.value)}
        >
          {choices.map((c) => (
            <option key={c.id} value={c.id}>
              {c.label}
            </option>
          ))}
        </select>
      </label>
      <label className="fld">
        <span className="lb">Good</span>
        <select
          aria-label="Good to fetch"
          value={good}
          onChange={(e) => setPicked(e.target.value as Good)}
        >
          {storage.goods.map((g) => (
            <option key={g.good} value={g.good}>
              {GOOD_LABELS[g.good]} ({g.amount})
            </option>
          ))}
        </select>
      </label>
      <PanelFoot>
        <button type="button" className="primary" onClick={() => onFetch(storage.id, good)}>
          Fetch
        </button>
      </PanelFoot>
      <p className="muted small">
        They fetch as much as fits and bring it back to where they were, then go back to what they
        were doing.
      </p>
    </section>
  )
}
