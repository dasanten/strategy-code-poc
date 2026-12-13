import type { Page } from '@playwright/test'
import { expect, logIn, test } from './fixtures.js'
import {
  card,
  cityBar,
  clickSpot,
  closeTab,
  controlMode,
  enterCity,
  findSpot,
  IN_REACH,
  leaveCity,
  openTab,
  pickBanner,
  pickResident,
  sidebar,
} from './play.js'

// T133.4: the map's two views (ADR 0049): from the overview into a city, an order there, and back.

test('overview, city, order, overview', async ({ page }) => {
  await logIn(page)
  await enterCity(page)
  await leaveCity(page)

  // In the overview the Cities tab has the way in; showing one of the city's people is another.
  await openTab(page, 'Cities')
  const mine = sidebar(page).getByRole('list', { name: 'Your cities' })
  await expect(mine.getByRole('button', { name: /^Enter / }).first()).toBeVisible()
  await closeTab(page)
  await pickResident(page, IN_REACH)
  await expect(cityBar(page)).toBeVisible()

  await card(page).getByRole('button', { name: 'Walk to' }).click()
  const spot = await findSpot(page, ({ readout }) => readout.startsWith('Plains'), { from: 4 })
  await clickSpot(page, spot)
  await expect(pickBanner(page)).toHaveCount(0)
  await expect(card(page).getByText(`Walking to ${spot.tile.x}, ${spot.tile.y}`)).toBeVisible()

  // Escape closes the card first, and only then the city view.
  await page.keyboard.press('Escape')
  await expect(card(page)).toHaveCount(0)
  await expect(cityBar(page)).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(cityBar(page)).toHaveCount(0)
})

test('a reloaded page comes back to the city view', async ({ page }) => {
  await logIn(page)
  await enterCity(page)
  await page.reload()
  await expect(cityBar(page)).toBeVisible()
  await leaveCity(page)
  await page.reload()
  await expect(page.getByRole('img', { name: 'World map' })).toBeVisible()
  await expect(cityBar(page)).toHaveCount(0)
})

// Daniel, 2026-12-12, after the first-hour play test: Leave comes back over the city left, and a
// row of the Cities tab shows its city on the map, out of the city view too.
test('Leave and Show bring the overview over the city', async ({ page }) => {
  await logIn(page)
  await controlMode(page, 'Unit')
  await enterCity(page)
  const city = await middleTile(page)

  // Away from the city in the overview, in again from its row and out with Leave: over it.
  await leaveCity(page)
  await dragAway(page)
  expect(near(await middleTile(page), city)).toBe(false)
  await enterCity(page)
  await leaveCity(page)
  expect(near(await middleTile(page), city), 'Leave comes back over the city').toBe(true)

  // Show on its row, from away in the overview and from inside the city view.
  await dragAway(page)
  await showFirstCity(page)
  expect(near(await middleTile(page), city), 'Show goes to the city').toBe(true)
  await enterCity(page)
  await showFirstCity(page)
  await expect(cityBar(page)).toHaveCount(0)
  expect(near(await middleTile(page), city)).toBe(true)
})

/** The tile at the middle of the map, or next to it should a panel cover the middle. */
const middleTile = async (page: Page) => (await findSpot(page, () => true, { rings: 1 })).tile

/** Whether two tiles are within a city's width of each other. */
const near = (a: { x: number; y: number }, b: { x: number; y: number }) =>
  Math.hypot(a.x - b.x, a.y - b.y) < 24

/** Drags the overview's map far to one side. */
async function dragAway(page: Page) {
  const box = await page.getByRole('img', { name: 'World map' }).boundingBox()
  if (!box) throw new Error('The map is not on the screen')
  const y = box.y + box.height / 2
  for (let i = 0; i < 3; i++) {
    await page.mouse.move(box.x + box.width * 0.7, y)
    await page.mouse.down()
    await page.mouse.move(box.x + box.width * 0.3, y, { steps: 8 })
    await page.mouse.up()
  }
}

/** Presses Show on the first row of the Cities tab. */
async function showFirstCity(page: Page) {
  await openTab(page, 'Cities')
  const row = sidebar(page).getByRole('list', { name: 'Your cities' }).getByRole('listitem').first()
  await row.getByRole('button', { name: /^Show .* on the map$/ }).click()
  await closeTab(page)
}
