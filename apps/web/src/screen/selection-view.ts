// The selection card's view (T129.3 split it by what is selected): its actions and rows
// (`selection/actions.ts`), a resident's orders (`selection/resident-orders.ts`), a tile's card
// (`selection/tile-card.ts`, `selection/describe-tile.ts` and the parts it draws on) and a tile's
// actions (`selection/tile-actions.ts`). Importers keep importing from here.

export {
  ACTION_KEYS,
  ORDER_GROUP_LABELS,
  orderGroupOf,
  rowGroups,
  groupOrders,
  keepRows,
  actionForKey,
  escapeStep,
  type ActionId,
  type CardAction,
  type OrderGroup,
  type EscapeStep,
} from './selection/actions.js'
export {
  residentActions,
  HORSE_DOWN_NO_DRIVE,
  HAUL_STARTS_ASHORE,
  commandedCarriages,
  strangersCarriage,
  DOWN_NO_ORDERS,
  residentOrders,
  makeLeaderProblem,
  nameHeirProblem,
  type ResidentHere,
} from './selection/resident-orders.js'
export {
  type TileCard,
  type NamedResident,
  type CarriageView,
  type SiteView,
  type CardList,
  type CardRow,
  type TileThings,
} from './selection/tile-card.js'
export {
  horseAgeText,
  hitchChoice,
  horseDetail,
  horseStatsText,
  riddenHorseLine,
  strangersOnTile,
} from './selection/tile-lists.js'
export { describeTile } from './selection/describe-tile.js'
export { gatherLine } from './selection/vehicles-and-sites.js'
export { tradesHere, feedTargets, feedTargetLabel } from './selection/building-lines.js'
export {
  tileActions,
  boaterOf,
  pusherOf,
  unhitcherOf,
  thiefOf,
  thiefAmong,
} from './selection/tile-actions.js'
