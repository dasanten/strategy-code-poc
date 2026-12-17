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
  skipUntil,
  tileIn,
} from './play.js'

// T135.3: the Research tab shows the whole topic tree; with no Academy it offers to build one, a
// topic's card sends scholars through the who-list, and the creative action makes the realm know a
// topic. Drill is researched, not Mining, so the Academy flow (`research.spec.ts`) can still take
// Mining up whichever runs first. The screenshots go beside the run folder.
/** The Now buttons of the who-list rows of busy residents picked. */
const nowButtons = (order: Locator) =>
  order.getByRole('group', { name: /^When / }).getByRole('button', { name: 'Now' })
const shots = join(import.meta.dirname, '..', '..', '..', '.browser-test')

test('the Research tab: the tree, an Academy, scholars sent to Drill', async ({ page }) => {
  test.setTimeout(6 * 60_000)
  await logIn(page)
  await enterCity(page)
  // Wood and Stone for an Academy, given at the city's storage.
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

  // The whole tree, nothing known yet.
  await openTab(page, 'Research')
  const tab = sidebar(page).getByRole('region', { name: 'Research', exact: true })
  const tree = tab.getByRole('list', { name: 'Topic tree' })
  const row = (name: string) => tree.getByRole('button', { name: new RegExp(`^${name}: `) })
  await expect(row('Mining')).toContainText('Open')
  await expect(row('Steel')).toContainText('Needs Arms')
  await page.screenshot({ path: join(shots, 'research-tab.png') })

  // A topic's card; the creative action makes the realm know Masonry.
  await row('Masonry').click()
  const masonry = tab.getByRole('region', { name: 'Masonry card' })
  await expect(masonry.getByRole('table', { name: 'What it takes' })).toContainText('Stone')
  await masonry.getByRole('button', { name: 'Know this topic' }).click()
  await expect(masonry.getByRole('status')).toHaveText('The realm knows Masonry.')
  await expect(row('Masonry')).toContainText('Known')
  await expect(row('Towers')).toContainText('Open')

  // No Academy yet: the tab offers the Build menu.
  await tab.getByRole('button', { name: 'Build an Academy' }).click()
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
  const finished = async () => {
    await clickTile(page, spot.tile)
    return (await dockCard(page).getByRole('button', { name: 'Research', exact: true }).count()) > 0
  }
  await skipUntil(page, finished, 12)

  // Drill from the tab: Send scholars goes on to the who-list of the Academy's Research.
  await openTab(page, 'Research')
  await row('Drill').click()
  const drill = tab.getByRole('region', { name: 'Drill card' })
  await drill.getByRole('button', { name: 'Send scholars' }).click()
  await expect(order.getByRole('heading', { name: 'Research Drill' })).toBeVisible()
  // For Research the cleverest come first, each row saying their Intellect (T135.11).
  await expect(order.getByText(/highest Intellect first/)).toBeVisible()
  const intellects = await order
    .getByRole('list', { name: 'Who does it' })
    .getByText(/^Intellect [\d.]+ · /)
    .allInnerTexts()
  const values = intellects.map((t) => Number(/^Intellect ([\d.]+)/.exec(t)![1]))
  expect(values.length).toBeGreaterThan(0)
  // One scholar: the rest stay idle for the flows after this one on the same world.
  const ticked = order
    .getByRole('list', { name: 'Who does it' })
    .getByRole('checkbox', { checked: true })
  while ((await ticked.count()) > 1) await ticked.last().uncheck()
  if (await confirm.isDisabled()) await who.first().check()
  // A busy resident picked does it now, not after research that never ends.
  for (const now of await nowButtons(order).all()) await now.click()
  await confirm.click()
  await expect(page.getByRole('status', { name: 'Last group order' })).toContainText('Sent to')

  // The tree says where and how far.
  const researching = async () => {
    await openTab(page, 'Research')
    return (
      (await row('Drill')
        .getByText(/^Researching [1-9]\d*% at Academy /)
        .count()) > 0
    )
  }
  await skipUntil(page, researching, 48)
  await page.screenshot({ path: join(shots, 'research-tab-drill.png') })
})
