// Build fixtures/excalidraw/content, then pass the output directory.
// Checks embedded content, immediate external frames and local player activation.
import assert from "node:assert/strict"
import {launch} from "./excalidraw-browser.mjs"
import {serve} from "./excalidraw-serve.mjs"

const site = process.argv[2]
assert.ok(site, "Usage: node rust/excalidraw-embed-test.mjs SITE")
const {origin, close} = await serve(site)
const browser = await launch()
try {
  const errors = []
  // Every page gets its own context, so requests can be told apart.
  const open = async (path, options = {}) => {
    const context = await browser.newContext({viewport:{width:1500,height:1250},reducedMotion:"reduce",...options})
    const requests = []
    await context.route(url => url.origin !== origin, route => {
      const url = route.request().url()
      // Published notes load the KaTeX style and graph library from this host.
      if (url.startsWith("https://cdn.jsdelivr.net/")) return route.abort()
      requests.push(url)
      return route.fulfill({contentType:"text/html",body:"<p>Remote page</p>"})
    })
    const page = await context.newPage()
    page.on("pageerror",error => errors.push(error.message))
    await page.goto(origin+path)
    return {page, requests, context}
  }
  const item = (page,id) => page.locator(`glint-drawing > svg > g[data-element="${id}"], glint-drawing > svg > a > g[data-element="${id}"]`)
  const view = locator => locator.getAttribute("viewBox")
  const wheel = async (page,locator,camera,delta=120) => {
    const previous = camera && await view(camera)
    const {x,y,width,height} = await locator.boundingBox()
    await page.mouse.move(x+width/2,y+height/2)
    await page.mouse.wheel(0,delta)
    if (camera) await page.waitForFunction(([svg,old]) => svg.getAttribute("viewBox") !== old,
      [await camera.elementHandle(),previous])
  }

  await Promise.all([
    async function content() {
      const {page} = await open("/embeds.excalidraw")
      const note = item(page,"noteLive")
      for (const part of [".callout","table","input[type=checkbox][checked]",".katex","pre code"])
        assert.ok(await note.locator(part).count() > 0,`Notes keep ${part}`)
      await note.locator(".mermaid svg").first().waitFor({state:"attached"})
      await item(page,"mermaid1").locator(".mermaid svg").waitFor()
      assert.equal(await item(page,"mathOnes").locator(".katex").count(),1)
      assert.equal(await item(page,"notePart").getByText("Callout title").count(),0,"Sections omit the rest of the note")
      assert.equal(await item(page,"notePart").locator("glint-drawing").count(),1)
      assert.equal(await item(page,"noteBloc").getByText("The quick brown fox").count(),1)
      assert.equal(await item(page,"noteStil").locator(".drawing-note[inert]").count(),1)
      assert.equal(await item(page,"baseLive").locator("tbody a, td a").first().textContent(),"Rich")
      assert.deepEqual(await item(page,"wrapText").locator("text").allTextContents(),
        ["The quick brown","fox jumps over","the dog."])
      for (const id of ["missPdf1","missNote"]) {
        assert.equal((await item(page,id).textContent()).trim(),"Unavailable")
        assert.equal(await item(page,id).locator("a,iframe,image").count(),0)
      }
      const board = item(page,"boardLiv").locator("svg[data-drawing-canvas]")
      assert.equal(await board.locator("pattern .drawing-canvas-dot").count(),1)
      assert.equal(await board.locator(".drawing-canvas-text strong").textContent(),"canvas")
      assert.match(await board.locator(".drawing-canvas-edge").getAttribute("d"),/ C /)
      assert.ok(await board.locator(".drawing-canvas-group").count())
      await board.locator("iframe").contentFrame().getByText("Remote page").waitFor()
      assert.equal(await page.getByText("Absent note").count(),0)
      const ids = await page.locator("[id]").evaluateAll(all => all.map(el => el.id).filter(id => !id.startsWith("glint-")))
      const links = await page.locator('glint-drawing a[href^="#"]').evaluateAll(all => all.map(el => el.getAttribute("href").slice(1)))
      for (const link of links) assert.equal(ids.filter(id => id === link).length,1,`Fragment ${link} is unique`)
      // Four colored quarters identify the crop and the page rotation.
      const corners = id => item(page,id).locator("image").evaluate(async image => {
        const bitmap = await createImageBitmap(await (await fetch(image.getAttribute("href"))).blob())
        const context = new OffscreenCanvas(bitmap.width,bitmap.height).getContext("2d")
        context.drawImage(bitmap,0,0)
        const at = (x,y) => [...context.getImageData(bitmap.width*x,bitmap.height*y,1,1).data].slice(0,3).join()
        return [bitmap.width/bitmap.height,at(.1,.1),at(.9,.1),at(.1,.9),at(.9,.9)]
      })
      const [red,green,blue,yellow] = ["255,0,0","0,128,0","0,0,255","255,255,0"]
      assert.deepEqual(await corners("pdfCrop1"),[2,red,green,blue,yellow])
      assert.deepEqual(await corners("pdfTurn1"),[.5,blue,red,yellow,green])
      // The ring drawn over the crop stays above it.
      assert.equal(await item(page,"pdfMark1").evaluate(mark => {
        // Sample the stroke itself. Bounding boxes may include the stroke width.
        const path = mark.querySelector("path")
        const point = path.getPointAtLength(path.getTotalLength()/2).matrixTransform(path.getScreenCTM())
        return document.elementFromPoint(point.x,point.y)?.closest("[data-element]")?.dataset.element
      }),"pdfMark1")
      assert.equal(await page.locator("video,audio").count(),0)
    },
    async function activation() {
      const {page} = await open("/embeds.excalidraw")
      const host = page.locator("glint-drawing").first()
      const outer = host.locator(":scope > svg")
      const note = item(page,"noteLive").locator(":scope .drawing-note").first()
      const nested = item(page,"drawLive").locator("svg[data-nested]")
      const still = item(page,"drawStil").locator("svg[data-original]")
      let before = await view(outer)
      await wheel(page,note,outer)
      assert.notEqual(await view(outer),before,"The wheel pans the drawing over an inactive note")
      assert.equal(await note.evaluate(el => el.scrollTop),0)
      await host.locator(":scope > .drawing-controls").getByRole("button",{name:"Fit drawing"}).click()
      before = await view(outer)
      await note.click({position:{x:200,y:20}})
      await wheel(page,note)
      await page.waitForFunction(el => el.scrollTop > 0,await note.elementHandle())
      assert.equal(await view(outer),before,"An active note scrolls by itself")
      await page.keyboard.press("0")
      await page.keyboard.press("Escape")
      assert.equal(await page.evaluate(() => document.activeElement.localName),"glint-drawing")
      assert.equal(await page.locator("[data-active]").count(),0)

      const home = await view(nested)
      const other = await view(still)
      await nested.click()
      await wheel(page,nested,nested,-120)
      const zoomed = await view(nested)
      assert.notEqual(zoomed,home)
      const {x,y,width,height} = await nested.boundingBox()
      await page.mouse.move(x+20,y+20)
      await page.mouse.down()
      await page.mouse.move(x+60,y+50,{steps:3})
      await page.mouse.up()
      assert.notEqual(await view(nested),zoomed,"Dragging pans the nested drawing")
      assert.equal(await view(outer),before)
      assert.equal(await view(still),other)
      await page.keyboard.press("0")
      assert.equal(await view(nested),home)
      await page.keyboard.press("Escape")
      await wheel(page,nested,outer)
      assert.equal(await view(nested),home)
      assert.notEqual(await view(outer),before)
      await still.click()
      assert.equal(await page.locator("[data-active]").count(),0,"Images stay still")
      await nested.focus()
      await page.keyboard.press("Enter")
      assert.equal(await nested.getAttribute("data-active"),"")
      await page.keyboard.press("-")
      assert.notEqual(await view(nested),home)

      // A drawing inside a note has its own viewer. Escape walks back out.
      const inside = item(page,"notePart").locator("glint-drawing")
      const camera = await view(outer)
      await inside.focus()
      await page.keyboard.press("+")
      assert.equal(await view(outer),camera)
      await page.keyboard.press("Escape")
      assert.ok(await host.evaluate(el => document.activeElement === el))
    },
    async function players() {
      const {page, requests, context} = await open("/embeds.excalidraw")
      const card = id => page.locator(`glint-drawing > svg > a:has(> g[data-element="${id}"])`)
      const frame = id => item(page,id).locator("iframe")
      await frame("siteCard").contentFrame().getByText("Remote page").waitFor()
      const youtube = "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?start=65"
      await frame("tubeCard").contentFrame().getByText("Remote page").waitFor()
      await item(page,"boardLiv").locator("iframe").contentFrame().getByText("Remote page").waitFor()
      assert.deepEqual(requests.slice().sort(),["https://example.com/canvas","https://example.com/embedded",youtube].sort())
      assert.equal(await frame("tubeCard").getAttribute("src"),youtube)
      assert.equal(await frame("siteCard").getAttribute("sandbox"),"allow-scripts allow-same-origin allow-presentation")
      assert.equal(await frame("siteCard").getAttribute("referrerpolicy"),"no-referrer")
      const out = item(page,"siteCard").getByRole("link",{name:"Open in new tab"})
      assert.equal(await out.getAttribute("rel"),"noopener noreferrer")
      assert.equal(await out.getAttribute("href"),"https://example.com/embedded")
      const radius = id => item(page,id).locator(".drawing-frame")
        .evaluate(el => getComputedStyle(el).borderTopLeftRadius)
      assert.equal(await radius("siteCard"),"0px")
      assert.equal(await radius("tubeCard"),"32px")
      const theme = page.getByRole("combobox",{name:"Drawing theme"})
      const mathColor = () => item(page,"mathOnes").locator(".katex")
        .evaluate(el => getComputedStyle(el).color)
      await theme.selectOption("Light")
      assert.equal(await mathColor(),"rgb(0, 0, 0)")
      await theme.selectOption("Dark")
      assert.equal(await mathColor(),"rgb(237, 237, 237)")
      const filter = id => item(page,id).evaluate(el => getComputedStyle(el).filter)
      assert.equal(await filter("siteCard"),"none")
      assert.equal(await filter("tubeCard"),"none")
      await item(page,"siteCard").getByRole("button",{name:"Close"}).click()
      assert.equal(await frame("siteCard").count(),0)
      assert.equal(await card("siteCard").getAttribute("href"),"https://example.com/embedded")
      assert.match(await filter("siteCard"),/invert\(/)
      await card("siteCard").click({position:{x:60,y:60}})
      await frame("siteCard").contentFrame().getByText("Remote page").waitFor()
      assert.equal(await filter("siteCard"),"none")

      await card("audioOne").click({position:{x:60,y:20}})
      await page.waitForFunction(() => document.querySelector("glint-drawing audio")?.currentTime > 0)

      // Plain HTTP pages and sites that refuse frames remain links.
      for (const [id,url] of [["httpCard","http://example.com/plain"],["gistCard","https://gist.github.com/example/123"]]) {
        const [tab] = await Promise.all([context.waitForEvent("page"),card(id).click({position:{x:60,y:60}})])
        await tab.waitForURL(url)
        assert.equal(await tab.evaluate(() => opener),null)
        await tab.close()
        assert.equal(await frame(id).count(),0)
      }
      await page.locator("glint-drawing").first().evaluate(el => {
        document.dispatchEvent(new Event("prenav"))
        el.dataset.external = "false"
        document.dispatchEvent(new Event("nav"))
      })
      assert.equal(await page.locator("iframe").count(),0)
      const [tab] = await Promise.all([context.waitForEvent("page"),card("siteCard").click({position:{x:60,y:60}})])
      await tab.close()
      assert.equal(await frame("siteCard").count(),0,"The site option keeps external pages out")

      await page.evaluate(() => Object.defineProperty(navigator,"pdfViewerEnabled",{value:true}))
      await card("pdfLive1").click({position:{x:60,y:60}})
      assert.equal(await frame("pdfLive1").getAttribute("src"),origin+"/paper.pdf#page=1")
      // Leaving the page removes players before the markup is reused.
      await page.evaluate(() => document.dispatchEvent(new Event("prenav")))
      assert.equal(await page.locator("iframe,audio,video").count(),0)
      assert.equal(await page.locator("glint-drawing [tabindex] .drawing-note").count(),0)
      assert.equal(await card("pdfLive1").count(),1)
    },
    async function canvas() {
      const {page, requests} = await open("/board.canvas")
      const scene = page.locator('[data-node-id="scene"] glint-drawing')
      await scene.getByRole("button",{name:"Zoom in"}).waitFor()
      const before = await view(scene.locator(":scope > svg"))
      await scene.getByRole("button",{name:"Zoom in"}).click()
      assert.notEqual(await view(scene.locator(":scope > svg")),before)
      const partial = page.locator('[data-node-id="embeds"] glint-drawing')
      assert.ok(await partial.locator(".callout").count(),"Drawings in Canvas resolve their notes")
      assert.equal(await page.locator('[data-node-id="paper"] glint-drawing [data-element="PairOne"]').count(),1,
        "Notes in Canvas show their drawings")
      assert.equal(await partial.locator("[data-element=siteCard]").count(),0)
      assert.equal(await partial.locator("iframe").count(),0)
      assert.ok(requests.every(url => url === "https://example.com/canvas"))
      const group = page.locator(".canvas-node-group").first()
      assert.equal(await group.evaluate(el => getComputedStyle(el).borderTopStyle),"solid")
      assert.equal(await page.locator(".canvas-node-text strong").first().textContent(),"canvas")
      assert.match(await page.locator(".canvas-edge > path").first().getAttribute("d"),/ C /)
    },
    async function noscript() {
      const {page, requests} = await open("/embeds.excalidraw",{javaScriptEnabled:false})
      assert.ok(await item(page,"noteLive").getByText("Callout title").isVisible())
      assert.ok(await item(page,"pdfLive1").locator("image").isVisible())
      assert.equal(await page.locator('a[href="https://example.com/embedded"][rel="noopener noreferrer"]').count(),1)
      assert.equal(await page.locator('a[href="/tone.wav"]').count(),1)
      assert.equal(await item(page,"siteCard").locator("rect[data-embed]").getAttribute("rx"),"0")
      assert.equal(await item(page,"tubeCard").locator("rect[data-embed]").getAttribute("rx"),"32")
      assert.equal(await page.locator("iframe").count(),0)
      assert.deepEqual(requests,[])
    },
  ].map(check => check()))
  assert.deepEqual(errors,[])
  console.log("Embeds passed")
} finally {
  await browser.close()
  close()
}
