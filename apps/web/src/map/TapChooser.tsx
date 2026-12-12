import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { menuSpot } from '../realm/waypoints-view.js'

/**
 * Asks which is meant when a tap on a phone falls on a tile holding both a building and the
 * Player's residents (`CONTEXT.md`: Picking on the map): the building first, then who stands
 * there, by the tap. A tap elsewhere or Escape puts it away, picking neither.
 */
export function TapChooser({
  at,
  labels,
  onBuilding,
  onPeople,
  onClose,
}: {
  /** Where the tap was, in the window. */
  at: { x: number; y: number }
  /** The building's name, then who stands there (`tapChoiceLabels`). */
  labels: readonly [string, string]
  onBuilding: () => void
  onPeople: () => void
  onClose: () => void
}) {
  const ref = useRef<HTMLDivElement>(null)
  const [spot, setSpot] = useState({ left: at.x, top: at.y })
  useLayoutEffect(() => {
    const menu = ref.current?.getBoundingClientRect()
    if (!menu) return
    setSpot(menuSpot(at, menu, { width: window.innerWidth, height: window.innerHeight }))
  }, [at])
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      e.stopImmediatePropagation()
      onClose()
    }
    const onDown = (e: PointerEvent) => {
      if (!ref.current?.contains(e.target as Node)) onClose()
    }
    window.addEventListener('keydown', onKey, { capture: true })
    window.addEventListener('pointerdown', onDown, { capture: true })
    return () => {
      window.removeEventListener('keydown', onKey, { capture: true })
      window.removeEventListener('pointerdown', onDown, { capture: true })
    }
  }, [onClose])
  const [building, people] = labels
  return (
    <div
      ref={ref}
      className="tile-menu tap-chooser pn"
      role="dialog"
      aria-label="Which one?"
      style={{ left: spot.left, top: spot.top }}
    >
      <div className="tile-menu-body">
        <button type="button" className="btn" onClick={onBuilding}>
          {building}
        </button>
        <button type="button" className="btn" onClick={onPeople}>
          {people}
        </button>
      </div>
    </div>
  )
}
