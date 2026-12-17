import { expect, type Locator, type Page } from '@playwright/test'

/**
 * What the flows do over and over: open a tab or a resident, skip game time with the Creative
 * bar, and find a place on the map. The map is one canvas, so a place is found the way a Player
 * finds it: by pointing at the map and reading what the screen says about the tile under the
 * pointer (the readout under the minimap) and, while an order waits for a place, the pick banner
 * ("House here", "No room for a house: …").
 */

/** A point on the screen over the map, and the tile under it. */
export interface Spot {
  x: number
  y: number
  tile: { x: number; y: number }
  /** The readout's line for the tile, e.g. `Plains · 404, 389 · held by Smoke · middle zoom`. */
  readout: string
}

export const sidebar = (page: Page) => page.getByRole('complementary', { name: 'Sidebar' })
export const tools = (page: Page) => page.getByRole('navigation', { name: 'Tools' })
/** The card of what is picked in unit control mode (the command bar). */
export const card = (page: Page) => page.getByRole('region', { name: 'Selection' })
/** The card in the dock: a realm order's, a building's or a tile's. */
export const dockCard = (page: Page) => page.getByRole('complementary', { name: 'Selection' })
/** On a phone, the handle of the card's bottom sheet; its name says the sheet's height. */
export const sheetHandle = (page: Page) => page.getByRole('button', { name: /^Card height: / })
export const creativeBar = (page: Page) =>
  page.getByRole('toolbar', { name: 'Creative time controls' })
/** The banner while an order waits for a place: "Click where …", on a touch screen "Tap where …". */
export const pickBanner = (page: Page) =>
  page.getByRole('status').filter({ hasText: /^(Click|Tap) / })

/**
 * Whether the page has the phone layout (ADR 0012; `PHONE_QUERY` in the client): narrower than a
 * tablet. The phone flows (T126.3) run at 375 by 812 with touch.
 */
const onPhone = (page: Page) => (page.viewportSize()?.width ?? Infinity) <= 640

/**
 * What keeps a control from a finger: off the screen (once scrolled to) or under another element
 * at its middle. Empty when it is in reach.
 */
async function outOfReach(page: Page, target: Locator): Promise<string> {
  const screen = page.viewportSize()
  const box = await target.boundingBox()
  if (!box || !screen) return 'not on the screen'
  const off =
    box.x < -0.5 ||
    box.y < -0.5 ||
    box.x + box.width > screen.width + 0.5 ||
    box.y + box.height > screen.height + 0.5
  if (off) {
    const [x, y, w, h] = [box.x, box.y, box.width, box.height].map(Math.round)
    return `off the ${screen.width} by ${screen.height} screen: ${w} by ${h} at ${x}, ${y}`
  }
  return target.evaluate((el) => {
    const r = el.getBoundingClientRect()
    const hit = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)
    if (!hit || el === hit || el.contains(hit)) return ''
    const what = hit.getAttribute('aria-label') ?? hit.getAttribute('class') ?? ''
    return `under another element: ${hit.tagName.toLowerCase()} ${what}`
  })
}

/**
 * Fails unless a control is all on the screen and nothing covers its middle, once scrolled to
 * (T126.3: nothing a flow needs is off screen or under another element at 375 by 812).
 */
export async function expectInReach(page: Page, target: Locator) {
  await target.scrollIntoViewIfNeeded()
  // A sheet or a panel may still be sliding into place.
  await expect.poll(() => outOfReach(page, target), { message: `${target}` }).toBe('')
}

/** Presses a control as the Player would: a click, on a phone a tap once it is in reach. */
export async function press(page: Page, target: Locator) {
  if (!onPhone(page)) return target.click()
  await expectInReach(page, target)
  await target.tap()
}

/** A sidebar tab's button; its name gains ", something new" while it holds something unseen. */
export const tabButton = (page: Page, name: string) =>
  tools(page).getByRole('button', { name: new RegExp(`^${name}(, something new)?$`) })

/** The sidebar tabs' panels that are open (on a phone one fills the screen under the top bar). */
const openPanels = (page: Page) => sidebar(page).locator('section.side-panel:not([hidden])')

/**
 * Opens a sidebar tab, or leaves it open if it is. On a phone the strip gives way to the menu
 * button at the top left (ADR 0012), whose list holds the tabs.
 */
export async function openTab(page: Page, name: string) {
  if (onPhone(page)) {
    const panel = openPanels(page).and(page.getByRole('region', { name, exact: true }))
    if ((await panel.count()) > 0) return
    await press(page, page.getByRole('button', { name: /^Menu(, something new)?$/ }))
    const menu = page.getByRole('navigation', { name: 'Menu' })
    await press(page, menu.getByRole('button', { name: new RegExp(`^\\W*${name}$`) }))
    await expect(menu).toHaveCount(0)
    await expect(panel).toBeVisible()
    return
  }
  const button = tabButton(page, name)
  if ((await button.getAttribute('aria-pressed')) !== 'true') await button.click()
  await expect(button).toHaveAttribute('aria-pressed', 'true')
}

/**
 * Folds the open sidebar tab, so the map is free again; on a phone with the open tab's ✕, if it
 * is still open (picking a resident from Residents folds it there).
 */
export async function closeTab(page: Page) {
  if (onPhone(page)) {
    const close = openPanels(page).getByRole('button', { name: /^Close / })
    if ((await close.count()) > 0) await press(page, close.first())
    await expect(openPanels(page)).toHaveCount(0)
    return
  }
  const open = tools(page).getByRole('button', { pressed: true })
  if ((await open.count()) > 0) await open.first().click()
  await expect(tools(page).getByRole('button', { pressed: true })).toHaveCount(0)
}

/** Switches the control mode (ADR 0041). */
export async function controlMode(page: Page, mode: 'Unit' | 'Realm') {
  const radio = page.getByRole('radio', { name: mode })
  await press(page, radio)
  await expect(radio).toBeChecked()
}

/**
 * Who to pick (`pickResident`) when picking them must go into their city's view: one at work on the
 * city's farm, or a scholar at its Academy, where the research flows may have sent the last farmer
 * who isn't the Leader. The first resident can be anywhere: the flows before have sent them walking, each
 * from where the last one left them, and picking someone beyond the view's edge rightly stays in
 * the overview (`CONTEXT.md`: City view; #1810).
 */
export const IN_REACH = { doing: /Working the farm|Researching|Waiting: no topic/ }

/**
 * Picks a resident from the Residents tab, the `nth` who isn't the Leader (rows keep the list's
 * order), of those whose row says they are `doing` that if given, and folds the tab again.
 * Returns their name.
 */
export async function pickResident(
  page: Page,
  { nth = 0, doing }: { nth?: number; doing?: string | RegExp } = {},
): Promise<string> {
  await controlMode(page, 'Unit')
  await openTab(page, 'Residents')
  const list = sidebar(page).getByRole('region', { name: 'Residents', exact: true }).last()
  let rows = list.getByRole('button', { name: /years/ }).filter({ hasNotText: 'Leader' })
  if (doing) rows = rows.filter({ hasText: doing })
  const row = rows.nth(nth)
  const name = /^\S+/.exec(await row.innerText())?.[0] ?? ''
  expect(name).not.toBe('')
  await press(page, row)
  await expect(card(page).getByRole('heading', { level: 2, name })).toBeVisible()
  await closeTab(page)
  return name
}

/** The bar that says which city's view the map is in; none in the overview. */
export const cityBar = (page: Page) => page.getByRole('region', { name: 'City view' })

/**
 * Goes into the view of the realm's first city from the Cities tab, if the map isn't in it: a tab
 * starts in the overview, which draws a city as its emblem, unless the realm is new.
 */
export async function enterCity(page: Page) {
  await openTab(page, 'Cities')
  const row = sidebar(page).getByRole('list', { name: 'Your cities' }).getByRole('listitem').first()
  const enter = row.getByRole('button', { name: /^Enter / })
  if ((await enter.count()) > 0) await press(page, enter)
  await closeTab(page)
  await expect(cityBar(page)).toBeVisible()
}

/** Goes back to the overview. */
export async function leaveCity(page: Page) {
  await press(page, cityBar(page).getByRole('button', { name: 'Leave' }))
  await expect(cityBar(page)).toHaveCount(0)
}

/** The game time the Creative bar shows. */
const gameTime = (bar: Locator) => bar.getByText(/^Year \d+ · Day \d+ · \d+:\d+$/)

/** The readout under the minimap: the tile under the pointer, ending in the zoom tier. */
const readoutOf = (page: Page) => page.getByText(/(far|middle|close) zoom$/)

/** Runs game time ahead with the Creative bar and waits until the skip is done. */
export async function skipAhead(page: Page, amount: number, unit: 'hours' | 'days') {
  const bar = creativeBar(page)
  const form = bar.getByRole('form', { name: 'Skip ahead' })
  await form.getByLabel('How many').fill(String(amount))
  await form.getByLabel('Unit').selectOption(unit)
  const before = await gameTime(bar).innerText()
  await press(page, form.getByRole('button', { name: 'Skip ahead' }))
  // While it runs the form gives way to its progress; then it comes back, the clock moved on.
  await expect(bar.getByRole('form', { name: 'Skip ahead' })).toBeVisible({ timeout: 120_000 })
  await expect(gameTime(bar)).not.toHaveText(before)
}

/**
 * Skips game time an hour at a time until `done` holds, at most `hours` hours, so a flow waits
 * only as long as the world needs.
 */
export async function skipUntil(page: Page, done: () => Promise<boolean>, hours = 24) {
  for (let hour = 0; hour < hours; hour++) {
    if (await done()) return
    await skipAhead(page, 1, 'hours')
  }
  expect(await done(), `still not done after ${hours} game hours`).toBe(true)
}

/** What the readout under the minimap says about the tile under the pointer, if it is one. */
async function readTile(page: Page): Promise<Pick<Spot, 'tile' | 'readout'> | undefined> {
  const readout = await readoutOf(page).innerText()
  const at = /(\d+), (\d+)/.exec(readout)
  return at ? { tile: { x: Number(at[1]), y: Number(at[2]) }, readout } : undefined
}

/** Whether the map's canvas itself is at a point of the screen, not a panel over it. */
async function mapAt(page: Page, x: number, y: number): Promise<boolean> {
  return page.evaluate(
    ({ px, py }) => {
      const hit = document.elementFromPoint(px, py)
      return hit instanceof HTMLCanvasElement && !!hit.closest('[aria-label="World map"]')
    },
    { px: x, py: y },
  )
}

/**
 * Points at the map, ring by ring outwards from its middle, until `fits` accepts what the screen
 * says about the tile (its readout line and, while an order waits for a place, the pick banner).
 * Only points where the map is uncovered count, so a click there lands on it.
 */
export async function findSpot(
  page: Page,
  fits: (said: { readout: string; banner: string }) => boolean,
  { step = 24, rings = 14, from = 0 } = {},
): Promise<Spot> {
  const box = await page.getByRole('img', { name: 'World map' }).boundingBox()
  if (!box) throw new Error('The map is not on the screen')
  const cx = box.x + box.width / 2
  const cy = box.y + box.height / 2
  const banner = pickBanner(page)
  for (let ring = from; ring <= rings; ring++) {
    for (let i = -ring; i <= ring; i++) {
      for (const [dx, dy] of [
        [i, -ring],
        [i, ring],
        [-ring, i],
        [ring, i],
      ] as const) {
        if (Math.abs(dx) !== ring && Math.abs(dy) !== ring) continue
        const x = cx + dx * step
        const y = cy + dy * step
        if (!(await mapAt(page, x, y))) continue
        await page.mouse.move(x, y)
        const tile = await readTile(page)
        if (!tile) continue
        const said = (await banner.count()) > 0 ? await banner.innerText() : ''
        if (fits({ readout: tile.readout, banner: said })) return { x, y, ...tile }
      }
    }
  }
  throw new Error('No place on the map on screen fits')
}

/** The tile under a point of the screen, read from the readout after pointing there. */
async function tileAt(page: Page, x: number, y: number) {
  // The map reads the tile on a pointer move, so the pointer comes from beside it.
  await page.mouse.move(x - 2, y)
  await page.mouse.move(x, y)
  const tile = await readTile(page)
  if (!tile) throw new NoTile(x, y)
  return tile.tile
}

/** The pointer is on no tile: a panel has come over that point of the map since it was found. */
class NoTile extends Error {
  constructor(x: number, y: number) {
    super(`No tile under ${x}, ${y}`)
  }
}

/**
 * Brings a tile under the pointer, wherever the camera went since (it follows a picked resident):
 * it reads the tile in the middle of the map, drags the map by the difference and corrects until
 * the readout names the tile. Returns where it now is on the screen.
 */
async function showTile(page: Page, tile: { x: number; y: number }): Promise<Spot> {
  // A banner that arrives with the new game day (the Horse offer) pushes the cards down over the
  // point just found free: look for a free point again, a few times.
  for (let tries = 0; ; tries++) {
    try {
      return await showTileOnce(page, tile)
    } catch (error) {
      if (!(error instanceof NoTile) || tries >= 3) throw error
      await page.waitForTimeout(250)
    }
  }
}

async function showTileOnce(page: Page, tile: { x: number; y: number }): Promise<Spot> {
  const box = await page.getByRole('img', { name: 'World map' }).boundingBox()
  if (!box) throw new Error('The map is not on the screen')
  // Far out the map draws regions, not buildings: zoom in to the middle tier first (on a phone,
  // where zoom is pinch only, with the wheel).
  for (let i = 0; i < 8 && (await page.getByText(/far zoom$/).count()) > 0; i++) {
    if (onPhone(page)) {
      const over = await findSpot(page, () => true, { rings: 6 })
      await page.mouse.move(over.x, over.y)
      await page.mouse.wheel(0, -240)
    } else {
      await page.getByRole('button', { name: 'Zoom in' }).click()
    }
  }
  // A point of the map no panel covers, near its middle.
  const free = await findSpot(page, () => true, { rings: 6 })
  // The tile's width on the screen, from a second uncovered point beside the free one (on a phone
  // little of the map is uncovered).
  const a = await tileAt(page, free.x, free.y)
  let side = 96
  for (const s of [96, -96, 48, -48]) {
    if (await mapAt(page, free.x + s, free.y)) {
      side = s
      break
    }
  }
  const b = await tileAt(page, free.x + side, free.y)
  const scale = side / (b.x - a.x || Math.sign(side))
  let x = free.x
  let y = free.y
  let drags = 0
  for (let tries = 0; tries < 10; tries++) {
    // A step that went under a panel reads nothing there: back to the free point, and drag.
    const covered = !(await mapAt(page, x, y))
    if (covered) {
      x = free.x
      y = free.y
    }
    const at = await tileAt(page, x, y)
    if (at.x === tile.x && at.y === tile.y) {
      const readout = (await readTile(page))?.readout ?? ''
      return { x, y, tile, readout }
    }
    const dx = (tile.x - at.x) * scale
    const dy = (tile.y - at.y) * scale
    if (drags < 4 && (covered || Math.hypot(dx, dy) > scale * 2)) {
      drags++
      // Far: drag the map so the tile comes to the free point (a drag pans in unit mode).
      const to = { x: x - dx, y: y - dy }
      const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v))
      const end = {
        x: clamp(to.x, box.x + 20, box.x + box.width - 20),
        y: clamp(to.y, box.y + 20, box.y + box.height - 20),
      }
      await page.mouse.move(x, y)
      await page.mouse.down()
      await page.mouse.move(end.x, end.y, { steps: 8 })
      await page.mouse.up()
    } else {
      // Near: step the pointer instead, a tile's width at a time. Far still: the map is held to
      // the city it is in the view of, so the pointer goes all the way.
      const step = Math.hypot(dx, dy) > scale * 2 ? Infinity : scale
      x += Math.sign(dx) * Math.min(Math.abs(dx), step)
      y += Math.sign(dy) * Math.min(Math.abs(dy), step)
    }
  }
  throw new Error(`Tile ${tile.x}, ${tile.y} could not be brought under the pointer`)
}

/**
 * Clicks a point of the map; on a phone taps it. While an order waits for a place a tap only
 * previews it (`pickTap` in the client) and Confirm on the pick banner picks it, as a Player's
 * finger does.
 */
async function hitMap(page: Page, x: number, y: number) {
  if (!onPhone(page)) return page.mouse.click(x, y)
  const picking = (await pickBanner(page).count()) > 0
  await page.touchscreen.tap(x, y)
  if (!picking) return
  // The tap shows its preview and Confirm; should the page take it for a pointer's click, it
  // picks at once and the banner goes.
  const confirm = pickBanner(page).getByRole('button', { name: 'Confirm' })
  const after = async () =>
    (await pickBanner(page).count()) === 0 ? 'picked' : (await confirm.isVisible()) ? 'preview' : ''
  await expect.poll(after).not.toBe('')
  expect(await after(), 'a tap while picking previews the tile first').toBe('preview')
  await press(page, confirm)
  await expect(pickBanner(page)).toHaveCount(0)
}

/** Clicks a tile, bringing it on the screen first. */
export async function clickTile(page: Page, tile: { x: number; y: number }) {
  const spot = await showTile(page, tile)
  await hitMap(page, spot.x, spot.y)
}

/** Clicks a spot found just before; the tile under the pointer must still be the one found. */
export async function clickSpot(page: Page, spot: Spot) {
  const at = await tileAt(page, spot.x, spot.y)
  expect(at).toEqual(spot.tile)
  await hitMap(page, spot.x, spot.y)
}

/** Opens every tab of a tab list in turn; each must show its panel without an error. */
export async function everyTab(tabs: Locator) {
  const names = await tabs.getByRole('tab').allInnerTexts()
  expect(names.length).toBeGreaterThan(0)
  for (const name of names) {
    const tab = tabs.getByRole('tab', { name: name.trim(), exact: true })
    await tab.click()
    await expect(tab).toHaveAttribute('aria-selected', 'true')
  }
  return names
}

/** The tile a text names as "at x, y" or "at (x, y)". */
export function tileIn(text: string): { x: number; y: number } {
  const at = /at \(?(\d+), (\d+)\)?/.exec(text)
  if (!at) throw new Error(`No tile in "${text}"`)
  return { x: Number(at[1]), y: Number(at[2]) }
}
