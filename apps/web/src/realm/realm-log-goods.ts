/** How the realm log names a good in a sentence. */
import type { Good } from '@csp/shared-types'
import { goodLabel } from '../ui/goods-grid.js'
import { bookOf } from '../world/world.js'

/** `ironOre` is "iron ore", a Book "Book of Mining" (`docs/context/research.md`: Book). */
export function goodText(good: string): string {
  if (bookOf(good)) return goodLabel(good as Good)
  return good.replace(/[A-Z]/g, (c) => ` ${c.toLowerCase()}`)
}
