import { GOOD_LABELS } from '../ui/goods-grid.js'
import { GoodIcon } from '../ui/GoodsGrid.js'
import type { GoodsShown } from './HudGoods.js'
import { phoneGoods } from './phone-goods.js'

/**
 * The top bar's goods on a phone (`CONTEXT.md`: Goods in the top bar): Food and the two the realm
 * is shortest of, for the same pick as the menu's goods, which list them all.
 */
export function PhoneGoods({ goods }: { goods: GoodsShown }) {
  const shown = phoneGoods(goods.totals)
  const label = `${shown.map((g) => `${GOOD_LABELS[g]} ${Math.floor(goods.totals[g])}`).join(', ')}${goods.oldText ? `, ${goods.oldText}` : ''}`
  return (
    <span className="hud-phone-goods" role="group" aria-label={`Goods: ${label}`}>
      {shown.map((g) => (
        <span key={g} className="hud-good mono" title={GOOD_LABELS[g]} aria-hidden="true">
          <GoodIcon good={g} />
          {Math.floor(goods.totals[g])}
        </span>
      ))}
    </span>
  )
}
