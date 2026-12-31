// Pass the build directory of fixtures/garden or fixtures/mobile-toc.
import assert from "node:assert/strict"
import { chromium } from "playwright"
import { serve } from "../rust/excalidraw-serve.mjs"

const { origin, close } = await serve(process.argv[2])
const browser = await chromium.launch()
try {
  const page = await browser.newPage({ viewport: { width: 320, height: 640 } })
  page.setDefaultTimeout(3000)
  await page.route("**/*", route => new URL(route.request().url()).origin === origin
    ? route.continue() : route.abort())
  await page.goto(origin)
  await page.evaluate(() => document.fonts.ready)
  const lines = await page.locator(".page-title a").evaluate(a => a.getClientRects().length)
  assert.ok(lines <= 2, `Site title split across ${lines} lines at 320px`)
  const search = page.getByRole("button", { name: "Search", exact: true })
  await search.click()
  await page.locator(".search-container input").first().waitFor()
  await page.keyboard.press("Escape")
  await page.setViewportSize({ width: 360, height: 740 })
  await search.locator("p").waitFor()
} finally {
  await browser.close()
  await close()
}
