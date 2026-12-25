// Build fixtures/excalidraw/content, then pass the output directory.
// Serves the site with its real scripts, including client-side navigation.
import assert from "node:assert/strict"
import {launch} from "./excalidraw-browser.mjs"
import {serve} from "./excalidraw-serve.mjs"

const site = process.argv[2]
assert.ok(site, "Usage: node rust/excalidraw-viewer-test.mjs SITE")
const {origin, close} = await serve(site)
const browser = await launch()
try {
  const context = await browser.newContext({viewport:{width:1280,height:800},reducedMotion:"reduce",
    permissions:["clipboard-read","clipboard-write"]})
  await context.route(url => url.origin !== origin, route => route.abort())
  const errors = []
  const open = async path => {
    const page = await context.newPage()
    page.on("pageerror",error => errors.push(error.message))
    await page.goto(origin+path)
    return page
  }
  const box = svg => svg.getAttribute("viewBox").then(value => value.split(" ").map(Number))
  const full = "-16 -36.5 1152 492.5"
  const reaches = (page,svg,expected) => page.waitForFunction(([el,expected]) => {
    const view = el.getAttribute("viewBox").split(" ").map(Number)
    return view.every((v,i) => Math.abs(v-expected[i]) < 6)
  },[svg,expected],{timeout:4000})
  // Rough strokes extend a little past the saved boxes, hence the tolerance.
  const pair = [404,34,304,112]

  const checkSidebar = async page => {
    const toggle = page.getByRole("button",{name:"Toggle sidebar"})
    const frame = page.locator('.page[data-frame="canvas"]')
    for (const expanded of [true,false]) {
      await toggle.click()
      assert.equal(await toggle.getAttribute("aria-expanded"),String(expanded))
      assert.equal(await frame.evaluate(el => el.classList.contains("canvas-sidebar-open")),expanded)
    }
  }

  // Standalone: deep links, history and session restoration.
  {
    const page = await open("/slides.excalidraw")
    const host = page.locator("glint-drawing")
    const svg = await host.locator(":scope > svg").elementHandle()
    assert.equal(await svg.getAttribute("viewBox"),full)
    assert.ok((await svg.boundingBox()).height > 600,"Standalone drawings fill the page")
    await checkSidebar(page)
    await page.getByRole("button",{name:"Zoom in"}).click()
    const zoomed = await box(svg)
    await page.locator('a[href$="#^PairOne"]').click()
    const single = [406,36,108,108]
    await reaches(page,svg,single)
    assert.equal(await host.locator("rect.drawing-target").count(),1)
    assert.equal(new URL(page.url()).hash,"#^PairOne")
    await page.goBack()
    await reaches(page,svg,zoomed)
    await page.goForward()
    await reaches(page,svg,single)
    await page.goBack()
    await reaches(page,svg,zoomed)
    await page.reload()
    await reaches(page,await page.$("glint-drawing > svg"),zoomed)
    await page.close()
    const targets = {"#^group=PairOne":pair, "#^group=pairtwo":pair, "#^frame=First%20Idea":[-24,-24,368,228], "#^frame=FrameB":[-24,-24,368,228],
      "#arealoose-ends":[-24,276,182,73], "#^missing":[-16,-36.5,1152,492.5], "#%E0%A4%A":[-16,-36.5,1152,492.5]}
    await Promise.all(Object.entries(targets).map(async ([hash,view]) => {
      const page = await open("/slides.excalidraw"+hash)
      // The frame box includes its name above the border.
      const svg = await page.$("glint-drawing > svg")
      if (hash.includes("frame")) await page.waitForFunction(el => el.viewBox.baseVal.width < 400 && el.viewBox.baseVal.y < -20,svg,{timeout:4000})
      else await reaches(page,svg,view)
      await page.close()
    }))
  }

  // Embeds: independent cameras, page scrolling, focus release and fullscreen.
  {
    const page = await open("/viewer")
    const host = page.locator("glint-drawing")
    assert.equal(await host.count(),5)
    const [first,second,partial,fixed,wrapped] = await host.all()
    const svg = viewer => viewer.locator(":scope > svg")
    assert.equal(await fixed.getByRole("button").count(),0)
    const size = async viewer => { const {width,height} = await svg(viewer).boundingBox(); return [width,height] }
    assert.deepEqual(await size(fixed),[240,120])
    assert.deepEqual(await size(wrapped),[300,200],"Controls keep explicit dimensions")
    assert.equal(await wrapped.evaluate(el => getComputedStyle(el).float),"left")
    assert.equal(await partial.getByText("Copy this").count(),1)
    assert.equal(await partial.locator('[data-element="PairOne"]').count(),0)
    assert.equal(await partial.getByRole("button",{name:"Present"}).count(),0)

    await svg(first).scrollIntoViewIfNeeded()
    const area = await svg(first).boundingBox()
    await page.mouse.move(area.x+area.width/2,area.y+area.height-20)
    let top = await page.evaluate(() => scrollY)
    await page.mouse.wheel(0,60)
    await page.waitForFunction(top => scrollY > top,top)
    assert.equal(await svg(first).getAttribute("viewBox"),full,"Unfocused embeds leave the wheel to the page")
    await page.mouse.click(area.x+area.width*.42,area.y+area.height*.55)
    assert.ok(await first.evaluate(el => el === document.activeElement))
    top = await page.evaluate(() => scrollY)
    await page.mouse.wheel(0,-60)
    await page.waitForFunction(([el,full]) => el.getAttribute("viewBox") !== full,[await svg(first).elementHandle(),full])
    assert.equal(await page.evaluate(() => scrollY),top)
    assert.equal(await svg(second).getAttribute("viewBox"),full,"Cameras are independent")
    // Escape releases the wheel from the viewer and from its buttons.
    for (const focus of [() => first.focus(), () => first.getByRole("button",{name:"Zoom in"}).focus()]) {
      await focus()
      await page.keyboard.press("Escape")
      assert.ok(!await first.evaluate(el => el.matches(":focus-within")))
    }
    const kept = await svg(first).getAttribute("viewBox")
    await page.mouse.wheel(0,60)
    await page.waitForFunction(top => scrollY !== top,top)
    assert.equal(await svg(first).getAttribute("viewBox"),kept)

    await svg(second).scrollIntoViewIfNeeded()
    top = await page.evaluate(() => scrollY)
    await second.getByRole("button",{name:"Fullscreen"}).click()
    await page.waitForFunction(() => document.fullscreenElement?.localName === "glint-drawing")
    assert.ok((await svg(second).boundingBox()).height >= 800)
    await page.evaluate(() => { window.scrollTo(0,0); return document.exitFullscreen() })
    await page.waitForFunction(top => !document.fullscreenElement && scrollY === top,top)
    // The element leaves fullscreen just before its event restores the size.
    await page.waitForFunction(el => el.getBoundingClientRect().height <= 560,await svg(second).elementHandle())
    await page.waitForFunction(top => scrollY === top,top)

    // Embedded cameras reset on reload. The page position returns.
    await page.waitForTimeout(250)
    await page.reload()
    assert.equal(await svg(first).getAttribute("viewBox"),full)
    await page.waitForFunction(top => Math.abs(scrollY-top) < 3,top)
    await page.close()
  }

  // Copying: native selection and the context menu.
  {
    const page = await open("/viewer")
    const first = page.locator("glint-drawing").first()
    const label = first.locator('[data-element="title"] text')
    await label.first().dblclick({position:{x:8,y:8}})
    await page.keyboard.press("Control+c")
    const clipboard = () => page.evaluate(() => navigator.clipboard.readText())
    assert.match(await clipboard(),/^Copy $|^Copy$/)
    await page.evaluate(() => getSelection().removeAllRanges())
    const menu = page.getByRole("menu")
    const choose = async (target,name) => {
      await target.click({button:"right"})
      await menu.getByRole("menuitem",{name}).click()
      assert.equal(await menu.count(),0)
    }
    await choose(label.first(),"Copy text")
    await page.waitForFunction(async () => await navigator.clipboard.readText() === "Copy this\nsecond line")
    await choose(label.first(),"Copy element link")
    await page.waitForFunction(async expected => await navigator.clipboard.readText() === expected,origin+"/slides.excalidraw#^title")
    await first.locator('[data-element="Jump"] path').first().click({button:"right"})
    assert.deepEqual(await menu.getByRole("menuitem").allTextContents(),
      ["Copy element link","Open link in new tab","Zoom to element","Fit drawing","Fullscreen"])
    assert.equal(await menu.getByRole("menuitem").first().evaluate(el => el === document.activeElement),true)
    await page.keyboard.press("ArrowUp")
    assert.equal(await page.evaluate(() => document.activeElement.textContent),"Fullscreen")
    await page.keyboard.press("Escape")
    await menu.waitFor({state:"detached"})
    assert.ok(await first.evaluate(el => el === document.activeElement),"Closing the menu returns focus")
    await choose(first.locator('[data-element="final"] path').first(),"Zoom to element")
    assert.ok((await box(first.locator(":scope > svg")))[2] < 200)
    await page.close()
  }

  // Slides ease in and out, and arrive exactly.
  {
    const moving = await browser.newContext({viewport:{width:1280,height:800},reducedMotion:"no-preference"})
    await moving.route(url => url.origin !== origin, route => route.abort())
    const page = await moving.newPage()
    page.on("pageerror",error => errors.push(error.message))
    await page.clock.install()
    await page.goto(origin+"/slides.excalidraw")
    await page.getByRole("button",{name:"Present"}).click()
    await page.waitForFunction(() => document.fullscreenElement?.dataset.slide === "1")
    await page.clock.runFor(4000)
    const svg = page.locator("glint-drawing > svg").first()
    assert.deepEqual(await box(svg),[0,0,320,180])
    await page.clock.pauseAt(await page.evaluate(() => Date.now()+1000))
    await page.keyboard.press("ArrowRight")
    const centers = [160]
    let widest = 0
    for (let i = 0; i < 100; i++) {
      await page.clock.runFor(16)
      const [x,,w] = await box(svg)
      centers.push(x+w/2)
      widest = Math.max(widest,w)
    }
    const steps = centers.slice(1).map((x,i) => x-centers[i])
    const travel = steps.filter(step => step > 0)
    assert.ok(steps.every(step => step > -1e-6),"slides never move backwards")
    assert.ok(travel[0] < 4 && travel.at(-1) < 4 && Math.max(...travel) < 40,`uneven motion: ${travel}`)
    assert.ok(widest > 330,"distant slides zoom out on the way")
    assert.deepEqual(await box(svg),[400,0,320,180])
    await moving.close()
  }

  // Presentation: upstream order, exclusions, keys and restoration.
  {
    const page = await open("/viewer")
    const viewer = page.locator("glint-drawing").first()
    const svg = await viewer.locator(":scope > svg").elementHandle()
    await viewer.scrollIntoViewIfNeeded()
    const top = await page.evaluate(() => scrollY)
    await viewer.getByRole("button",{name:"Zoom out"}).click()
    const before = await svg.getAttribute("viewBox")
    const slides = [[0,0,320,180],[400,0,320,180],[400,300,320,180]]
    const status = viewer.getByRole("status")
    const shows = async index => {
      await reaches(page,svg,slides[index])
      assert.equal(await viewer.getAttribute("data-slide"),String(index+1))
    }
    await viewer.getByRole("button",{name:"Present"}).click()
    await page.waitForFunction(() => document.fullscreenElement?.dataset.slide === "1")
    await shows(0)
    assert.equal(await status.textContent(),"Slide 1 of 3: First Idea")
    assert.equal(await viewer.locator('[data-frame="First Idea"]').evaluate(el => getComputedStyle(el).visibility),"hidden")
    assert.equal(await viewer.getByRole("button",{name:"Zoom in"}).isVisible(),false)
    for (const [key,index] of [["ArrowRight",1],[" ",2],["PageDown",2],["ArrowLeft",1],["ArrowUp",0],["PageUp",0],["End",2],["Home",2]]) {
      await page.keyboard.press(key)
      await shows(index)
    }
    assert.equal(await viewer.getByRole("button",{name:"Next slide"}).getAttribute("aria-disabled"),"true")
    await viewer.getByRole("button",{name:"Previous slide"}).click()
    await shows(1)
    // Space activates a focused button once and does not also advance.
    await page.keyboard.press(" ")
    await shows(0)
    await page.keyboard.press("f")
    await page.waitForFunction(() => !document.fullscreenElement)
    await shows(0)
    await page.keyboard.press("Backspace")
    assert.equal(await svg.getAttribute("viewBox"),before)
    assert.equal(await viewer.getAttribute("data-slide"),null)
    assert.ok(await viewer.getByRole("button",{name:"Present"}).evaluate(el => el === document.activeElement))
    // Leaving fullscreen through the browser also ends the presentation.
    await viewer.getByRole("button",{name:"Present"}).click()
    await page.waitForFunction(() => document.fullscreenElement?.dataset.slide === "1")
    await page.evaluate(() => document.exitFullscreen())
    await page.waitForFunction(([svg,before]) => !document.querySelector("[data-slide]") && svg.getAttribute("viewBox") === before,[svg,before])
    await page.waitForFunction(top => Math.abs(scrollY-top) < 3,top)
    await page.close()
  }

  // Popover: a fitted preview without controls.
  {
    const page = await open("/viewer")
    await page.getByRole("link",{name:"Whole drawing"}).hover()
    const popover = page.locator("body > .popover.active-popover")
    await popover.locator("glint-drawing > svg").waitFor()
    assert.equal(await popover.getByRole("button").count(),0)
    assert.equal(await popover.locator("glint-drawing > svg").getAttribute("viewBox"),full)
    const [inner,drawing] = [await popover.locator(".popover-inner").boundingBox(),await popover.locator("glint-drawing > svg").boundingBox()]
    assert.ok(drawing.width <= inner.width && drawing.height <= inner.height && drawing.height > 50)
    await page.close()
  }

  // Client-side navigation: note to drawing, back, and drawing to drawing.
  {
    const page = await open("/viewer")
    await page.evaluate(() => { window.sameDocument = true })
    await page.evaluate(() => window.scrollTo(0,400))
    await page.waitForTimeout(250)
    const go = path => page.evaluate(path => window.spaNavigate(new URL(path,location.origin)),path)
    await go("/slides.excalidraw#^PairOne")
    const svg = () => page.$("glint-drawing > svg")
    await reaches(page,await svg(),[406,36,108,108])
    assert.equal(await page.locator(".drawing-controls").count(),1)
    await checkSidebar(page)
    await page.goBack()
    await page.waitForFunction(() => document.querySelectorAll("glint-drawing").length === 5)
    await page.waitForFunction(() => Math.abs(scrollY-400) < 3)
    // Distant embeds initialize as they approach the viewport after history restoration.
    for (const inline of await page.locator('glint-drawing[data-mode="inline"]').all()) {
      await inline.scrollIntoViewIfNeeded()
      await inline.locator(":scope > .drawing-controls").waitFor()
    }
    assert.equal(await page.locator(".drawing-controls").count(),4)
    await go("/slides.excalidraw")
    await page.getByRole("button",{name:"Zoom in"}).click()
    await go("/map.excalidraw")
    await page.waitForFunction(() => document.querySelector("glint-drawing > svg").getAttribute("viewBox") === "-16 -16 202 162")
    assert.equal(await page.locator(".drawing-controls").count(),1)
    assert.equal(await page.getByRole("button",{name:"Present"}).count(),0)
    await page.getByRole("button",{name:"Zoom in"}).click()
    assert.ok((await box(await svg()))[2] < 202)
    assert.equal(await page.evaluate(() => window.sameDocument),true)
    await page.close()
  }

  // Motion: the camera animates and the marker fades unless motion is reduced.
  {
    const moving = await browser.newContext({viewport:{width:1280,height:800}})
    await moving.route(url => url.origin !== origin, route => route.abort())
    const page = await moving.newPage()
    await page.goto(origin+"/slides.excalidraw")
    const widths = await page.evaluate(async () => {
      const svg = document.querySelector("glint-drawing > svg"), seen = new Set()
      document.querySelector('a[href$="#^PairOne"]').dispatchEvent(new MouseEvent("click",{bubbles:true,cancelable:true}))
      const start = performance.now()
      while (performance.now()-start < 700) {
        seen.add(svg.viewBox.baseVal.width)
        await new Promise(requestAnimationFrame)
      }
      return [...seen]
    })
    assert.ok(widths.length > 4,"Expected an animated camera")
    await page.waitForFunction(() => !document.querySelector(".drawing-target"),null,{timeout:4000})
    await moving.close()
  }
  assert.deepEqual(errors,[])
  console.log("Viewer modes passed")
} finally {
  await browser.close()
  close()
}
