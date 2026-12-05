import type { ActionId } from '../screen/selection-view.js'
import type { Task } from '@csp/shared-types'
import type { GroupButton } from './group-orders.js'

/**
 * The rows that give a task with no panel of their own to hold its Customise button
 * (`CONTEXT.md`: Before it starts), beside the row instead.
 */
export const ROW_TASKS: Partial<Record<ActionId, Task>> = {
  roadTo: 'buildLine',
  wallTo: 'buildLine',
  feedStable: 'feedStable',
  train: 'train',
  explore: 'explore',
  gather: 'gather',
}

/** The same on the group card, whose Work and Tear down pick the place on the map. */
export const GROUP_ROW_TASKS: Partial<Record<GroupButton, Task>> = {
  work: 'work',
  tearDown: 'tearDown',
  roadTo: 'buildLine',
  wallTo: 'buildLine',
  feedStable: 'feedStable',
  train: 'train',
  explore: 'explore',
  gather: 'gather',
}
