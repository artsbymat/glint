// Run against a Glint executable. Serve the built fixture at a nested path.
import assert from "node:assert/strict"
import { execFileSync } from "node:child_process"
import { cp, mkdtemp, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import { join, resolve } from "node:path"
import { chromium } from "playwright"

const root = await mkdtemp(join(tmpdir(), "glint-path-"))
const base = "https://example.invalid/garden/"
const browser = await chromium.launch()
try {
  await cp(new URL("../fixtures/subpath/content", import.meta.url), join(root, "content"), { recursive: true })
  await writeFile(join(root, "glint.config.yaml"), `configuration:
  baseUrl: example.invalid/garden
  enableSPA: true
  theme: {fontOrigin: local}
plugins: {explicit-publish: false}
`)
  execFileSync(resolve(process.argv[2]), ["build", "--no-og"], { cwd: root })
  for (const javaScriptEnabled of [true, false]) {
    const page = await browser.newPage({ javaScriptEnabled })
    page.setDefaultTimeout(8000)
    await page.route("**/*", route => {
      const url = route.request().url()
      if (!url.startsWith(base)) return route.abort()
      const name = new URL(url).pathname.slice("/garden/".length) || "index"
      const file = name.includes(".") ? name : name + ".html"
      return route.fulfill({ path: join(root, "public", file) }).catch(() => route.abort())
    })
    await page.goto(base, { waitUntil: "networkidle" })
    if (javaScriptEnabled) await page.evaluate(() => window.initialPage = true)
    await page.locator("article a.internal").first().click()
    await page.waitForURL(base + "team/topic")
    await page.locator("article").getByText("deployment home").waitFor()
    if (javaScriptEnabled) assert.equal(await page.evaluate(() => window.initialPage), true)
    await page.goBack()
    await page.waitForURL(base)
    await page.goForward()
    await page.waitForURL(base + "team/topic")
    await page.close()
  }
} finally {
  await browser.close()
  await rm(root, { recursive: true })
}
