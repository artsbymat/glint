// Pass the output directory built from fixtures/excalidraw.
import assert from "node:assert/strict"
import {readFile} from "node:fs/promises"
import {join} from "node:path"
import {chromium} from "playwright"

const browser = await chromium.launch()
try {
  const page = await browser.newPage()
  const errors = []
  page.on("pageerror", error => errors.push(error.message))
  await page.route("**/*", async route => {
    const file = new URL(route.request().url()).pathname.slice(1)
    if (!["index.html", "flow.excalidraw.html"].includes(file)) return route.abort()
    const body = await readFile(join(process.argv[2], file),"utf8")
    assert.doesNotMatch(body,/SENTINEL|obsidian:\/\//)
    await route.fulfill({body,contentType:"text/html"})
  })
  await page.goto("https://fixture.invalid/index.html")
  const viewers = page.locator("glint-drawing")
  assert.equal(await viewers.count(),2)
  assert.equal(await viewers.last().locator("button").count(),0)
  const svg = viewers.first().locator("svg")
  const initial = await svg.getAttribute("viewBox")
  await viewers.first().getByRole("button",{name:"Zoom in"}).click({timeout:3000})
  assert.notEqual(await svg.getAttribute("viewBox"),initial)
  await viewers.first().getByRole("button",{name:"Fit drawing"}).click()
  assert.equal(await svg.getAttribute("viewBox"),initial)
  await page.goto("https://fixture.invalid/flow.excalidraw.html")
  assert.equal(await viewers.count(),1)
  assert.equal(await svg.locator("a").getAttribute("href"),"/map.excalidraw")
  assert.equal(await viewers.locator("input,textarea,[contenteditable]").count(),0)
  assert.deepEqual(errors,[])
} finally {
  await browser.close()
}
