import assert from "node:assert/strict"
import { chromium } from "playwright"

const base = new URL(process.argv[2])
const browser = await chromium.launch()
try {
  for (const saveData of [false, true]) {
    const page = await browser.newPage()
    await page.addInitScript(save => {
      Object.defineProperty(navigator, "connection", { value: { saveData: save } })
      window.requests = []
      const original = window.fetch
      window.fetch = (url, options) => {
        if (options?.priority === "low") window.requests.push(String(url))
        return original(url, options)
      }
    }, saveData)
    await page.route("**/*", route => new URL(route.request().url()).origin === base.origin
      ? route.continue() : route.abort())
    let destinations = 0
    page.on("request", request => {
      if (request.url() === new URL("second", base).href) destinations++
    })
    await page.goto(base.href, { waitUntil: "networkidle" })
    assert.deepEqual(await page.evaluate(() => requests), [])
    await page.evaluate(() => {
      for (const attrs of [{ href: "https://example.invalid/" }, { href: "#local" },
        { href: "image.png" }, { download: "x" }, { target: "frame" }]) {
        const a = Object.assign(document.createElement("a"), { href: "skip" }, attrs)
        document.body.append(a)
        a.focus()
      }
    })
    const link = page.locator("article a[data-slug=second]").first()
    await link.focus()
    await link.hover()
    await page.waitForTimeout(150)
    const requests = await page.evaluate(() => window.requests)
    assert.equal(requests.length, saveData ? 0 : 1)
    if (!saveData) assert.equal(new URL(requests[0]).pathname, new URL("second", base).pathname)
    await link.press("Enter")
    await page.waitForURL("**/second")
    assert.equal(destinations, 1, "Preview, focus and SPA must share one request")
    await page.goBack()
    await page.waitForURL(base.href)
    await page.close()
  }
} finally {
  await browser.close()
}
