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
  sidebar,
  skipAhead,
  skipUntil,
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
  await pickResident(page)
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

// T134.7: a city nobody is in may rest (`docs/context/resting-cities.md`), which a Player can't
// tell: its goods move by the day, its people say what they do in their day, and it is alive as
// soon as they go in.
test('a city left alone for some days has grown and moves on entering it', async ({ page }) => {
  await logIn(page)
  await enterCity(page)
  await leaveCity(page)

  /** The goods of the realm's first city, as its row in the Cities tab shows them. */
  const goods = async () => {
    await openTab(page, 'Cities')
    const row = sidebar(page).getByRole('list', { name: 'Your cities' }).getByRole('listitem')
    const text = await row.first().innerText()
    await closeTab(page)
    return text
  }
  /** Whether a farmer's line says which step they are at, not only that they work the farm. */
  const atAStep = async () => {
    await openTab(page, 'Residents')
    await expect(
      sidebar(page)
        .getByText(/^Working the farm/)
        .first(),
    ).toBeVisible()
    const steps = await sidebar(page)
      .getByText(/^Working the farm: /)
      .count()
    await closeTab(page)
    return steps > 0
  }
  // A city rests a day after the turn of a day it was left alone at.
  await skipAhead(page, 3, 'days')
  const seen = [await goods()]
  for (let day = 0; day < 3; day++) {
    await skipAhead(page, 1, 'days')
    expect(await atAStep()).toBe(false)
    seen.push(await goods())
  }
  expect(new Set(seen).size).toBeGreaterThan(1)

  await enterCity(page)
  await skipUntil(page, atAStep)
  await leaveCity(page)
  expect(await atAStep()).toBe(false)
})
