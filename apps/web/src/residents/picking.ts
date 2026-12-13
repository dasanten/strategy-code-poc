import type { Good, Building, ResourceNode, BuildingKind, WallMaterial } from '@csp/shared-types'

/**
 * What the map is waiting for a tile for: to walk or drive there, a haul route's other stop, or
 * the far end of a road along a line.
 */
/** What the map waits for a tile for: a Build line's start, then its end (`CONTEXT.md`: Build line). */
export type Picking =
  | false
  | 'walk'
  | 'drive'
  | 'row'
  | 'driveOff'
  | 'rowOff'
  | 'push'
  | 'throw'
  | 'hitchOff'
  | 'haul'
  | 'roadFrom'
  | 'roadTo'
  | 'wallFrom'
  | 'wallTo'
  /** Where to build the kind picked on their card's Build menu (`CONTEXT.md`: Build menu). */
  | 'buildAt'
  /** Creative mode: where to move them at once (`CONTEXT.md`: Creative mode). */
  | 'creativeMove'

/** What a haul route carries, picked before its other stop (`CONTEXT.md`: Haul route). */
export interface HaulSetup {
  goods: Good[]
  returnGoods: Good[]
  keepFood: number
}

/** What the map waits for while a group order is being given. */
export type GroupPicking =
  | false
  | 'walk'
  | 'work'
  | 'build'
  | 'drive'
  | 'row'
  | 'haul'
  | 'roadFrom'
  | 'roadTo'
  | 'wallFrom'
  | 'wallTo'
  | 'tearDown'
  | 'storeAt'
  | 'fetchFrom'
  | 'attack'
  | 'climb'
  /** Creative mode: where to move them at once (`CONTEXT.md`: Creative mode). */
  | 'creativeMove'

/** What a group order picked on the map needs besides the tile: a haul route's goods, a good. */
export interface GroupPickWith {
  haul?: HaulSetup
  good?: Good
}

/** The tile a group is to build on, with the site there or what the Build menu needs of it. */
export interface GroupBuildTile {
  x: number
  y: number
  site: Building | undefined
  /** The resource node on this tile, if the Player knows one. */
  node: Pick<ResourceNode, 'kind'> | undefined
  /** The explored terrain beneath this tile, if known. */
  terrain: number | undefined
  /** Why a kind can't be laid out on this tile, as far as the Player knows. */
  problem: (kind: BuildingKind, material?: WallMaterial) => string | undefined
}
