import { join } from 'node:path'
import { expect, logIn, test } from './fixtures.js'
import { openTab } from './play.js'

// T135.3: the Research tab reads on a phone, filling the screen from the menu, a topic's card open
// under its row. The screenshot goes beside the run folder.
const shots = join(import.meta.dirname, '..', '..', '..', '.browser-test')

test('the Research tab on a phone', async ({ page }) => {
  await logIn(page)
  await openTab(page, 'Research')
  const tab = page.getByRole('region', { name: 'Research', exact: true })
  const tree = tab.getByRole('list', { name: 'Topic tree' })
  await expect(tree.getByRole('button', { name: /^Smelting: / })).toBeVisible()
  await tree.getByRole('button', { name: /^Smelting: / }).click()
  const smelting = tab.getByRole('region', { name: 'Smelting card' })
  await expect(smelting.getByRole('table', { name: 'What it takes' })).toBeVisible()
  // Nothing wider than the screen.
  const width = await tab.evaluate((el) => el.scrollWidth)
  expect(width).toBeLessThanOrEqual(375)
  await page.screenshot({ path: join(shots, 'research-tab-phone.png'), fullPage: true })
})
