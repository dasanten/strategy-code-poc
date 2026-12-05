import { test as base, expect, type Cookie, type Page } from '@playwright/test'

/**
 * An answer a flow lets through while it waits for the `bug` issue that will stop it, named by
 * number so the allowance goes when the bug is fixed (T126.2: a client bug a flow finds is a `bug`
 * issue, not a fix in the flow).
 */
export interface WaitingFor {
  bug: number
  path: string
  status: number
}

/**
 * The browser tests' `test`: every flow fails on a console error, an uncaught error, a request
 * that failed or an answer of 400 or more, beyond the few a logged-out page expects (`EXPECTED`)
 * and those a file waits for (`test.use({ waitingFor: [...] })`). The problems are checked after
 * the flow, so a flow that passes its own steps still fails on one.
 */
export const test = base.extend<{ waitingFor: WaitingFor[]; problems: string[] }>({
  waitingFor: [[], { option: true }],
  problems: [
    async ({ page, waitingFor }, use) => {
      const problems: string[] = []
      for (const w of waitingFor) {
        test.info().annotations.push({ type: 'waiting for', description: `#${w.bug}` })
      }
      watch(page, problems, [...EXPECTED, ...waitingFor])
      await use(problems)
      // An error while rendering unmounts the app; `main.tsx` hands it to Sentry only, so the
      // console says nothing and the page is just empty (as #1738 left it).
      const root = page.locator('#root')
      if ((await root.count()) > 0 && (await root.evaluate((r) => r.childElementCount)) === 0) {
        problems.push('the page went blank: an error while rendering unmounted the app')
      }
      expect(problems, 'console errors and failed requests').toEqual([])
    },
    { auto: true },
  ],
})

export { expect }

/** What a page asks before anyone logs in, and the error the browser logs for it. */
const EXPECTED = [{ path: '/api/me', status: 401 }]

function expected(allowed: { path: string; status: number }[], url: string, status: number) {
  const { pathname } = new URL(url)
  return allowed.some((e) => e.path === pathname && e.status === status)
}

function watch(page: Page, problems: string[], allowed: { path: string; status: number }[]) {
  page.on('pageerror', (error) => problems.push(`uncaught: ${error.message}`))
  page.on('console', (message) => {
    if (message.type() !== 'error') return
    // The browser logs every answer of 400 or more as an error; those are judged by `response`.
    const url = message.location().url
    if (message.text().startsWith('Failed to load resource') && url) return
    problems.push(`console: ${message.text()}`)
  })
  page.on('requestfailed', (request) => {
    // A navigation away (or the test ending) cancels what is still loading.
    if (request.failure()?.errorText === 'net::ERR_ABORTED') return
    problems.push(`failed: ${request.method()} ${request.url()} ${request.failure()?.errorText}`)
  })
  page.on('response', (response) => {
    if (response.status() < 400 || expected(allowed, response.url(), response.status())) return
    problems.push(`answer ${response.status()}: ${response.request().method()} ${response.url()}`)
  })
}

/**
 * The session cookie of the last log-in, kept for the flows after it: the server takes at most
 * ten log-ins a minute from one address, fewer than the flows (desktop and phone) start.
 */
let session: Cookie[] = []

/**
 * Logs in as the test world's admin and founds their realm if it has none yet. A flow after the
 * first comes back on the session kept from it; once that session has ended (Log out), it logs in
 * again with the form.
 */
export async function logIn(page: Page) {
  const login = page.getByRole('region', { name: 'Log in' })
  const map = page.getByRole('img', { name: 'World map' })
  if (session.length > 0) {
    await page.context().addCookies(session)
    const me = page.waitForResponse((r) => new URL(r.url()).pathname === '/api/me')
    await page.goto('/')
    if ((await me).ok()) return expect(map).toBeVisible()
  } else {
    await page.goto('/')
  }
  await login.getByLabel('Name').fill(process.env.BROWSER_USER ?? '')
  await login.getByLabel('Password').fill(process.env.BROWSER_PASSWORD ?? '')
  await login.getByRole('button', { name: 'Log in' }).click()
  const founding = page.getByRole('region', { name: 'Found your realm' })
  await expect(founding.or(map).first()).toBeVisible()
  if (await founding.isVisible()) {
    await founding.getByLabel('Realm name').fill('Smoke')
    await founding.getByRole('button', { name: 'Found the realm' }).click()
  }
  await expect(map).toBeVisible()
  session = await page.context().cookies()
}
