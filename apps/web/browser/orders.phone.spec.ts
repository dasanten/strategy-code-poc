import { expect, logIn, test } from './fixtures.js'
import {
  card,
  clickSpot,
  clickTile,
  controlMode,
  dockCard,
  findSpot,
  pickBanner,
  pickResident,
  press,
  sheetHandle,
} from './play.js'

// T126.3: the orders of the main flows (T126.2) at 375 by 812 with touch (the `phone` project in
// `playwright.config.ts`). Cards are bottom sheets (ADR 0012); a tap on the map while an order
// waits for a place previews it, and Confirm on the banner picks it. Every control is pressed
// with `press`, which fails a control that is off the screen or under another element.

const plains = ({ readout }: { readout: string }) => readout.startsWith('Plains')

/** #1738: a tap where a resident walks blanks the game; these flows wait for its fix. */
const WAITING_FOR_1738 = 'Waiting for #1738: a tap where a resident walks blanks the game'

test('a resident sent by tap and Confirm', async ({ page }) => {
  test.fixme(true, WAITING_FOR_1738)
  await logIn(page)
  await pickResident(page)
  // The card is a sheet, opened at half the screen.
  await expect(sheetHandle(page)).toHaveAccessibleName(/half the screen/)
  await press(page, card(page).getByRole('button', { name: 'Walk to' }))
  await expect(pickBanner(page)).toContainText('Tap where to walk')
  // Pick mode drops the sheet to its header, so the map is free to tap.
  await expect(sheetHandle(page)).toHaveAccessibleName(/header only/)
  const spot = await findSpot(page, plains, { from: 3 })
  await clickSpot(page, spot)
  await expect(card(page).getByText(`Walking to ${spot.tile.x}, ${spot.tile.y}`)).toBeVisible()
  // Picked, the sheet is back where it was.
  await expect(sheetHandle(page)).toHaveAccessibleName(/half the screen/)
})

test('a house placed from the realm bar', async ({ page }) => {
  await logIn(page)
  await controlMode(page, 'Realm')
  const bar = page.getByRole('region', { name: 'Realm bar' })
  await press(page, bar.getByRole('button', { name: 'Build', exact: true }))
  const order = dockCard(page)
  await press(page, order.getByRole('button', { name: 'House', exact: true }))
  await press(page, order.getByRole('button', { name: 'Build house', exact: true }))
  await expect(pickBanner(page)).toContainText('Tap where the house goes')
  const spot = await findSpot(page, ({ banner }) => banner.includes('House here'))
  await clickSpot(page, spot)

  // The who-list in the sheet; with nobody idle a busy one is ticked.
  await expect(order.getByRole('heading', { name: 'Build a house' })).toBeVisible()
  await expect(order.getByText(`at ${spot.tile.x}, ${spot.tile.y}`)).toBeVisible()
  const confirm = order.getByRole('button', { name: /^Confirm/ })
  if (await confirm.isDisabled()) {
    const who = order.getByRole('list', { name: 'Who does it' }).getByRole('checkbox').first()
    await press(page, who)
    await expect(who).toBeChecked()
  }
  await press(page, confirm)
  await expect(page.getByRole('status', { name: 'Last group order' })).toContainText('Sent to')

  // A tap on the tile opens its card in the sheet (the site comes once a builder is there).
  await clickTile(page, spot.tile)
  await expect(dockCard(page).getByText(`Tile ${spot.tile.x}, ${spot.tile.y}`)).toBeVisible()
  await expect(sheetHandle(page)).toBeVisible()
})

test('a queue of two steps planned in the sheet', async ({ page }) => {
  test.fixme(true, WAITING_FOR_1738)
  await logIn(page)
  await pickResident(page, { doing: 'Working the farm', nth: 2 })
  await press(page, card(page).getByRole('tab', { name: 'Queue' }))
  const addStep = card(page).getByRole('region', { name: 'Add step' })
  const addWalk = async (from: number) => {
    const open = addStep.getByRole('button', { name: 'Add step' })
    if ((await open.getAttribute('aria-expanded')) !== 'true') await press(page, open)
    await press(page, addStep.getByRole('button', { name: 'Walk to', exact: true }))
    await expect(pickBanner(page)).toContainText('Tap where to walk')
    const spot = await findSpot(page, plains, { from })
    await clickSpot(page, spot)
    return spot.tile
  }
  const firstStep = await addWalk(3)
  const steps = [firstStep, await addWalk(6)]
  const draft = card(page).getByRole('region', { name: 'Draft' })
  await expect(draft.getByText('Draft, not started')).toBeVisible()
  for (const [i, tile] of steps.entries()) {
    await expect(draft.getByText(`${i + 1}. Walk to ${tile.x}, ${tile.y}`)).toBeVisible()
  }
  await press(page, draft.getByRole('button', { name: 'Start queue' }))
  const first = `Walking to ${firstStep.x}, ${firstStep.y}`
  await expect(card(page).getByRole('strong').first()).toContainText(first)
  await expect(card(page).getByRole('region', { name: 'Queue' }).getByText(first)).toBeVisible()
})
