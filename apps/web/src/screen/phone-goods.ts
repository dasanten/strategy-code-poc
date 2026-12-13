import { KEY_GOODS, type KeyGood } from './hud-view.js'

/** Goods only some realms hold early on: shown on a phone only once the realm holds some. */
const RARE: readonly KeyGood[] = ['coal', 'steel']

/**
 * The goods a phone's top bar has room for (`CONTEXT.md`: Goods in the top bar): Food, then the
 * two the realm is shortest of, fewest first, ties in the bar's order. Coal and Steel count only
 * once the realm holds some, so a realm that has never had any isn't shown them for ever.
 */
export function phoneGoods(totals: Readonly<Record<KeyGood, number>>): KeyGood[] {
  const others = KEY_GOODS.filter((g) => g !== 'food' && (!RARE.includes(g) || totals[g] >= 1))
  const shortest = [...others].sort((a, b) => Math.floor(totals[a]) - Math.floor(totals[b]))
  return ['food', ...shortest.slice(0, 2)]
}
