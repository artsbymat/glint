// Pass the served layout-and-spa fixture URL with the benchmark configuration.
import assert from "node:assert/strict"
import { chromium } from "playwright"

const base = new URL(process.argv[2])
const browser = await chromium.launch()
try {
  const page = await browser.newPage({ viewport: { width: 390, height: 844 } })
  await page.route("**/*", route => new URL(route.request().url()).origin === base.origin
    ? route.continue() : route.abort())
  await page.goto(base.href, { waitUntil: "networkidle" })
  await page.evaluate(() => { window.initialDocument = document })
  const session = await page.context().newCDPSession(page)
  const listeners = async () => {
    const { result } = await session.send("Runtime.evaluate", {
      expression: `[window,document].map(target => Object.fromEntries(
        Object.entries(getEventListeners(target)).map(([type,items]) => [type,items.length])))`,
      includeCommandLineAPI: true, returnByValue: true
    })
    assert(Array.isArray(result.value), "Expected window and document listener counts")
    return result.value
  }
  const snapshots = []
  for (let round = 0; round < 6; round++) {
    await page.keyboard.press("/")
    await page.locator(".search-container.active").waitFor()
    await page.keyboard.press("Escape")
    for (const [label, next] of [["Open second page", "Return to the example"],
                                 ["Return to the example", "Open second page"]]) {
      await page.locator("main article").getByText(label, {exact:true}).first().click()
      await page.locator("main article").getByText(next, {exact:true}).first().waitFor()
    }
    assert(await page.evaluate(() => window.initialDocument === document))
    snapshots.push(await listeners())
  }
  console.log("Window and document listener counts", snapshots.map(pair =>
    pair.map(counts => Object.values(counts).reduce((sum, n) => sum + n, 0))))
  assert.deepEqual(snapshots.at(-1), snapshots[1])
} finally {
  await browser.close()
}
