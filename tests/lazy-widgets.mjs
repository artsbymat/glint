import assert from "node:assert/strict"
import { chromium } from "playwright"

// Use the layout-and-spa fixture with the benchmark configuration.
const base = new URL(process.argv[2])
const browser = await chromium.launch()
try {
  const page = await browser.newPage({ viewport: { width: 390, height: 300 } })
  page.setDefaultTimeout(10000)
  const session = await page.context().newCDPSession(page)
  await session.send("Performance.enable")
  const scriptMs = async () => {
    const { metrics } = await session.send("Performance.getMetrics")
    return metrics.find(entry => entry.name === "ScriptDuration").value * 1000
  }
  const requests = []
  await page.route("**/*", route => {
    const url = new URL(route.request().url())
    if (url.origin !== base.origin) return route.abort()
    requests.push(url.pathname)
    return route.continue()
  })
  const count = index => requests.filter(path => path.includes("/scripts/script-" + index + "-")).length
  await page.goto(base.href, { waitUntil: "networkidle" })
  assert.equal(count(3), 0)
  assert.equal(count(6), 0)
  const beforeSearch = await scriptMs()
  await page.keyboard.press("/")
  await page.locator(".search-container.active").waitFor()
  const search = await scriptMs() - beforeSearch
  await page.keyboard.press("Escape")
  await page.locator("article a[data-slug=second]").first().click()
  await page.waitForURL("**/second")
  await page.locator(".search-button").first().click()
  await page.locator(".search-container.active").waitFor()
  assert.equal(count(3), 1)
  await page.keyboard.press("Escape")
  const beforeGraph = await scriptMs()
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.locator(".graph-container").first().scrollIntoViewIfNeeded()
  await page.waitForFunction(() => performance.getEntriesByType("resource")
    .some(entry => entry.name.includes("/scripts/script-6-")))
  assert.equal(count(6), 1)
  // The external renderer is blocked. Measure local bootstrap through import.
  await page.waitForLoadState("networkidle")
  console.log(JSON.stringify({ search, graph: await scriptMs() - beforeGraph }))
} finally {
  await browser.close()
}
