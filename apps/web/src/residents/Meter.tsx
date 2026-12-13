import { meterClass, pct, capitalised } from './resident-labels.js'

export function Meter({
  label,
  value,
  share,
  left,
}: {
  label: string
  value: string
  share: number
  /** About how long is left at the current pace (`CONTEXT.md`: Estimates). */
  left?: string
}) {
  return (
    <div className="vital">
      <div className="vital-head">
        <span className="muted">{label}</span>
        <span className="mono">{value}</span>
      </div>
      <span className="meter big">
        <span className={meterClass(share)} style={{ width: pct(share) }} />
      </span>
      {left && <span className="small muted">{capitalised(left)}</span>}
    </div>
  )
}
