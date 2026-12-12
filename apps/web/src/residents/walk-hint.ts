/**
 * The line at the foot of a resident's or group's Orders tab (`CONTEXT.md`: Screen, Picking a target): how to
 * walk them somewhere and queue an order. On a touch screen a long-press does what right-click
 * does, and there is no Shift to hold: orders queue from the Queue tab there.
 */
export function walkHint(touch: boolean, group = false): string {
  const them = group ? ' them' : ''
  return touch
    ? `Long-press the map to walk${them} there. Orders queue from the Queue tab.`
    : `Right-click the map to walk${them} there. Hold Shift with any order to queue it.`
}
