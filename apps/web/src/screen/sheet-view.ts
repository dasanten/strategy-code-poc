import { useEffect, useState } from 'react'

/**
 * Bottom sheets on a phone (ADR 0012): every card sits at the bottom of the screen at one of three
 * heights, changed by dragging its handle.
 */

/** Just the card's header, half the screen, or all of it below the top bar. */
export type SheetHeight = 'peek' | 'half' | 'full'

/** A sheet opens at half: the header and the open tab, with the map still in view above. */
export const SHEET_OPENS_AT: SheetHeight = 'half'

/** Where the sheet's height settles between peek and half, and half and full, as screen shares. */
const SNAP = { peekHalf: 0.3, halfFull: 0.72 } as const

/** The screen narrower than a tablet, or one that is mainly touched: cards are bottom sheets. */
export const PHONE_QUERY = '(max-width: 640px), (pointer: coarse)'

/** The height a sheet settles at when the handle is let go at `height` pixels of `screen`. */
export function snapSheet(height: number, screen: number): SheetHeight {
  const share = screen > 0 ? height / screen : 0
  if (share < SNAP.peekHalf) return 'peek'
  if (share < SNAP.halfFull) return 'half'
  return 'full'
}

/** A tap on the handle (or Enter on it) goes one height up, and from full back down to peek. */
export function nextSheet(height: SheetHeight): SheetHeight {
  return height === 'peek' ? 'half' : height === 'half' ? 'full' : 'peek'
}

/** An arrow key on the handle: one height up or down, staying within peek and full. */
export function stepSheet(height: SheetHeight, up: boolean): SheetHeight {
  const order: SheetHeight[] = ['peek', 'half', 'full']
  const i = order.indexOf(height) + (up ? 1 : -1)
  return order[Math.max(0, Math.min(order.length - 1, i))]!
}

/**
 * How many pixels at the bottom of a `screen` tall page the on-screen keyboard covers, from the
 * part of the page in view. Zoomed in, less is in view with no keyboard at all, so none then.
 */
export function keyboardInset(
  screen: number,
  view: { height: number; offsetTop: number; scale: number },
): number {
  if (view.scale > 1.01) return 0
  return Math.max(0, Math.round(screen - view.height - view.offsetTop))
}

/** `keyboardInset` kept up to date, for a sheet to stay above the keyboard. */
export function useKeyboardInset(): number {
  const [inset, setInset] = useState(0)
  useEffect(() => {
    const view = window.visualViewport
    if (!view) return
    const update = () => setInset(keyboardInset(window.innerHeight, view))
    update()
    view.addEventListener('resize', update)
    view.addEventListener('scroll', update)
    return () => {
      view.removeEventListener('resize', update)
      view.removeEventListener('scroll', update)
    }
  }, [])
  return inset
}

/**
 * How many pixels of a phone's screen are covered at the top, down to `lane` (the end of the
 * notices), and at the bottom, from `sheet` (the top of the card's sheet) on. With no map open
 * between them, as under a full sheet, nothing counts: the place shows in the middle.
 */
export function openBetween(
  screen: number,
  lane = 0,
  sheet = screen,
): { top: number; bottom: number } {
  return sheet > lane ? { top: lane, bottom: screen - sheet } : { top: 0, bottom: 0 }
}
