// Build docs/, then pass the output directory. MapLibre and its tiles are replaced by a small stand-in.
import assert from "node:assert/strict"
import {launch} from "./excalidraw-browser.mjs"
import {serve} from "./excalidraw-serve.mjs"

const site = process.argv[2]
assert.ok(site, "Usage: node rust/bases-map-test.mjs SITE")

const standIn = `(() => {
  const calls = window.mapCalls = []
  class Popup {
    setLngLat() { return this }
    setDOMContent(node) {
      this.element = document.createElement("div")
      this.element.className = "maplibregl-popup"
      const content = document.createElement("div")
      content.className = "maplibregl-popup-content"
      content.append(node)
      this.element.append(content)
      return this
    }
    addTo(map) { map.container.append(this.element); return this }
    getElement() { return this.element }
    remove() { this.element.remove() }
  }
  window.maplibregl = {
    Popup,
    Map: class {
      constructor(options) {
        this.container = options.container
        const attribution = document.createElement("div")
        attribution.className = "maplibregl-ctrl maplibregl-ctrl-attrib"
        this.container.append(attribution)
        calls.push(["style", options.style])
      }
      addControl(control) { this.container.append(control.onAdd(this)) }
      jumpTo(camera) { calls.push(["jump", camera]) }
      easeTo(camera) { calls.push(["ease", camera]) }
      fitBounds(bounds) { calls.push(["fit", bounds.points]) }
      setStyle(style) { calls.push(["style", style]) }
      on() {}
      resize() {}
      remove() {}
    },
    Marker: class {
      constructor({element}) { this.element = element }
      setLngLat() { return this }
      addTo(map) { map.container.append(this.element); this.element.setAttribute("aria-label", "Map marker"); return this }
    },
    LngLatBounds: class { points = []; extend(point) { this.points.push(point) } },
    NavigationControl: class { onAdd() { return document.createElement("div") } },
  }
})()`
const darkStyle = {version:8,sources:{},layers:[
  {id:"background",type:"background",paint:{"background-color":"#000"}},
  {id:"water",type:"fill","source-layer":"water",paint:{"fill-color":"#000"}},
]}

const {origin, close} = await serve(site)
const browser = await launch()
try {
  const context = await browser.newContext({colorScheme:"dark"})
  await context.route(url => url.origin !== origin, route => {
    const url = route.request().url()
    if (url.endsWith("maplibre-gl.js")) return route.fulfill({contentType:"text/javascript",body:standIn})
    if (url.endsWith("maplibre-gl.css")) return route.fulfill({contentType:"text/css",body:`
      .maplibregl-popup-content, .maplibregl-ctrl-group { background: white; }
      .maplibregl-ctrl-attrib { background: rgba(255,255,255,.5); color: black; }
      .maplibregl-popup-content { --vendor-loaded: yes; }
    `})
    if (url.endsWith("/styles/dark")) return route.fulfill({json:darkStyle,headers:{"access-control-allow-origin":"*"}})
    return route.abort()
  })
  const page = await context.newPage()
  const errors = []
  page.on("pageerror",error => errors.push(error.message))
  await page.goto(origin+"/example-vault/places.base")
  const calls = kind => page.evaluate(kind => mapCalls.filter(call => call[0] === kind).map(call => call[1]),kind)
  const pin = page.locator('.is-marker[data-slug$="paris"]')
  await pin.waitFor()

  // The configured center opens the map, and the button still shows every pin.
  assert.equal((await calls("jump")).length,1)
  assert.equal((await calls("fit")).length,0)
  await page.getByRole("button",{name:"Fit all pins"}).click()
  assert.equal((await calls("fit"))[0].length,await page.locator(".is-marker").count())

  // The dark map follows the theme colors.
  const paper = await page.evaluate(() => {
    const probe = document.body.appendChild(document.createElement("i"))
    probe.style.color = "var(--color-background)"
    return getComputedStyle(probe).color.replaceAll(" ","")
  })
  const [style] = await calls("style")
  assert.equal(style.layers[0].paint["background-color"],paper)
  assert.notEqual(style.layers[1].paint["fill-color"],paper)

  // A pin keeps its name and opens a card. Escape closes it and returns focus.
  assert.equal(await pin.getAttribute("aria-label"),"Paris")
  const address = page.url()
  await pin.focus()
  await page.keyboard.press("Enter")
  const card = page.locator(".maplibregl-popup .bases-map-card")
  await card.waitFor()
  assert.equal(page.url(),address)
  assert.match(await card.innerText(),/Two museum days/)
  assert.ok(await card.getByRole("link",{name:"Paris"}).evaluate(link => link === document.activeElement))
  for (const mode of ["dark", "light", "dark"]) {
    await page.evaluate(mode => document.documentElement.setAttribute("saved-theme", mode), mode)
    await page.waitForFunction(() => !document.getAnimations().some(a => a instanceof CSSTransition))
    const colors = await page.evaluate(() => {
      const style = selector => getComputedStyle(document.querySelector(".bases-map " + selector))
      const popup = style(".maplibregl-popup-content")
      const controls = style(".maplibregl-ctrl-group")
      const attribution = style(".maplibregl-ctrl-attrib")
      const probe = document.createElement("div")
      document.body.append(probe)
      probe.style.cssText = "background:var(--color-background);color:var(--color-text)"
      const {backgroundColor, color} = getComputedStyle(probe)
      probe.remove()
      return {loaded:popup.getPropertyValue("--vendor-loaded").trim(), backgroundColor, color,
        popup:popup.backgroundColor, text:popup.color, controls:controls.backgroundColor, attribution:attribution.color}
    })
    assert.equal(colors.loaded, "yes")
    assert.equal(colors.popup, colors.backgroundColor, mode)
    assert.equal(colors.controls, colors.backgroundColor, mode)
    assert.equal(colors.text, colors.color, mode)
    assert.equal(colors.attribution, colors.color, mode)
  }
  await page.keyboard.press("Escape")
  assert.equal(await card.count(),0)
  assert.ok(await pin.evaluate(link => link === document.activeElement))
  await page.keyboard.press("Enter")
  await card.getByRole("link",{name:"Paris"}).click()
  await page.waitForURL(/paris/)
  assert.deepEqual(errors,[])
  console.log("Map pins, cards, fit control and dark colors passed")
} finally {
  await browser.close()
  await close()
}
