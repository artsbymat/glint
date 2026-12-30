// Pass the built fixtures/excalidraw directory and optionally the original
// Obsidian light Map SVG exported at padding 16 with embedded font data.
import assert from "node:assert/strict"
import {readFile} from "node:fs/promises"
import {join} from "node:path"
import {launch} from "./excalidraw-browser.mjs"

const browser = await launch()
try {
  const page = await browser.newPage({deviceScaleFactor: 2,reducedMotion:"reduce"})
  const errors = []
  const fonts = []
  const external = []
  let videoRequests = 0
  page.on("pageerror", error => errors.push(error.message))
  await page.route("**/*", async route => {
    const file = new URL(route.request().url()).pathname.slice(1)
    if (new URL(route.request().url()).origin !== "https://fixture.invalid") {
      external.push(route.request().url())
      return route.abort()
    }
    if (/^(?:static\/)?[\w-]+\.css$/.test(file)) {
      return route.fulfill({path:join(process.argv[2],file),contentType:"text/css"})
    }
    if (/^(?:postscript|static\/scripts\/(?:drawing|viewer))-[a-f0-9]+\.js$/.test(file)) {
      return route.fulfill({path:join(process.argv[2],file),contentType:"text/javascript"})
    }
    if (/^static\/excalidraw\/[A-Za-z]+-Regular(?:-[A-Za-z0-9_-]+)?\.woff2$/.test(file)) {
      fonts.push(file)
      return route.fulfill({path:join(process.argv[2],file),contentType:"font/woff2"})
    }
    if (file === "sample.webm") {
      videoRequests++
      return route.fulfill({path:join(process.argv[2],file),contentType:"video/webm"})
    }
    if (file === "map.excalidraw") return route.fulfill({body:"Destination",contentType:"text/html"})
    if (!["index.html", "flow.excalidraw.html", "geometry.excalidraw.html", "boundary.excalidraw.html", "visual.excalidraw.html", "fonts.excalidraw.html", "text.excalidraw.html", "motion.excalidraw.html", "bindings.excalidraw.html"].includes(file)) return route.abort()
    const body = await readFile(join(process.argv[2], file),"utf8")
    assert.doesNotMatch(body,/SENTINEL|obsidian:\/\//)
    await route.fulfill({body,contentType:"text/html"})
  })
  await page.goto("https://fixture.invalid/index.html")
  const viewers = page.locator("glint-drawing")
  assert.equal(await viewers.count(),2)
  assert.equal(await viewers.last().locator("button").count(),0)
  const svg = viewers.first().locator(":scope > svg")
  if (process.argv[3]) {
    const reference = await readFile(process.argv[3],"utf8")
    const map = viewers.last().locator(":scope > svg")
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
  assert.equal(await svg.locator("a circle").count(), 1)
  const background = () => svg.evaluate(el => getComputedStyle(el).backgroundColor)
  await page.evaluate(() => document.documentElement.setAttribute("saved-theme", "dark"))
  assert.equal(await background(), "rgb(18, 18, 18)")
  await viewers.getByLabel("Drawing theme").selectOption("light")
  assert.equal(await background(), "rgb(255, 255, 255)")
  await viewers.getByLabel("Drawing theme").selectOption("auto")
  assert.equal(await background(), "rgb(18, 18, 18)")
  await page.goto("https://fixture.invalid/geometry.excalidraw.html")
  assert.equal(await svg.getAttribute("viewBox"), "-46 -46 352 297")
  const loaded = await page.evaluate(async () => {
    await document.fonts.ready
    return [...document.fonts].some(face => face.family === "GlintExcalifont" && face.status === "loaded")
  })
  assert.ok(loaded && fonts.length, "Expected an emitted Excalifont subset")
  assert.equal(await svg.locator("iframe,foreignObject,script").count(),0)
  assert.match(await svg.locator('[data-element="rejected"]').textContent(), /Unavailable/)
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
  // Site rules color and embolden links and text. Drawings keep their own values.
  assert.deepEqual(await svg.locator("text").evaluateAll(nodes => nodes.map(el => {
    const {fill,fontWeight} = getComputedStyle(el)
    const own = el.style.fill || getComputedStyle(el.parentElement).fill
    return fill===own && fontWeight==="400"
  }).filter(ok => !ok)),[])
  assert.equal(await remote.locator("text").first().evaluate(el => getComputedStyle(el).fill),"rgb(22, 56, 92)")
  await local.focus()
  await page.keyboard.press("Enter")
  await page.waitForURL("https://fixture.invalid/map.excalidraw",{timeout:3000})
  await page.goto("https://fixture.invalid/boundary.excalidraw.html")
  assert.match(await svg.textContent(), /Public projection/)
  assert.equal(await svg.locator("a,image,iframe,script,foreignObject,[onload],[onerror]").count(),0)
  assert.equal(await page.evaluate(() => window.injected), undefined)
  assert.deepEqual(external.filter(url => new URL(url).hostname === "denied.invalid"), [])
  await page.goto("https://fixture.invalid/visual.excalidraw.html")
  const root = viewers.locator(":scope > svg").first()
  const theme = viewers.getByLabel("Drawing theme")
  const paper = () => root.evaluate(el => getComputedStyle(el).backgroundColor)
  assert.equal(await root.getAttribute("data-original"), "light")
  await page.evaluate(() => document.documentElement.setAttribute("saved-theme", "dark"))
  assert.equal(await paper(), "rgb(18, 18, 18)")
  await viewers.getByRole("button", {name:"Zoom in"}).click()
  const camera = await root.getAttribute("viewBox")
  await theme.selectOption("dark")
  assert.equal(await paper(), "rgb(18, 18, 18)")
  assert.equal(await root.getAttribute("viewBox"), camera)
  await theme.selectOption("original")
  assert.equal(await paper(), "rgb(255, 255, 255)")
  await theme.selectOption("auto")
  assert.equal(await paper(), "rgb(18, 18, 18)")
  await page.evaluate(() => document.documentElement.setAttribute("saved-theme", "light"))
  assert.equal(await paper(), "rgb(255, 255, 255)")
  await viewers.getByRole("button", {name:"Fit drawing"}).click()
  assert.equal(await root.getAttribute("viewBox"), "-16 -36.5 272 212.5")
  assert.equal(await root.locator('[data-element="copy"] text').count(), 2)
  assert.equal(await root.locator('[data-element="turn"] path').count(), 5)
  assert.ok(await root.locator('[data-element="turn"] path').first().evaluate(p => p.getAttribute("d").split("C").length === 7))
  const pen = root.locator('[data-element="pen"] path')
  assert.ok(await pen.evaluate(path => {
    // The held end is wider than the light start of the stroke.
    const width = x => Array.from({length: 61}, (_, i) => i - 30)
      .filter(y => path.isPointInFill(new DOMPoint(x, y))).length
    return width(0) > 0 && width(0) < width(85)
  }))
  assert.ok(await root.locator('[data-element="stripe"]').evaluate(g => {
    const hit = x => {
      const p = new DOMPoint(x, 45).matrixTransform(g.getScreenCTM())
      return document.elementsFromPoint(p.x,p.y).some(el => g.contains(el))
    }
    return !hit(85) && hit(125)
  }))
  // Probe the rounded corner with a temporary hit target spanning the frame.
  assert.deepEqual(await root.locator('[data-element="stripe"]').evaluate(g => {
    const clip = g.closest("[clip-path]")
    const box = clip.previousElementSibling.firstElementChild
    const [x,y] = ["x","y"].map(name => Number(box.getAttribute(name)))
    const probe = document.createElementNS(clip.namespaceURI, "rect")
    probe.setAttribute("x",x)
    probe.setAttribute("y",y)
    probe.setAttribute("width","240")
    probe.setAttribute("height","130")
    clip.append(probe)
    try {
      return [1,5,9].map(offset => {
        const p = new DOMPoint(x+offset,y+offset).matrixTransform(clip.getScreenCTM())
        return document.elementsFromPoint(p.x,p.y).includes(probe)
      })
    } finally {
      probe.remove()
    }
  }), [false,true,true])
  await page.goto("https://fixture.invalid/fonts.excalidraw.html")
  const loadedFonts = await page.evaluate(async () => {
    await document.fonts.ready
    return [...document.fonts].filter(face => face.status === "loaded").map(face => face.family)
  })
  for (const family of ["Virgil", "Nunito", "Lilita", "ComicShanns", "Assistant"]) {
    assert.ok(loadedFonts.includes("Glint" + family), family)
  }
  // Only a wider substitute is squeezed into its saved width, at any scale.
  await page.goto("https://fixture.invalid/text.excalidraw.html")
  for (const width of [390,800,1600]) {
    await page.setViewportSize({width,height:900})
    await page.reload()
    assert.deepEqual(await root.evaluate(async svg => {
      await document.fonts.ready
      await new Promise(resolve => setTimeout(resolve,300))
      return [...svg.querySelectorAll("text[textLength]")].map(line => line.textContent)
    }),[])
  }
  await root.evaluate(async svg => {
    const host = svg.parentElement
    svg.querySelector("text").dataset.lineWidth = "40"
    host.remove()
    document.body.append(host)
  })
  await page.waitForFunction(() => document.querySelector("glint-drawing text").getAttribute("textLength")==="40")
  await page.setViewportSize({width:1280,height:720})
  await page.goto("https://fixture.invalid/fonts.excalidraw.html")
  await theme.selectOption("dark")
  const adaptive = root.locator('[data-element="adaptive"]')
  const original = root.locator('[data-element="original"]')
  assert.match(await adaptive.locator("image").getAttribute("href"), /^data:image\/svg\+xml;base64,/)
  assert.match(await adaptive.evaluate(el => getComputedStyle(el).filter), /invert/)
  assert.equal(await original.evaluate(el => getComputedStyle(el).filter), "none")
  await theme.selectOption("light")
  assert.equal(await adaptive.evaluate(el => getComputedStyle(el).filter), "none")
  await page.goto("https://fixture.invalid/bindings.excalidraw.html")
  assert.equal(await root.getAttribute("viewBox"), "-16 -16 412 192")
  const routePath = root.locator('[data-element="route"] path').first()
  const endpoints = await routePath.evaluate(path => {
    const local = path.getScreenCTM()
    const inverse = path.ownerSVGElement.getScreenCTM().inverse()
    return [0, path.getTotalLength()].map(distance => {
      const p = path.getPointAtLength(distance).matrixTransform(local).matrixTransform(inverse)
      return [Math.round(p.x), Math.round(p.y)]
    })
  })
  assert.deepEqual(endpoints, [[86,30],[294,130]])
  assert.match(await root.locator('[data-element="label"]').getAttribute("transform"), /^translate\(145 67\.5\)/)
  await page.emulateMedia({reducedMotion:"reduce"})
  await page.goto("https://fixture.invalid/motion.excalidraw.html")
  const animations = root.locator("image[data-animation]")
  assert.equal(await animations.count(), 2)
  const posters = await animations.evaluateAll(nodes => nodes.map(n => n.getAttribute("href")))
  assert.ok(await animations.evaluateAll(nodes => nodes.every(n =>
    n.getAttribute("href") !== n.dataset.animation && n.dataset.animation.startsWith("data:image/png;base64,"))))
  assert.equal(await root.locator("video,foreignObject").count(), 0)
  assert.equal(videoRequests, 0)
  assert.equal(await root.locator("[data-local-video]").count(), 1)
  await page.emulateMedia({reducedMotion:"no-preference"})
  await page.waitForFunction(() => [...document.querySelectorAll("glint-drawing image[data-animation]")]
    .every(n => n.getAttribute("href") === n.dataset.animation), null, {timeout:3000})
  await page.emulateMedia({reducedMotion:"reduce"})
  await page.waitForFunction(() => [...document.querySelectorAll("glint-drawing image[data-animation]")]
    .every(n => n.getAttribute("href") !== n.dataset.animation), null, {timeout:3000})
  assert.deepEqual(await animations.evaluateAll(nodes => nodes.map(n => n.getAttribute("href"))), posters)
  assert.equal(videoRequests, 0)
  await root.locator('a[href="/sample.webm"]').click({timeout:3000})
  await page.waitForFunction(() => document.querySelector("glint-drawing video")?.currentTime > 0, null, {timeout:5000})
  assert.ok(videoRequests > 0)
  const player = root.locator("video")
  assert.ok(await player.evaluate(v => v.controls && v.playsInline && !v.autoplay))
  await player.evaluate(v => v.pause())
  const position = await player.evaluate(v => v.currentTime)
  await theme.selectOption("dark")
  await viewers.getByRole("button", {name:"Zoom in"}).click()
  assert.equal(await player.evaluate(v => v.currentTime), position)
  assert.ok(!external.includes("https://example.org/movie.webm"))
  // Other site scripts are blocked above. The viewer must work without them.
  assert.deepEqual(errors.filter(error => !/^(Failed to fetch dynamically imported module|error loading dynamically imported module): https:\/\/fixture\.invalid\/static\/scripts\//.test(error)),[])
} finally {
  await browser.close()
}
