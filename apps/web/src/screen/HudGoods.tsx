import { useEffect, useRef, useState } from 'react'
import { GoodIcon } from '../ui/GoodsGrid.js'
import {
  KEY_GOODS,
  goodsLabel,
  onTheWayMark,
  onTheWaySplit,
  type GoodOnTheWay,
  type GoodsPick,
  type KeyGood,
} from './hud-view.js'

// The goods in the top bar and the phone menu, with what is on its way (`CONTEXT.md`: Goods in
// the top bar); part of `Hud.tsx`.

const GOOD_LABELS: Record<KeyGood, string> = {
  food: 'Food',
  wood: 'Wood',
  stone: 'Stone',
  coal: 'Coal',
  steel: 'Steel',
  coins: 'Coins',
}

/** The goods the top bar shows and the picker beside them (`CONTEXT.md`: Goods in the top bar). */
export interface GoodsShown {
  totals: Record<KeyGood, number>
  /** What is on its way to the storages, beside each stored amount (`goodsOnTheWay`). */
  onTheWay?: Record<KeyGood, GoodOnTheWay>
  /** How old part of the totals is, in words; null when all of it is in sight now. */
  oldText: string | null
  /** The cities of the realm to pick from, by name. */
  cities: readonly { id: string; name: string }[]
  pick: GoodsPick
  onPick: (pick: GoodsPick) => void
}

/** The goods and their picker, in the top bar and the phone menu alike. */
export function Goods({ goods, className }: { goods: GoodsShown; className: string }) {
  const label = goodsLabel(goods.pick, goods.cities, goods.oldText)
  // The split of what is on the way, opened by a tap on a "+N" (there is no hover on a phone).
  const [split, setSplit] = useState(false)
  const box = useRef<HTMLDivElement>(null)
  // A tap anywhere else, or Escape, closes it again.
  useEffect(() => {
    if (!split) return
    const away = (e: PointerEvent) => {
      if (!box.current?.contains(e.target as Node)) setSplit(false)
    }
    const esc = (e: KeyboardEvent) => e.key === 'Escape' && setSplit(false)
    document.addEventListener('pointerdown', away)
    document.addEventListener('keydown', esc)
    return () => {
      document.removeEventListener('pointerdown', away)
      document.removeEventListener('keydown', esc)
    }
  }, [split])
  const way = goods.onTheWay
  const coming = way ? KEY_GOODS.filter((g) => onTheWayMark(way[g]) !== undefined) : []
  return (
    <div className={className} role="group" aria-label={label} ref={box}>
      <select
        className="hud-goods-pick"
        aria-label="Show the goods of"
        value={goods.pick ?? ''}
        onChange={(e) => goods.onPick(e.target.value || null)}
      >
        <option value="">Entire realm</option>
        {goods.cities.map((c) => (
          <option key={c.id} value={c.id}>
            {c.name}
          </option>
        ))}
      </select>
      {KEY_GOODS.map((g) => {
        const mark = way && onTheWayMark(way[g])
        return (
          <span key={g} className="hud-good mono" title={GOOD_LABELS[g]}>
            <GoodIcon good={g} /> {Math.floor(goods.totals[g])}
            {way && mark && (
              <button
                type="button"
                className="hud-good-way"
                title={onTheWaySplit(GOOD_LABELS[g], way[g])}
                aria-label={onTheWaySplit(GOOD_LABELS[g], way[g])}
                aria-expanded={split}
                onClick={() => setSplit((s) => !s)}
              >
                {mark}
              </button>
            )}
          </span>
        )
      })}
      {split && way && coming.length > 0 && (
        <ul className="hud-goods-way-split">
          {coming.map((g) => (
            <li key={g}>{onTheWaySplit(GOOD_LABELS[g], way[g])}</li>
          ))}
        </ul>
      )}
      {/* The label above says it for those who can't see this. */}
      {goods.oldText && (
        <span className="hud-goods-old" title={goods.oldText} aria-hidden="true">
          <span className="hud-goods-old-mark mono">≈</span>
          <span className="hud-goods-old-words">{goods.oldText}</span>
        </span>
      )}
    </div>
  )
}
