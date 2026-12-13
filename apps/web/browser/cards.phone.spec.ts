import { expect, logIn, test } from './fixtures.js'
import {
  card,
  closeTab,
  clickSpot,
  controlMode,
  dockCard,
  enterCity,
  expectInReach,
  findSpot,
  openTab,
  pickResident,
  press,
  sheetHandle,
  sidebar,
} from './play.js'

// T126.3: the phone layout itself (ADR 0012) at 375 by 812 with touch: cards as bottom sheets at
// three heights, the command bar's orders in the sheet, and the menu the sidebar and the top bar
// fold into. Every control is pressed with `press`, which fails one off the screen or under
// another element.

test('a card is a bottom sheet with three heights and every tab', async ({ page }) => {
  await logIn(page)
  await pickResident(page, { doing: 'Working the farm' })
  const handle = sheetHandle(page)
  const tabs = card(page).getByRole('tablist', { name: 'Card' })
  await expect(handle).toHaveAccessibleName(/half the screen/)

  // Every tab of the card, each in reach at half.
  const names = (await tabs.getByRole('tab').allInnerTexts()).map((n) => n.trim())
  expect(names).toEqual(['Orders', 'Queue', 'Stats', 'Script'])
  for (const name of names) {
    const tab = tabs.getByRole('tab', { name, exact: true })
    await press(page, tab)
    await expect(tab).toHaveAttribute('aria-selected', 'true')
  }

  // A tap on the handle goes one height up, from full back down to the header.
  await press(page, handle)
  await expect(handle).toHaveAccessibleName(/full screen/)
  await expectInReach(page, tabs)
  await press(page, handle)
  await expect(handle).toHaveAccessibleName(/header only/)
  await expect(tabs).toHaveCount(0)
  await expectInReach(page, card(page).getByRole('button', { name: 'Close the selection card' }))
  await press(page, handle)
  await expect(handle).toHaveAccessibleName(/half the screen/)

  // The command bar's orders: an order with a panel opens it under the order, in the sheet.
  await press(page, tabs.getByRole('tab', { name: 'Orders' }))
  await press(page, card(page).getByRole('button', { name: 'Run script…' }))
  // The order's panel, under the order (the card's own Run script section is another).
  const run = card(page).locator('section.opanel-inline').and(page.getByLabel('Run script'))
  await expect(run).toBeVisible()
  await expectInReach(page, run.getByRole('combobox', { name: 'Script to run' }))

  await press(page, card(page).getByRole('button', { name: 'Close the selection card' }))
  await expect(card(page)).toHaveCount(0)
  await expect(handle).toHaveCount(0)
})

test('a tile’s card in realm control mode', async ({ page }) => {
  await logIn(page)
  await enterCity(page)
  await controlMode(page, 'Realm')
  const spot = await findSpot(page, ({ readout }) => readout.startsWith('Plains'), { from: 4 })
  await clickSpot(page, spot)
  const tile = dockCard(page)
  await expect(tile.getByRole('heading', { level: 2, name: 'Plains' })).toBeVisible()
  await expect(tile.getByText(`Tile ${spot.tile.x}, ${spot.tile.y}`)).toBeVisible()
  await expect(sheetHandle(page)).toBeVisible()
  await press(page, tile.getByRole('button', { name: 'Close the selection card' }))
  await expect(tile).toHaveCount(0)
})

test('the menu holds every sidebar tab, each full-screen', async ({ page }) => {
  await logIn(page)
  // No strip on a phone: the menu button at the top left instead.
  await expect(page.getByRole('navigation', { name: 'Tools' })).toHaveCount(0)
  const menuButton = page.getByRole('button', { name: /^Menu(, something new)?$/ })
  const menu = page.getByRole('navigation', { name: 'Menu' })
  await press(page, menuButton)
  // The tabs are the menu's buttons that stay pressed while their tab is open.
  const names = (await menu.locator('button[aria-pressed]').allInnerTexts()).map((n) => n.trim())
  expect(names.length).toBeGreaterThanOrEqual(8)
  await expectInReach(page, menu.getByRole('button', { name: 'Log out' }))
  await page.keyboard.press('Escape')
  await expect(menu).toHaveCount(0)

  for (const name of names) {
    await press(page, menuButton)
    await press(page, menu.getByRole('button', { name: new RegExp(`^\\W*${name}$`) }))
    await expect(menu).toHaveCount(0)
    if (name === 'Scripts') {
      // A screen of its own over the map, the script workshop.
      const workshop = page.getByRole('region', { name: 'Script workshop' })
      await expect(workshop).toBeVisible()
      await press(page, workshop.getByRole('button', { name: /^« Back to the map/ }))
      await expect(workshop).toHaveCount(0)
      continue
    }
    const panel = sidebar(page).getByRole('region', { name, exact: true }).first()
    await expect(panel.getByRole('heading', { level: 2, name, exact: true })).toBeVisible()
    // It fills the screen under the top bar, and its ✕ folds it.
    const box = await panel.boundingBox()
    expect(box?.width, `${name} fills the screen's width`).toBeGreaterThanOrEqual(370)
    await press(page, panel.getByRole('button', { name: `Close ${name}` }))
    await expect(panel).toBeHidden()
  }
})

test('in realm control every row of Residents is in reach, none under the realm bar (#1880)', async ({
  page,
}) => {
  await logIn(page)
  await controlMode(page, 'Realm')
  await openTab(page, 'Residents')
  const list = sidebar(page).getByRole('region', { name: 'Residents', exact: true }).last()
  const rows = list.getByRole('button', { name: /years/ })
  expect(await rows.count()).toBeGreaterThan(3)
  for (const row of await rows.all()) await expectInReach(page, row)
  // Nothing of the realm bar lies over the open tab.
  const panel = (await list.boundingBox())!
  for (const bar of await page.getByRole('region', { name: 'Realm bar' }).all()) {
    const box = await bar.boundingBox()
    if (!box) continue
    const over =
      box.x < panel.x + panel.width &&
      panel.x < box.x + box.width &&
      box.y < panel.y + panel.height &&
      panel.y < box.y + box.height
    expect(over, 'the realm bar over the Residents tab').toBe(false)
  }
  await closeTab(page)
  await controlMode(page, 'Unit')
})
