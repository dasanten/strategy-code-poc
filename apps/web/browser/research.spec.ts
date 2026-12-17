import { join } from 'node:path'
import { expect, logIn, test } from './fixtures.js'
import {
  clickSpot,
  clickTile,
  controlMode,
  dockCard,
  enterCity,
  findSpot,
  pickBanner,
  skipAhead,
  skipUntil,
} from './play.js'

// T135.1: an Academy placed from the build menu is built, scholars sent there research Mining,
// and its card shows the topic, the scholars and the progress. The screenshots go beside the
// run folder, so they stay when every flow passes.
const shots = join(import.meta.dirname, '..', '..', '..', '.browser-test')

test('scholars at a new Academy research Mining', async ({ page }) => {
  test.setTimeout(6 * 60_000)
  await logIn(page)
  await enterCity(page)
  await controlMode(page, 'Realm')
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
  await confirm.click()
  await expect(page.getByRole('status', { name: 'Last group order' })).toContainText('Sent to')

  const finished = async () => {
    await clickTile(page, spot.tile)
    return (
      (await dockCard(page).getByRole('button', { name: 'Research', exact: true }).count()) > 0 &&
      (await dockCard(page)
        .getByText(/^No topic yet/)
        .count()) > 0
    )
  }
  await skipAhead(page, 2, 'days')
  await skipUntil(page, finished, 48)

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

  // Finished, the realm knows Mining: the Academy has no topic again and offers none to pick.
  const known = async () => {
    await clickTile(page, spot.tile)
    return (
      (await dockCard(page)
        .getByText(/^No topic yet/)
        .count()) > 0
    )
  }
  await skipUntil(page, known, 96)
  await dockCard(page).getByRole('button', { name: 'Research', exact: true }).click()
  await expect(
    dockCard(page).getByText('Your realm knows every topic it can research.'),
  ).toBeVisible()
  await page.screenshot({ path: join(shots, 'academy-mining-known.png') })
})
