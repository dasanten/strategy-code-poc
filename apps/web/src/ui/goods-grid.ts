import { bookOf, GOODS, isBook, type PlainGood } from '../world/world.js'
import { levelLabel } from '../research/research-view.js'
import { GOOD_SPECS, OWN_FOOD } from '@csp/balance'
import { putAwayUnits } from '@csp/lang-wasm'
import type { Good, Stock } from '@csp/shared-types'

/** Plain good names as the UI shows them: each good's label. */
const PLAIN_LABELS = Object.fromEntries(GOODS.map((g) => [g, GOOD_SPECS[g].label])) as Record<
  PlainGood,
  string
>

/**
 * Good names as the UI shows them, for the views that take a table of names: each plain good's
 * label, and any Book's (`book:<topic>:<level>`) as `goodLabel` names it, so no view given this
 * table meets a good it can't name (T135.8). Its keys are the plain goods only.
 */
export const GOOD_LABELS = new Proxy(PLAIN_LABELS, {
  get: (labels, g) =>
    typeof g === 'string' && isBook(g as Good) ? goodLabel(g as Good) : Reflect.get(labels, g),
}) as Record<PlainGood, string> & Readonly<Record<Good, string>>

/**
 * A good as the UI names it: its label, and a Book by its topic and level
 * (`docs/context/research.md`: Book), as "Book of Mining" or "Book of Forestry level 2".
 */
export function goodLabel(g: Good): string {
  if (!isBook(g)) return PLAIN_LABELS[g]
  const b = bookOf(g)
  return b ? `Book of ${levelLabel(b.topic, b.level)}` : 'Book'
}

/**
 * Which file in `assets/goods/` draws each good (`CONTEXT.md`: Goods on cards): white line art in
 * the map's style, stroked in `currentColor` so it takes the text colour around it.
 */
const GOOD_ART: Record<PlainGood, string> = {
  food: 'food.svg',
  wood: 'wood.svg',
  stone: 'stone.svg',
  ironOre: 'iron-ore.svg',
  iron: 'iron.svg',
  goldOre: 'gold-ore.svg',
  coins: 'coins.svg',
  spear: 'spear.svg',
  sword: 'sword.svg',
  shield: 'shield.svg',
  armour: 'armour.svg',
  coal: 'coal.svg',
  steel: 'steel.svg',
  steelSword: 'steel-sword.svg',
  steelShield: 'steel-shield.svg',
  steelArmour: 'steel-armour.svg',
  tools: 'tools.svg',
  bow: 'bow.svg',
  crossbow: 'crossbow.svg',
  arrows: 'arrows.svg',
}

/** The file in `assets/goods/` that draws a good: every Book is `book.svg`. */
export const goodArt = (g: Good): string => (isBook(g) ? 'book.svg' : GOOD_ART[g])

/** The SVG source of every file in `assets/goods/`, by file name. */
export const GOOD_FILES: Readonly<Record<string, string>> = Object.fromEntries(
  Object.entries(
    import.meta.glob<string>('../assets/goods/*.svg', {
      query: '?raw',
      import: 'default',
      eager: true,
    }),
  ).map(([path, svg]) => [path.slice(path.lastIndexOf('/') + 1), svg]),
)

/** One cell of the goods grid: a good and how much of it. */
export interface GoodsItem {
  good: Good
  amount: number
}

/**
 * An amount as the grid shows it: whole units, rounded down; below one unit to a tenth, so the
 * last bite of Food still shows.
 */
export function goodsAmount(units: number): string {
  return String(units >= 1 ? Math.floor(units + 1e-9) : Math.floor(units * 10 + 1e-9) / 10)
}

/**
 * The goods a stock holds any of, in the usual order of goods, and its Books after them by title
 * (`docs/context/research.md`: Book): what a view lists a stock by.
 */
export function goodsIn(stock: Partial<Record<Good, unknown>> | undefined): Good[] {
  const has = (g: Good) => {
    const n = stock?.[g]
    return typeof n === 'number' ? n > 0 : n !== undefined
  }
  const books = (Object.keys(stock ?? {}) as Good[])
    .filter((g) => isBook(g) && has(g))
    .sort((a, b) => goodLabel(a).localeCompare(goodLabel(b)))
  return [...GOODS.filter(has), ...books]
}

/**
 * The grid's cells for an inventory (a load, a stock, a pile), in the usual order of goods; goods
 * with nothing to show are left out.
 */
export function goodsItems(stock: Stock | undefined): GoodsItem[] {
  const plain: GoodsItem[] = GOODS.flatMap((good) => {
    const amount = stock?.[good] ?? 0
    return goodsAmount(amount) === '0' ? [] : [{ good, amount }]
  })
  // The Books after the plain goods, by title (`docs/context/research.md`: Book).
  const books = (Object.keys(stock ?? {}) as Good[])
    .filter((g) => isBook(g) && goodsAmount(stock?.[g] ?? 0) !== '0')
    .sort((a, b) => goodLabel(a).localeCompare(goodLabel(b)))
    .map((good) => ({ good, amount: stock?.[good] ?? 0 }))
  return [...plain, ...books]
}

/**
 * What a resident carries, for the grid (`CONTEXT.md`: Goods on cards): their own food apart
 * (`CONTEXT.md`: Own food), and the rest, Food only beyond their own food, as cells.
 */
export function carriedItems(
  carried: Stock | undefined,
  ownFood = OWN_FOOD,
): { items: GoodsItem[]; ownFood: number } {
  const food = carried?.food ?? 0
  const rest = putAwayUnits('food', food, ownFood)
  return { items: goodsItems({ ...carried, food: rest }), ownFood: food - rest }
}
