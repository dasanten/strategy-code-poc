import type { FirstDay } from '@csp/shared-types'
import { FIRST_DAY_RALLY_TIP, firstDayView } from '../screen/notices-view.js'
import { Icon } from '../ui/Icon.js'
import { WIKI_PATH } from '../wiki/wiki-view.js'
import type { FirstDayPlaces } from './first-day.js'

/**
 * The first-day card in the lane, under the Horse offer (`CONTEXT.md`: First day): a new realm's
 * checklist, each line ticked once the game sees it done, with ✕ to dismiss it for good. A line
 * about something in the starting city shows it there when pressed. On a phone the card is one
 * line: how far along, and the first line still to do.
 */
export function FirstDayCard({
  card,
  places,
  onShow,
  onWiki,
  onDismiss,
}: {
  card: FirstDay
  places: FirstDayPlaces
  onShow: (place: { x: number; y: number; cityId: string | null }) => void
  onWiki: () => void
  onDismiss: () => void
}) {
  const { lines, next, ticked } = firstDayView(card)
  return (
    <aside className="pn notice first-day" aria-label="First day">
      <div className="hd first-day-head">
        <span className="grow">
          First day ·{' '}
          <span className="first-day-count">
            {ticked} of {lines.length}
          </span>
        </span>
        <button
          type="button"
          className="btn sm sq dk first-day-dismiss"
          aria-label="Don't show again"
          title="Don't show again"
          onClick={onDismiss}
        >
          <Icon name="close" size={16} />
        </button>
      </div>
      <div className="notice-text first-day-body">
        <ul>
          {lines.map((l) => {
            const place = l.done ? undefined : places[l.line]
            return (
              <li
                key={l.line}
                className={l.done ? 'done' : l.line === next ? 'next' : undefined}
                aria-label={l.done ? `${l.label}: done` : undefined}
              >
                <span className={`cb first-day-tick${l.done ? ' on' : ''}`} aria-hidden="true" />{' '}
                {l.line === 'openWiki' ? (
                  // A new tab, so the game keeps running behind it (`CONTEXT.md`: Wiki).
                  <a href={WIKI_PATH} target="_blank" rel="noopener" onClick={onWiki}>
                    {l.label}
                  </a>
                ) : place ? (
                  <button
                    type="button"
                    className="first-day-show"
                    title={`Show ${place.name} on the map`}
                    onClick={() => onShow(place)}
                  >
                    {l.label}
                  </button>
                ) : (
                  l.label
                )}
              </li>
            )
          })}
        </ul>
        <p className="first-day-tip small mu">{FIRST_DAY_RALLY_TIP}</p>
      </div>
    </aside>
  )
}
