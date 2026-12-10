import { expect, logIn, test } from './fixtures.js'
import {
  card,
  cityBar,
  clickSpot,
  closeTab,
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
