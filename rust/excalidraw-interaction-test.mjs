// Build fixtures/excalidraw/content, then pass the output directory.
// Drives pointer, keyboard and touch input and checks that readers can neither
// edit a drawing nor reach another application from it.
import assert from "node:assert/strict"
import {readdir, readFile} from "node:fs/promises"
import {join} from "node:path"
import {launch} from "./excalidraw-browser.mjs"
import {serve} from "./excalidraw-serve.mjs"

const site = process.argv[2]
assert.ok(site, "Usage: node rust/excalidraw-interaction-test.mjs SITE")
const {origin, close} = await serve(site)
const browser = await launch()
const errors = []
// Every page gets its own context. Records what it asks the browser to open.
const open = async (path, options = {}) => {
  const context = await browser.newContext({viewport:{width:1280,height:900},reducedMotion:"reduce",
    permissions:["clipboard-read","clipboard-write"],...options})
  const visits = [], writes = []
  await context.route(url => url.origin !== origin, route => route.request().url().startsWith("https://cdn.jsdelivr.net/")
    ? route.abort() : route.fulfill({contentType:"text/html",body:"<title>Remote</title>"}))
  context.on("request",request => { if (request.method() !== "GET") writes.push(request.url()) })
  // Chromium reports custom schemes here although no request follows.
  const watch = async page => {
    page.on("pageerror",error => errors.push(error.message))
    const session = await context.newCDPSession(page)
    await session.send("Page.enable")
    session.on("Page.frameRequestedNavigation",event => visits.push(event.url))
    session.on("Page.windowOpen",event => visits.push(event.url))
    return session
  }
  const page = await context.newPage()
  const session = await watch(page)
  await page.addInitScript(() => {
    window.opened = []
    // Listeners outside the element survive navigation unless the viewer stops them.
    const outer = [], add = EventTarget.prototype.addEventListener
    window.outside = () => outer.filter(signal => !signal.aborted).length
    EventTarget.prototype.addEventListener = function(name,fn,options) {
      if ((this === document || this === window || this instanceof MediaQueryList) && options?.signal) outer.push(options.signal)
      return add.call(this,name,fn,options)
    }
    const native = window.open
    window.open = (...args) => { window.opened.push(String(args[0])); return native.apply(window,args) }
  })
  await page.goto(origin+path)
  if (path === "/viewer") await page.locator("glint-drawing").first().scrollIntoViewIfNeeded()
  await page.locator("glint-drawing .drawing-controls").first().waitFor()
  return {page, context, session, visits, writes}
}
const view = svg => svg.getAttribute("viewBox")
// The drawing without the state that the viewer is allowed to change.
const content = page => page.evaluate(() => {
  const copy = document.querySelector("glint-drawing > svg").cloneNode(true)
  for (const el of [copy,...copy.querySelectorAll("*")]) {
    if (el === copy || el.matches("[data-nested]")) { el.removeAttribute("viewBox"); }
    for (const name of ["style","tabindex","role","aria-label","data-active","textLength","lengthAdjust"]) el.removeAttribute(name)
  }
  for (const mark of copy.querySelectorAll(".drawing-target")) mark.remove()
  // Site scripts draw diagrams and add buttons to published notes.
  for (const note of copy.querySelectorAll(".drawing-html")) note.remove()
  return copy.outerHTML
})
const allowed = /^(?:https?:|mailto:|tel:)/i
const safe = url => {
  let text = url
  for (let i = 0; i < 4; i++) {
    assert.ok(!/^\s*[a-z][a-z0-9+.-]*:/i.test(text) || allowed.test(text.trim()),`Unsafe address: ${url}`)
    try { text = decodeURIComponent(text) } catch { break }
    // A query may name anything. The browser never opens it.
    text = text.split(/[?#]/)[0]
  }
}

const checks = {
  // Every link of every published drawing, before any click.
  async addresses() {
    const files = (await readdir(site,{recursive:true})).filter(file => file.endsWith(".html"))
    const context = await browser.newContext({javaScriptEnabled:false,offline:true})
    const page = await context.newPage()
    let drawings = 0, links = 0
    for (const file of files) {
      const html = await readFile(join(site,file),"utf8")
      if (!html.includes("<glint-drawing ")) continue
      drawings++
      await page.setContent(html,{waitUntil:"commit"})
      const found = await page.locator("glint-drawing").evaluateAll(all => all.flatMap(root => {
        const nodes = [...root.querySelectorAll("*")]
        const bad = nodes.filter(el => el.matches("script,iframe,object,embed,form,textarea,input:not([type=checkbox]),[contenteditable],[draggable=true]")
          || [...el.attributes].some(attr => /^on/i.test(attr.name))).map(el => el.outerHTML.slice(0,80))
        // URL parsing decodes entities, control characters and case like a click.
        return [{bad, urls:nodes.flatMap(el => [el.getAttribute("href"),el.getAttribute("xlink:href")]
          .filter(url => url !== null && !(el.localName === "image" && url.startsWith("data:image/")))
          .map(url => { const parsed = new URL(url,"https://site.example/"); return parsed.host === "site.example" ? url : parsed.href }))}]
      }))
      for (const {bad,urls} of found) {
        assert.deepEqual(bad,[],file)
        links += urls.length
        urls.forEach(safe)
      }
    }
    assert.ok(drawings > 10 && links > 30,`${drawings} drawings, ${links} links`)
    await context.close()
  },

  async pointer() {
    const {page, visits, writes} = await open("/launch.excalidraw")
    const svg = page.locator("glint-drawing > svg")
    const before = await content(page)
    const stored = () => page.evaluate(() => [...Object.keys(localStorage),...Object.keys(sessionStorage)].filter(key => /excalidraw|glint:/i.test(key)))
    assert.deepEqual(await page.locator("glint-drawing > .drawing-controls").locator("button,select,input").evaluateAll(all => all.map(el => el.getAttribute("aria-label"))),
      ["Drawing theme","Zoom out","Fit drawing","Zoom in","Fullscreen"])
    // Drag from the label, from an element with an inert link, and from the paper.
    const centre = async id => {
      const box = await page.locator(`[data-element="${id}"]`).first().boundingBox()
      return [box.x+box.width/2,box.y+box.height/2]
    }
    for (const id of ["command","filed"]) {
      const camera = await view(svg)
      const [x,y] = await centre(id)
      await page.mouse.move(x,y)
      await page.mouse.down()
      await page.mouse.move(x+50,y+40,{steps:4})
      await page.mouse.up()
      assert.notEqual(await view(svg),camera,"Dragging an element moves the camera")
      assert.equal(await content(page),before)
    }
    const camera = await view(svg)
    const [x,y] = await centre("label")
    await page.mouse.dblclick(x,y)
    assert.match(await page.evaluate(() => getSelection().toString()),/Selectable|label/)
    await page.keyboard.press("Control+c")
    assert.match(await page.evaluate(() => navigator.clipboard.readText()),/Selectable|label/)
    await page.keyboard.type("typed")
    await page.evaluate(() => getSelection().removeAllRanges())
    assert.equal(await view(svg),camera)
    await page.mouse.move(x,y+60)
    await page.mouse.wheel(0,-120)
    await page.waitForFunction(([el,old]) => el.getAttribute("viewBox") !== old,[await svg.elementHandle(),camera])
    // Shortcuts that edit in Excalidraw. A clipboard with elements stays unused.
    await page.evaluate(() => navigator.clipboard.writeText(JSON.stringify({type:"excalidraw/clipboard",elements:[{type:"rectangle",id:"pasted"}]})))
    await page.locator("glint-drawing").focus()
    for (const key of ["Delete","Backspace","Control+a","Control+x","Control+v","Control+d","Control+z","Control+Shift+z","Control+g","Control+s",
      "v","r","d","o","a","l","p","t","n","e","k","i","1","2","8","9","Enter","ArrowLeft","ArrowDown","Control+ArrowRight","Tab"]) await page.keyboard.press(key)
    await page.evaluate(() => {
      const data = new DataTransfer()
      data.setData("text/plain","dropped")
      data.items.add(new File(["{}"],"scene.excalidraw"))
      const target = document.querySelector("glint-drawing > svg")
      for (const name of ["dragenter","dragover","drop"]) target.dispatchEvent(new DragEvent(name,{bubbles:true,cancelable:true,dataTransfer:data}))
      target.dispatchEvent(new ClipboardEvent("paste",{bubbles:true,cancelable:true,clipboardData:data}))
    })
    assert.equal(await content(page),before)
    assert.equal(await page.locator("glint-drawing :is(textarea,input:not([type=checkbox]),[contenteditable])").count(),0)
    assert.deepEqual(await stored(),["glint:camera:/launch.excalidraw"],"Only the camera is stored")
    assert.deepEqual([visits,writes],[[],[]])
  },

  async keyboard() {
    const {page} = await open("/launch.excalidraw")
    const host = page.locator("glint-drawing")
    const svg = host.locator(":scope > svg")
    const home = await view(svg)
    const before = await content(page)
    await host.focus()
    for (const [key,smaller] of [["+",true],["=",true],["0",null],["-",false]]) {
      const width = Number((await view(svg)).split(" ")[2])
      await page.keyboard.press(key)
      const next = Number((await view(svg)).split(" ")[2])
      if (smaller === null) assert.equal(await view(svg),home)
      else assert.equal(next < width,smaller,key)
    }
    await page.keyboard.press("0")
    // Tab visits links, then embedded parts and the controls. Nothing traps it.
    const seen = []
    for (let i = 0; i < 40; i++) {
      await page.keyboard.press("Tab")
      const [inside,name] = await page.evaluate(() => {
        const el = document.activeElement
        return [Boolean(el.closest("glint-drawing")),el.getAttribute("aria-label") ?? el.getAttribute("href") ?? el.localName]
      })
      if (!inside) break
      seen.push(name)
    }
    for (const name of ["/rich","Embedded drawing","Embedded note","Drawing theme","Zoom out","Fullscreen"]) assert.ok(seen.includes(name),`${name} in ${seen}`)
    assert.ok(seen.length < 40,"Tab leaves the drawing")
    // The menu works from the keyboard and returns focus.
    await page.locator('[data-element="command"]').click({button:"right"})
    await page.getByRole("menu").waitFor()
    await page.keyboard.press("End")
    await page.keyboard.press("ArrowDown")
    assert.ok(await page.getByRole("menuitem").first().evaluate(el => el === document.activeElement))
    const names = await page.getByRole("menuitem").allTextContents()
    assert.deepEqual(names,["Copy element link","Zoom to element","Fit drawing","Fullscreen"])
    await page.keyboard.press("Escape")
    await page.waitForFunction(() => !document.querySelector(".drawing-menu") && document.activeElement.localName === "glint-drawing")
    assert.equal(await content(page),before)
    const link = page.locator('glint-drawing a[href="/map.excalidraw"]')
    await link.focus()
    await page.keyboard.press("Enter")
    await page.waitForURL(origin+"/map.excalidraw")
  },

  // Real touch points, so the browser decides between scrolling and the viewer.
  async touch() {
    const phone = {viewport:{width:390,height:800},hasTouch:true,isMobile:true,deviceScaleFactor:2}
    const {page, session} = await open("/viewer",phone)
    const swipe = async (page,session,...frames) => {
      const send = (type,points) => session.send("Input.dispatchTouchEvent",{type,touchPoints:points.map(([x,y],id) => ({x,y,id}))})
      await send("touchStart",frames[0])
      const [from,to] = frames
      for (let i = 1; i <= 8; i++) await send("touchMove",from.map(([x,y],n) => [x+(to[n][0]-x)*i/8,y+(to[n][1]-y)*i/8]))
      await send("touchEnd",[])
      await page.waitForTimeout(150)
    }
    const touch = (...frames) => swipe(page,session,...frames)
    const host = page.locator("glint-drawing").first()
    const svg = host.locator(":scope > svg")
    await host.evaluate(el => el.scrollIntoView({block:"center",behavior:"instant"}))
    await page.waitForTimeout(200)
    const spot = async (dx = .5,dy = .5) => {
      const box = await svg.boundingBox()
      return [box.x+box.width*dx,box.y+box.height*dy]
    }
    const home = await view(svg)
    const top = await page.evaluate(() => scrollY)
    // Empty paper between the two rows of frames.
    let [x,y] = await spot(.15,.52)
    await touch([[x,y]],[[x,y-120]])
    assert.ok(await page.evaluate(() => scrollY) > top+40,"A swipe over an idle drawing scrolls the page")
    assert.equal(await view(svg),home)
    // A tap during momentum only stops the scrolling.
    await page.evaluate(async () => {
      for (let last, still = 0; still < 10; last = scrollY) {
        await new Promise(requestAnimationFrame)
        still = scrollY === last ? still+1 : 0
      }
    })
    await host.evaluate(el => el.scrollIntoView({block:"center",behavior:"instant"}))
    ;[x,y] = await spot(.15,.52)
    await page.touchscreen.tap(x,y)
    await page.waitForFunction(el => el.contains(document.activeElement),await host.elementHandle())
    const active = await page.evaluate(() => scrollY)
    await touch([[x,y]],[[x+60,y+30]])
    const panned = await view(svg)
    assert.notEqual(panned,home,"A swipe pans after a tap")
    assert.equal(await page.evaluate(() => scrollY),active)
    await touch([[x,y],[x+40,y]],[[x-20,y],[x+100,y]])
    assert.ok(Number((await view(svg)).split(" ")[2]) < Number(panned.split(" ")[2]),"Spreading two fingers zooms in")
    assert.equal(await page.evaluate(() => visualViewport.scale),1)
    await page.close()

    const launch = await open("/launch.excalidraw",phone)
    const before = await content(launch.page)
    await launch.page.locator('[data-element="command"]').tap()
    assert.equal(await content(launch.page),before)
    // Embedded notes let the camera move until they are active.
    const camera = await view(launch.page.locator("glint-drawing > svg"))
    const note = await launch.page.locator(".drawing-note").first().boundingBox()
    const [left,middle] = [note.x+note.width/2,note.y+note.height*.22]
    await swipe(launch.page,launch.session,[[left,middle]],[[left,middle-60]])
    assert.notEqual(await view(launch.page.locator("glint-drawing > svg")),camera)
    await launch.page.getByRole("button",{name:"Fit drawing"}).tap()
    const inner = launch.page.locator("svg[data-nested]")
    await inner.tap()
    assert.equal(await inner.getAttribute("data-active"),"")
    await launch.page.locator('[data-element="label"]').tap()
    assert.equal(await inner.getAttribute("data-active"),null)
    await launch.page.locator('glint-drawing a[href="/map.excalidraw"]').tap()
    await launch.page.waitForURL(origin+"/map.excalidraw")
  },

  async theme() {
    const {page, context} = await open("/launch.excalidraw")
    const host = page.locator("glint-drawing")
    const svg = host.locator(":scope > svg")
    const scheme = () => svg.evaluate(el => getComputedStyle(el).colorScheme)
    const toggle = () => page.evaluate(() => {
      const root = document.documentElement
      root.setAttribute("saved-theme",root.getAttribute("saved-theme") === "dark" ? "light" : "dark")
    })
    if (await page.evaluate(() => document.documentElement.getAttribute("saved-theme")) === "dark") await toggle()
    await host.focus()
    await page.keyboard.press("+")
    const camera = await view(svg)
    assert.equal(await scheme(),"light")
    await toggle()
    assert.equal(await scheme(),"dark")
    assert.equal(await view(svg),camera)
    assert.ok(await host.evaluate(el => el === document.activeElement))
    const select = page.getByLabel("Drawing theme")
    for (const [value,expected] of [["light","light"],["dark","dark"],["original","light"],["auto","dark"]]) {
      await select.selectOption(value)
      assert.equal(await scheme(),expected,value)
      assert.equal(await view(svg),camera)
    }
    // The choice also works from the keyboard without moving the camera.
    await select.focus()
    await page.keyboard.press("ArrowDown")
    assert.equal(await scheme(),"light")
    assert.equal(await view(svg),camera)
    await context.close()
  },

  // Repeated visits must not stack listeners, controls, players or cameras.
  async lifecycle() {
    const {page} = await open("/viewer")
    await page.waitForFunction(() => window.spaNavigate)
    await page.evaluate(() => { window.sameDocument = true })
    const go = async path => {
      await page.evaluate(path => window.spaNavigate(new URL(path,location.origin)),path)
      if (path === "/viewer") {
        await page.waitForFunction(path => location.pathname === path,path)
        await page.locator("glint-drawing[data-mode=inline]").first().scrollIntoViewIfNeeded()
      }
      await page.waitForFunction(path => location.pathname === path && document.querySelector(".drawing-controls"),path)
    }
    const svg = page.locator("glint-drawing > svg").first()
    const zoomed = [], outside = []
    for (let round = 0; round < 4; round++) {
      await go("/launch.excalidraw")
      assert.equal(await page.locator("glint-drawing > .drawing-controls").count(),1)
      await page.getByRole("button",{name:"Fit drawing"}).click()
      await page.getByRole("button",{name:"Zoom in"}).click()
      await page.locator("glint-drawing").focus()
      await page.keyboard.press("+")
      zoomed.push(await view(svg))
      outside.push(await page.evaluate(() => window.outside()))
      const inner = page.locator("svg[data-nested]")
      await inner.press("Enter")
      await page.keyboard.press("+")
      zoomed.push(await view(inner))
      await go("/embeds.excalidraw")
      const card = page.locator('glint-drawing > svg > a:has(> g[data-element="siteCard"])')
      await card.click({position:{x:30,y:30}})
      assert.equal(await page.locator("glint-drawing iframe").count(),1)
      await go("/viewer")
      assert.equal(await page.locator("iframe,[data-active],.drawing-menu").count(),0)
    }
    assert.ok(outside[0] > 0)
    assert.equal(new Set(outside).size,1,`Listeners stay constant: ${outside}`)
    assert.equal(new Set(zoomed).size,2,"Each key press counts once after every visit")
    await page.goBack()
    await page.waitForFunction(() => location.pathname === "/embeds.excalidraw" && document.querySelectorAll('[data-element="siteCard"]').length === 1)
    assert.equal(await page.locator("glint-drawing iframe").count(),0)
    assert.equal(await page.evaluate(() => window.sameDocument),true)
  },

  // Click, middle click, modified click, keyboard and menu on every link.
  async launches() {
    const {page, context, visits, writes} = await open("/launch.excalidraw")
    const home = origin+"/launch.excalidraw"
    const title = await page.title()
    const linked = await page.locator("glint-drawing > svg > a").evaluateAll(all => Object.fromEntries(all.map(a =>
      [a.querySelector("[data-element]").dataset.element,a.getAttribute("href")])))
    assert.deepEqual(linked,{openNote:"/rich",openCase:"/rich",advNote:"/rich#Details",
      wrapped:"https://example.com/?next=obsidian%3A%2F%2Fopen",wiki:"/map.excalidraw",post:"mailto:reader@example.com"})
    assert.equal((await page.locator('[data-element="app"]').textContent()).includes("obsidian"),false)
    // Elements without a safe target stay on the page whatever the reader tries.
    for (const id of ["openCode","advRun","command","absent","scripted","filed","custom","app"]) {
      const item = page.locator(`[data-element="${id}"]`).first()
      for (const options of [{},{button:"middle"},{modifiers:["Control"]},{clickCount:2}]) await item.click(options)
      await item.click({button:"right"})
      assert.equal(await page.getByRole("menuitem",{name:"Open link in new tab"}).count(),0,id)
      await page.keyboard.press("Escape")
    }
    const note = page.locator('[data-element="notes"] .drawing-note').first()
    assert.equal(await note.locator("iframe").count(),0)
    const dead = note.locator(".markdown-embed-content a:not([href])")
    assert.deepEqual((await dead.allTextContents()).map(text => text.trim()).sort(),["Application","Entity","Number","file","script","upper case"])
    for (const link of await dead.all()) await link.dispatchEvent("click",{bubbles:true,cancelable:true})
    assert.equal(await note.getByRole("link",{name:"published"}).getAttribute("href"),"/rich")
    assert.equal(page.url(),home)
    assert.equal(context.pages().length,1)
    assert.deepEqual([visits,writes,await page.evaluate(() => window.opened)],[[],[],[]])

    // Safe links open new tabs without access to this page.
    const tabs = async act => {
      const [tab] = await Promise.all([context.waitForEvent("page"),act()])
      await tab.waitForLoadState()
      const result = [tab.url(),await tab.evaluate(() => opener)]
      await tab.close()
      return result
    }
    const item = id => page.locator(`[data-element="${id}"]`).first()
    assert.deepEqual(await tabs(() => item("openNote").click({button:"middle"})),[origin+"/rich",null])
    assert.deepEqual(await tabs(() => item("advNote").click({modifiers:["Control"]})),[origin+"/rich#Details",null])
    for (const [id,url] of [["wiki",origin+"/map.excalidraw"],["wrapped","https://example.com/?next=obsidian%3A%2F%2Fopen"]])
      assert.deepEqual(await tabs(async () => {
        await item(id).click({button:"right"})
        await page.getByRole("menuitem",{name:"Open link in new tab"}).click()
      }),[url,null])
    await item("post").click({button:"right"})
    assert.equal(await page.getByRole("menuitem",{name:"Open link in new tab"}).count(),0)
    await page.keyboard.press("Escape")
    assert.equal(await page.title(),title)
    assert.equal(page.url(),home)
    visits.push(...await page.evaluate(() => window.opened))
    assert.ok(visits.every(url => /^https?:/.test(url)),visits.join())
  },
}
try {
  const results = await Promise.allSettled(Object.entries(checks).map(async ([name,check]) => {
    try { await check() } catch (error) { throw new Error(name,{cause:error}) }
  }))
  const failed = results.filter(result => result.status === "rejected")
  for (const {reason} of failed) console.error(reason.message,reason.cause)
  assert.equal(failed.length,0)
  assert.deepEqual(errors,[])
  console.log("Interactions passed")
} finally {
  await browser.close()
  close()
}
