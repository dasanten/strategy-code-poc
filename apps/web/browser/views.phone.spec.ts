import type { Page } from '@playwright/test'
import { expect, logIn, test } from './fixtures.js'
import {
  card,
  cityBar,
  clickSpot,
  closeTab,
  enterCity,
  findSpot,
  leaveCity,
  openTab,
  pickBanner,
  pickResident,
  press,
  sheetHandle,
  sidebar,
} from './play.js'

// T133.4: the map's two views (ADR 0049) at 375 by 812 with touch: in from the Cities tab or a
// resident, an order in the sheet, out with Leave or by pinching the city away.

test('overview, city, order, overview on a phone', async ({ page }) => {
  await logIn(page)
  await enterCity(page)
  await leaveCity(page)

  await pickResident(page)
  await expect(cityBar(page)).toBeVisible()
  await press(page, card(page).getByRole('button', { name: 'Walk to' }))
  const spot = await findSpot(page, ({ readout }) => readout.startsWith('Plains'), { from: 3 })
  await clickSpot(page, spot)
  await expect(pickBanner(page)).toHaveCount(0)
  await expect(card(page).getByText(`Walking to ${spot.tile.x}, ${spot.tile.y}`)).toBeVisible()
  await press(page, card(page).getByRole('button', { name: 'Close the selection card' }))
  await leaveCity(page)
})

test('a tap on an emblem opens the city, whose row goes in; pinching it away goes out', async ({
  page,
}) => {
  await logIn(page)
  await enterCity(page)
  await leaveCity(page)
  // Opening the row in the overview centres the city under the notices.
  await openTab(page, 'Cities')
  const mine = sidebar(page).getByRole('list', { name: 'Your cities' })
  const row = mine.getByRole('button').first()
  if ((await row.getAttribute('aria-expanded')) !== 'true') await press(page, row)
  await closeTab(page)
  const lane = await page.locator('.notice-lane').boundingBox()
  const height = page.viewportSize()?.height ?? 0
  await page.touchscreen.tap(190, ((lane?.y ?? 0) + (lane?.height ?? 0) + height) / 2)
  await press(page, mine.getByRole('button', { name: /^Enter / }).first())
  await expect(cityBar(page)).toBeVisible()
  await expect(sheetHandle(page)).toHaveCount(0)

  // A swipe and a pinch within the city keep the view; pinching it away leaves.
  await fingers(page, 60, 90)
  await expect(cityBar(page)).toBeVisible()
  for (let i = 0; i < 4 && (await cityBar(page).count()) > 0; i++) await fingers(page, 120, 25)
  await expect(cityBar(page)).toHaveCount(0)
})

/** The middle of what the panels leave of the map. */
const MIDDLE = { x: 187, y: 520 }

/** Two fingers on the middle of the map, going from `from` pixels either side of it to `to`. */
async function fingers(page: Page, from: number, to: number) {
  const cdp = await page.context().newCDPSession(page)
  const at = (apart: number) => [
    { x: MIDDLE.x - apart, y: MIDDLE.y, id: 1 },
    { x: MIDDLE.x + apart, y: MIDDLE.y, id: 2 },
  ]
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: at(from) })
  for (let i = 1; i <= 8; i++) {
    const touchPoints = at(from + ((to - from) * i) / 8)
    await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints })
  }
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] })
  await cdp.detach()
}
