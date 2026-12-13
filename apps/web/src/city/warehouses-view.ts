// A city's Trade Org warehouses in sight, as its panel lists them (`CONTEXT.md`: Warehouse prices,
// Trade section).
import type { BuildingKind, City, SeenBuilding, WarehousePrice } from '@csp/shared-types'
import type { Shown } from '../trade/protocol.js'

/**
 * A Trade Org warehouse in sight and its prices (`CONTEXT.md`: Warehouse prices), or the like for
 * an NPC city's storage or a wandering trader at a stop.
 */
export interface WarehouseView {
  id: string
  /** A warehouse, an NPC city’s storage or a trader’s carriage: its footprint is where traders stand. */
  kind: BuildingKind
  x: number
  y: number
  prices: Shown<WarehousePrice>[]
  /** A warehouse inside the HQ's inner ring, no place to trade (`CONTEXT.md`: Warehouse). */
  innerRing?: true
}

/**
 * The prices of a city's warehouses in sight, as the server names them: anyone with a resident in
 * sight of a warehouse sees its prices, and what it holds only when they see inside
 * (`CONTEXT.md`: Seeing inside a storage). Warehouses that price nothing (the HQ's coin warehouse)
 * are left out.
 */
export function warehousesInSight(
  city: City,
  seen: { cities: City[]; buildings: SeenBuilding[] },
): WarehouseView[] {
  return seen.buildings
    .filter((b) => b.kind === 'warehouse' && b.cityId === city.id)
    .map((b) => ({
      id: b.id,
      kind: b.kind,
      x: b.x,
      y: b.y,
      prices: b.prices ?? [],
      ...(b.innerRing ? { innerRing: true as const } : {}),
    }))
    .filter((w) => w.prices.length > 0)
}
