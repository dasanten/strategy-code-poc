import { join } from 'node:path'
import type { Locator } from '@playwright/test'
import { expect, logIn, test } from './fixtures.js'
import {
  clickSpot,
  clickTile,
  closeTab,
  controlMode,
  dockCard,
  enterCity,
  findSpot,
  openTab,
  pickBanner,
  sidebar,
  skipAhead,
  skipUntil,
  tileIn,
} from './play.js'

// T135.1: an Academy placed from the build menu is built, scholars sent there research Mining,
// and its card shows the topic, the scholars and the progress. A starting city has too little
// Wood for an Academy and Mining both: the Creative section fills its storage and finishes the
// site. The screenshots go beside the
// run folder, so they stay when every flow passes.
/** The Now buttons of the who-list rows of busy residents picked. */
const nowButtons = (order: Locator) =>
  order.getByRole('group', { name: /^When / }).getByRole('button', { name: 'Now' })
const shots = join(import.meta.dirname, '..', '..', '..', '.browser-test')

test('scholars at a new Academy research Mining', async ({ page }) => {
  test.setTimeout(6 * 60_000)
  await logIn(page)
  await enterCity(page)
  await openTab(page, 'Cities')
  await sidebar(page).getByRole('list', { name: 'Your cities' }).getByRole('button').first().click()
  const storage = tileIn(
    await sidebar(page)
      .getByRole('heading', { name: /^Offers at the storage at/ })
      .innerText(),
  )
  await closeTab(page)
  await controlMode(page, 'Realm')
  await clickTile(page, storage)
  const creative = dockCard(page).getByRole('region', { name: 'Creative' })
  for (const good of ['wood', 'stone']) {
    await creative.getByRole('combobox', { name: 'Good' }).selectOption(good)
    await creative.getByRole('button', { name: 'Give', exact: true }).click()
    await expect(creative.getByRole('status')).toBeVisible()
  }
  await page
    .getByRole('region', { name: 'Realm bar' })
    .getByRole('button', { name: 'Build', exact: true })
    .click()
  const order = dockCard(page)
  await order.getByRole('button', { name: 'Academy', exact: true }).click()
  await order.getByRole('button', { name: 'Build academy', exact: true }).click()
  await expect(pickBanner(page)).toContainText('Click where the academy goes')
  const spot = await findSpot(page, ({ banner }) => banner.includes('Academy here'))
  await clickSpot(page, spot)
  const confirm = order.getByRole('button', { name: /^Confirm/ })
  const who = order.getByRole('list', { name: 'Who does it' }).getByRole('checkbox')
  if (await confirm.isDisabled()) await who.first().check()
  // A busy resident picked does it now, not after research that never ends.
  for (const now of await nowButtons(order).all()) await now.click()
  await confirm.click()
  await expect(page.getByRole('status', { name: 'Last group order' })).toContainText('Sent to')

  const finished = async () => {
    await clickTile(page, spot.tile)
    return (await dockCard(page).getByRole('button', { name: 'Research', exact: true }).count()) > 0
  }
  // The site is laid once its builder is there, who may first walk from elsewhere.
  const finishNow = dockCard(page)
    .getByRole('region', { name: 'Creative' })
    .getByRole('button', { name: 'Finish now', exact: true })
  const laid = async () => {
    await clickTile(page, spot.tile)
    return (await finishNow.count()) > 0
  }
  await skipUntil(page, laid, 12)
  await finishNow.click()
  await skipUntil(page, finished, 12)

  // Research, Mining picked, given to the three the who-list suggests.
  await dockCard(page).getByRole('button', { name: 'Research', exact: true }).click()
  const topic = dockCard(page).getByRole('combobox', { name: 'Topic to research' })
  await expect(topic).toHaveValue('mining')
  await dockCard(page)
    .getByRole('region', { name: 'Research' })
    .getByRole('button', { name: 'Research', exact: true })
    .click()
  await expect(order.getByRole('heading', { name: 'Research Mining' })).toBeVisible()
  if (await confirm.isDisabled()) await who.first().check()
  // A busy resident picked does it now, not after research that never ends.
  for (const now of await nowButtons(order).all()) await now.click()
  await confirm.click()
  await expect(page.getByRole('status', { name: 'Last group order' })).toContainText('Sent to')

  // The card: Mining and how far along, the scholars at work.
  const researching = async () => {
    await clickTile(page, spot.tile)
    return (
      (await dockCard(page)
        .getByText(/^Researching Mining: [1-9]\d*%/)
        .count()) > 0
    )
  }
  await skipUntil(page, researching, 48)
  await expect(dockCard(page).getByText(/^\d+ scholars?$/)).toBeVisible()
  await page.screenshot({ path: join(shots, 'academy-researching.png') })

  // Finished, the realm knows Mining: the Academy has no topic again, and Mining no longer offered
  // to pick, Smelting, which needs it, is (T135.2).
  const known = async () => {
    await clickTile(page, spot.tile)
    return (
      (await dockCard(page)
        .getByText(/^No topic yet/)
        .count()) > 0
    )
  }
  // Mining is 6 scholar-days of work: a game day at a time, twelve for a scholar
  // with half the average Intellect, who may be the nearest and so first on the list.
  for (let day = 0; day < 16 && !(await known()); day++) await skipAhead(page, 1, 'days')
  expect(await known(), 'Mining known within sixteen game days').toBe(true)
  await dockCard(page).getByRole('button', { name: 'Research', exact: true }).click()
  const picker = dockCard(page).getByRole('combobox', { name: 'Topic to research' })
  await expect(picker.getByRole('option', { name: 'Smelting' })).toHaveCount(1)
  await expect(picker.getByRole('option', { name: 'Mining' })).toHaveCount(0)
  await page.screenshot({ path: join(shots, 'academy-mining-known.png') })
})
