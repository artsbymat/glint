// Pass the built fixtures/excalidraw directory and optionally the original
// Obsidian light Map SVG exported at padding 16 with embedded font data.
import assert from "node:assert/strict"
import {readFile} from "node:fs/promises"
import {join} from "node:path"
import {chromium} from "playwright"

const browser = await chromium.launch()
try {
  const page = await browser.newPage()
  const errors = []
  const fonts = []
  const external = []
  page.on("pageerror", error => errors.push(error.message))
  await page.route("**/*", async route => {
    const file = new URL(route.request().url()).pathname.slice(1)
    if (new URL(route.request().url()).origin !== "https://fixture.invalid") {
      external.push(route.request().url())
      return route.abort()
    }
    if (/^component-[a-f0-9]+\.css$/.test(file)) {
      return route.fulfill({path:join(process.argv[2],file),contentType:"text/css"})
    }
    if (/^static\/excalidraw\/Excalifont-Regular-[a-f0-9]+\.woff2$/.test(file)) {
      fonts.push(file)
      return route.fulfill({path:join(process.argv[2],file),contentType:"font/woff2"})
    }
    if (file === "map.excalidraw") return route.fulfill({body:"Destination",contentType:"text/html"})
    if (!["index.html", "flow.excalidraw.html", "geometry.excalidraw.html", "boundary.excalidraw.html"].includes(file)) return route.abort()
    const body = await readFile(join(process.argv[2], file),"utf8")
    assert.doesNotMatch(body,/SENTINEL|obsidian:\/\//)
    await route.fulfill({body,contentType:"text/html"})
  })
  await page.goto("https://fixture.invalid/index.html")
  const viewers = page.locator("glint-drawing")
  assert.equal(await viewers.count(),2)
  assert.equal(await viewers.last().locator("button").count(),0)
  const svg = viewers.first().locator("svg")
  if (process.argv[3]) {
    const reference = await readFile(process.argv[3],"utf8")
    const map = viewers.last().locator("svg")
    assert.equal(await map.getAttribute("viewBox"), "-16 -16 202 162")
    // SVG image documents cannot load external URLs. Give the rasterizer
    // the same local Latin subset used by the page for the label "Map".
    const subset = fonts.find(file => file.includes("a88b72a2"))
    assert.ok(subset)
    const data = (await readFile(join(process.argv[2],subset))).toString("base64")
    const diff = await map.evaluate(async (svg,{reference,data})=>{
      const clone = svg.cloneNode(true)
      const style = document.createElementNS(svg.namespaceURI,"style")
      style.textContent = `@font-face{font-family:GlintExcalifont;src:url(data:font/woff2;base64,${data})}`
      clone.prepend(style)
      const canvas = document.createElement("canvas")
      canvas.width=202
      canvas.height=162
      const ctx=canvas.getContext("2d")
      async function pixels(source) {
        const image=new Image()
        image.src="data:image/svg+xml;charset=utf-8,"+encodeURIComponent(source)
        await image.decode()
        ctx.fillStyle="#fff"
        ctx.fillRect(0,0,202,162)
        ctx.drawImage(image,0,0,202,162)
        return ctx.getImageData(0,0,202,162).data
      }
      const a=await pixels(reference)
      const b=await pixels(new XMLSerializer().serializeToString(clone))
      let changed=0
      for(let i=0;i<a.length;i+=4) {
        if(a[i]!==b[i] || a[i+1]!==b[i+1] || a[i+2]!==b[i+2]) changed++
      }
      return changed
    },{reference,data})
    console.log(`Map RGB differences: ${diff} / 32724 pixels`)
  }
  const initial = await svg.getAttribute("viewBox")
  await viewers.first().getByRole("button",{name:"Zoom in"}).click({timeout:3000})
  assert.notEqual(await svg.getAttribute("viewBox"),initial)
  await viewers.first().getByRole("button",{name:"Fit drawing"}).click()
  assert.equal(await svg.getAttribute("viewBox"),initial)
  await page.goto("https://fixture.invalid/flow.excalidraw.html")
  assert.equal(await viewers.count(),1)
  assert.equal(await svg.locator("a").getAttribute("href"),"/map.excalidraw")
  assert.equal(await viewers.locator("input,textarea,[contenteditable]").count(),0)
  await page.goto("https://fixture.invalid/geometry.excalidraw.html")
  assert.equal(await svg.getAttribute("viewBox"), "-46 -46 352 297")
  const loaded = await page.evaluate(async () => {
    await document.fonts.ready
    return [...document.fonts].some(face => face.family === "GlintExcalifont" && face.status === "loaded")
  })
  assert.ok(loaded && fonts.length, "Expected an emitted Excalifont subset")
  assert.equal(await svg.locator("iframe,foreignObject,script").count(),0)
  assert.equal(await svg.locator("a").count(),2)
  const local = svg.locator('a[href="/map.excalidraw"]')
  const remote = svg.locator('a[href="https://example.org/preview"]')
  assert.equal(await remote.getAttribute("rel"),"noopener noreferrer")
  assert.equal(await remote.getAttribute("target"),"_blank")
  assert.deepEqual(external.filter(url => url.startsWith("https://example.org/")), [])
  // Native SVG links use the same transform as the scene, including camera changes.
  for (const scale of [1, 1.25]) {
    if (scale > 1) await viewers.getByRole("button",{name:"Zoom in"}).click()
    assert.ok(await local.evaluate(anchor => {
      const rect = anchor.querySelector("rect")
      const center = new DOMPoint(60,24).matrixTransform(rect.getScreenCTM())
      return document.elementFromPoint(center.x,center.y)?.closest("a") === anchor
    }))
  }
  await local.focus()
  await page.keyboard.press("Enter")
  await page.waitForURL("https://fixture.invalid/map.excalidraw",{timeout:3000})
  await page.goto("https://fixture.invalid/boundary.excalidraw.html")
  assert.match(await svg.textContent(), /Public projection/)
  assert.equal(await svg.locator("a,image,iframe,script,foreignObject,[onload],[onerror]").count(),0)
  assert.equal(await page.evaluate(() => window.injected), undefined)
  assert.deepEqual(external.filter(url => new URL(url).hostname === "denied.invalid"), [])
  assert.deepEqual(errors,[])
} finally {
  await browser.close()
}
