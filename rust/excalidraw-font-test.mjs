// Run from the repository root with the built Glint binary. Reuse licensed
// test fonts from the bundle without adding another copy to the fixture.
import assert from "node:assert/strict"
import {execFileSync} from "node:child_process"
import {copyFile, mkdir, mkdtemp, readFile, rm} from "node:fs/promises"
import {tmpdir} from "node:os"
import {join} from "node:path"
import {chromium} from "playwright"

const fixture = "fixtures/excalidraw/custom-fonts"
const bundle = "rust/app/src/units/drawing_fonts"
const work = await mkdtemp(join(tmpdir(), "glint-drawing-fonts-"))
const content = join(work, "content")
const site = join(work, "site")
let browser
try {
  await mkdir(join(content,"faces"), {recursive:true})
  await copyFile(join(fixture,"Type.excalidraw.md"), join(content,"Type.excalidraw.md"))
  await copyFile(join(bundle,"Virgil-Regular.woff2"), join(content,"faces/Hand.woff2"))
  await copyFile(join(bundle,"Assistant-Regular.woff2"), join(content,"faces/Print.woff2"))
  execFileSync(process.argv[2] || "rust/app/target/debug/glint", [
    "build","--no-og","-d",content,"-c",join(fixture,"glint.config.yaml"),"-o",site,
  ])
  const html = await readFile(join(site,"type.excalidraw.html"), "utf8")
  assert.doesNotMatch(html,/FONT_SENTINEL|org\.example:Print/)
  browser = await chromium.launch()
  const page = await browser.newPage({javaScriptEnabled:false})
  const fonts = []
  const external = []
  await page.route("**/*", route => {
    const url = new URL(route.request().url())
    if (url.origin !== "https://fixture.invalid") {
      external.push(url.hostname)
      return route.abort()
    }
    if (url.pathname === "/type.excalidraw") return route.fulfill({body:html,contentType:"text/html"})
    if (/^\/faces\/(hand|print)\.woff2$/.test(url.pathname)) {
      fonts.push(url.pathname)
      return route.fulfill({path:join(site,url.pathname),contentType:"font/woff2"})
    }
    return route.abort()
  })
  await page.goto("https://fixture.invalid/type.excalidraw")
  const families = await page.evaluate(async () => {
    await document.fonts.ready
    return [...document.fonts].filter(face => face.status === "loaded").map(face => face.family)
  })
  assert.equal(new Set(families.filter(name => name.startsWith("GlintLocal"))).size, 2)
  assert.deepEqual(fonts.sort(), ["/faces/hand.woff2", "/faces/print.woff2"])
  assert.ok(!external.includes("denied.invalid"))
} finally {
  await browser?.close()
  await rm(work,{recursive:true,force:true})
}
