// Run at repository root. Keep exports, images and results outside the checkout.
import assert from "node:assert/strict"
import {execFileSync} from "node:child_process"
import {createHash} from "node:crypto"
import {mkdir, readFile, writeFile} from "node:fs/promises"
import {join, resolve} from "node:path"
import {engine, launch} from "./excalidraw-browser.mjs"

const [site, output, flag] = process.argv.slice(2)
assert.ok(site && output && (!flag || flag === "--export"),
  "Usage: node rust/excalidraw-compare.mjs SITE OUTPUT [--export]")
const vault = resolve("fixtures/excalidraw")
const pin = JSON.parse(await readFile("docs/plans/obsidian-plugin-excalidraw/upstream.lock.json"))
const fixtures = ["Map.excalidraw.md", "Visual.excalidraw.md", "Bound.excalidraw.md",
  "Sketch.excalidraw.md", "Text.excalidraw.md", "Images.excalidraw.md"]
const themes = ["light","dark"]
const hash = data => createHash("sha256").update(data).digest("hex")
const sources = {}
for (const file of fixtures) sources[file] = hash(await readFile(join(vault,"content",file)))
await mkdir(output,{recursive:true})
const manifest = join(output,"reference.json")
if (flag) {
  // Use the pinned plugin's public API only on the synthetic local files.
  const code = `(async()=>{
    const plugin=app.plugins.plugins["obsidian-excalidraw-plugin"]
    if (app.vault.adapter.getBasePath()!==${JSON.stringify(vault)}
        || plugin?.manifest.version!==${JSON.stringify(pin.plugin.version)})
      throw Error("Unexpected fixture vault or plugin version")
    const refs={}
    for(const file of ${JSON.stringify(fixtures)}) for(const theme of ["light","dark"]){
      const svg=await window.ExcalidrawAutomate.createSVG("content/"+file,false,
        {withBackground:true,withTheme:true,isMask:false,skipInliningFonts:false},undefined,theme,16)
      refs[file+"-"+theme]=svg.outerHTML
    }
    return JSON.stringify(refs)
  })()`
  const result = execFileSync("obsidian",["vault=excalidraw","eval","code="+code],
    {encoding:"utf8",maxBuffer:4*1024*1024,timeout:30000}).trim()
  assert.ok(result.startsWith("=> {"),"Obsidian export failed or emitted diagnostics")
  const refs = JSON.parse(result.slice(3))
  const exports = {}
  for (const [key,svg] of Object.entries(refs)) {
    assert.ok(fixtures.some(file => themes.some(theme => key === file+"-"+theme)))
    assert.ok(svg.startsWith("<svg "))
    exports[key] = hash(svg)
    await writeFile(join(output,key+".svg"),svg)
  }
  await writeFile(manifest,JSON.stringify({plugin:pin.plugin,renderer:pin.renderer,sources,exports},null,2))
}
const ref = JSON.parse(await readFile(manifest))
assert.deepEqual(ref.sources,sources,"Changed fixtures require new exports")
assert.deepEqual(ref.plugin,pin.plugin)
assert.deepEqual(ref.renderer,pin.renderer)
// The browser loads the built page and, in a second page without Glint styles,
// the export. Both drawings sit at the origin at their natural size.
const viewport = {width:1600,height:1100}
const origin = "https://fixture.invalid/"
const browser = await launch()
try {
  const context = await browser.newContext({viewport,deviceScaleFactor:2,reducedMotion:"reduce"})
  await context.route("**/*",async route => {
    const url = route.request().url()
    const file = url.slice(origin.length)
    if (url===origin+"reference") return route.fulfill({contentType:"text/html",body:"<!doctype html><title>Reference</title>"})
    if (!url.startsWith(origin) ||
        !/^(?:[a-z]+\.excalidraw\.html|(?:static\/)?[\w-]+\.css|tiles\.png|postscript-[a-f0-9]+\.js|static\/excalidraw\/[\w-]+\.woff2)$/.test(file))
      return route.abort()
    await route.fulfill({path:join(site,file)})
  })
  const page = await context.newPage()
  const reference = await context.newPage()
  await reference.goto(origin+"reference")
  // Painted geometry in viewport coordinates, independent of SVG syntax.
  const measure = svg => {
    const visible = name => [...svg.querySelectorAll(name)].filter(el => !el.closest("defs,mask,clipPath,symbol"))
    const at = (el,x,y) => { const p = new DOMPoint(x,y).matrixTransform(el.getScreenCTM()); return [p.x,p.y] }
    return {
      size: [svg.viewBox.baseVal.width,svg.viewBox.baseVal.height],
      paths: visible("path").map(el => ({
        d: el.getAttribute("d").match(/-?\d+(?:\.\d+)?/g).map(Number),
        at: [[0,0],[100,0],[0,100]].flatMap(p => at(el,...p)),
      })),
      texts: visible("text").filter(el => el.textContent.trim()).map(el => {
        const start = el.getStartPositionOfChar(0)
        return {text: el.textContent, at: at(el,start.x,start.y)}
      }),
      images: visible("image,use").map(el => {
        const {x,y,width,height} = el.getBoundingClientRect()
        return {at: [x,y,width,height]}
      }),
    }
  }
  const near = (a,b,limit) => a.length===b.length && a.every((v,i) => Math.abs(v-b[i])<=limit)
  const same = (a,b) => ["paths","texts","images"].every(kind => a[kind].length===b[kind].length &&
    a[kind].every((item,i) => near(item.at,b[kind][i].at,0.01) && item.text===b[kind][i].text &&
      near(item.d ?? [],b[kind][i].d ?? [],1e-8)))
  const results = []
  for (const file of fixtures) {
    await page.goto(origin+file.replace(/\.md$/,"").toLowerCase()+".html")
    const faces = await page.evaluate(() => [...document.styleSheets]
      .filter(sheet => !sheet.href || sheet.href.startsWith(location.origin)).flatMap(sheet => [...sheet.cssRules]
      .filter(rule => rule.type===CSSRule.FONT_FACE_RULE && rule.cssText.includes("Glint"))
      .map(rule => rule.cssText.replace(/url\("([^"]+)"\)/g,(_,path) => `url("${new URL(path,sheet.href ?? location.href)}")`))).join("\n"))
    assert.ok(faces,"No local font rules")
    await page.addStyleTag({content:"body * { visibility:hidden !important } glint-drawing > svg, glint-drawing > svg * { visibility:visible !important }"})
    for (const theme of themes) {
      const key = file+"-"+theme
      const source = await readFile(join(output,key+".svg"),"utf8")
      assert.equal(hash(source),ref.exports[key])
      const root = page.locator("glint-drawing > svg")
      const actual = await root.evaluate(async (svg,theme) => {
        svg.parentElement.dataset.theme = theme
        const {width,height} = svg.viewBox.baseVal
        svg.style.cssText += `;position:fixed;inset:0 auto auto 0;margin:0;z-index:2147483647;max-width:none;max-height:none;width:${width}px;height:${height}px`
        await document.fonts.ready
        await Promise.all([...svg.querySelectorAll("image")].map(async el => {
          const image = new Image()
          image.src = el.href.baseVal
          await image.decode()
        }))
      },theme).then(() => root.evaluate(measure))
      // Pixels past a fractional edge show the page behind the drawing.
      const clip = {x:0,y:0,width:Math.floor(actual.size[0]*2)/2,height:Math.floor(actual.size[1]*2)/2}
      assert.ok(clip.width<=viewport.width && clip.height<=viewport.height,key+" exceeds the viewport")
      const shot = async target => (await target.screenshot({clip})).toString("base64")
      // `faces` swaps the export's per-drawing font subsets for Glint's files.
      const show = async faces => {
        await reference.evaluate(async ({source,faces}) => {
          document.body.style.margin = 0
          document.body.innerHTML = source
          const svg = document.body.firstElementChild
          // Same stacking as the page: compositing affects antialiasing.
          svg.style.cssText += ";display:block;position:fixed;inset:0 auto auto 0;z-index:2147483647"
          if (faces) {
            svg.querySelector("style.style-fonts").textContent = faces
            for (const el of svg.querySelectorAll("[font-family]"))
              el.setAttribute("font-family",el.getAttribute("font-family")
                .replace(/^"?(Excalifont|Virgil|Nunito|Lilita|Comic Shanns|Assistant)(?: One)?/,(_,name) => "Glint"+name.replace(" ","")))
          }
          await Promise.all([...document.fonts].map(face => face.load()))
        },{source,faces})
        return shot(reference)
      }
      const raw = await show()
      assert.equal(await shot(reference),raw,"Unstable reference rasterization")
      const matched = await show(faces)
      const expected = await reference.locator("svg").first().evaluate(measure)
      const {png,...pixels} = await reference.evaluate(async shots => {
        const [raw,matched,mine] = await Promise.all(shots.map(async data => {
          const image = new Image()
          image.src = "data:image/png;base64,"+data
          await image.decode()
          const ctx = Object.assign(document.createElement("canvas"),{width:image.width,height:image.height}).getContext("2d")
          ctx.drawImage(image,0,0)
          return ctx.getImageData(0,0,image.width,image.height)
        }))
        const {width,height} = mine
        const montage = Object.assign(document.createElement("canvas"),{width:4*width,height})
        const ctx = montage.getContext("2d")
        const diff = ctx.createImageData(width,height)
        const controlDiff = ctx.createImageData(width,height)
        let changed = 0, matchedFontChanged = 0, matchedFontAbove2 = 0, matchedFontMax = 0
        for (let i=0;i<mine.data.length;i+=4) {
          const delta = other => Math.max(...[0,1,2].map(j => Math.abs(other.data[i+j]-mine.data[i+j])))
          diff.data[i] = delta(raw)
          diff.data[i+3] = controlDiff.data[i+3] = 255
          if (diff.data[i]) changed++
          const control = controlDiff.data[i] = delta(matched)
          if (control) matchedFontChanged++
          if (control>2) matchedFontAbove2++
          matchedFontMax = Math.max(matchedFontMax,control)
        }
        ;[raw,mine,diff,controlDiff].forEach((data,i) => ctx.putImageData(data,i*width,0))
        return {pixels:width*height,changed,matchedFontChanged,matchedFontAbove2,matchedFontMax,png:montage.toDataURL().split(",")[1]}
      },[raw,matched,await shot(page)])
      await writeFile(join(output,key+".png"),Buffer.from(png,"base64"))
      const metrics = {size:actual.size,target:expected.size,geometry:same(actual,expected),
        compared:[actual.paths.length,actual.texts.length,actual.images.length],...pixels}
      results.push({key,...metrics})
      console.log(key,JSON.stringify(metrics))
    }
  }
  await writeFile(join(output,"results.json"),JSON.stringify({[engine]:browser.version(),viewport,results},null,2))
  for (const {key,size,target,geometry,matchedFontChanged,matchedFontAbove2,matchedFontMax} of results) {
    assert.ok(near(size,target,1e-9),key+" viewport")
    assert.ok(geometry,key+" geometry")
    // Rasterization only: masks, rotated text and half-transparent images round
    // differently when nested groups replace the export's flat structure.
    const exact = /^(?:Map|Visual|Bound)\./.test(key)
    assert.ok(exact ? matchedFontChanged===0 : matchedFontMax<=6 && matchedFontAbove2<=60,
      `${key}: ${matchedFontChanged} pixels differ with identical font files, by up to ${matchedFontMax}`)
  }
} finally {
  await browser.close()
}
