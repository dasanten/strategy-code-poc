/** Which city's view the map is in, with the way back to the overview (`CONTEXT.md`: City view). */
export function CityViewBar({ city, onLeave }: { city: string; onLeave: () => void }) {
  return (
    <section className="pn notice city-view-bar" aria-label="City view">
      <span className="notice-text">
        <span className="b">{city}</span> · city view
      </span>
      <button type="button" className="btn sm" title="Back to the overview (Esc)" onClick={onLeave}>
        Leave
      </button>
    </section>
  )
}

/** Says why a city view ended by itself: the city left the Player's sight, or another tab's view. */
export function CityViewEnded({ line, onDismiss }: { line: string; onDismiss: () => void }) {
  return (
    <aside className="pn notice" role="status">
      <span className="notice-text">{line}</span>
      <button
        type="button"
        className="btn sm"
        aria-label="Dismiss the end of the city view"
        onClick={onDismiss}
      >
        OK
      </button>
    </aside>
  )
}

/** Says a city has an alarm on, with the way into its view (`CONTEXT.md`: Notices). */
export function CityAlarmNotice({
  line,
  onEnter,
  onDismiss,
}: {
  line: string
  onEnter: () => void
  onDismiss: () => void
}) {
  return (
    <aside className="pn notice city-alarm" role="alert">
      <span className="notice-text">{line}</span>
      <button type="button" className="btn sm" title="Go into its city view" onClick={onEnter}>
        Enter
      </button>
      <button type="button" className="btn sm" aria-label="Dismiss the alarm" onClick={onDismiss}>
        OK
      </button>
    </aside>
  )
}
