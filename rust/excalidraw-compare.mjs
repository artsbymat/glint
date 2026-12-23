// Run at repository root. Keep exports, images and results outside the checkout.
import assert from "node:assert/strict"
import {execFileSync} from "node:child_process"
import {createHash} from "node:crypto"
import {mkdir, readFile, writeFile} from "node:fs/promises"
import {join, resolve} from "node:path"
import {chromium} from "playwright"

const [site, output, flag] = process.argv.slice(2)
assert.ok(site && output && (!flag || flag === "--export"),
  "Usage: node rust/excalidraw-compare.mjs SITE OUTPUT [--export]")
const vault = resolve("fixtures/excalidraw")
const pin = JSON.parse(await readFile("docs/plans/obsidian-plugin-excalidraw/upstream.lock.json"))
const fixtures = ["Map.excalidraw.md", "Visual.excalidraw.md", "Bound.excalidraw.md", "Sketch.excalidraw.md"]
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
    assert.ok(svg.includes("data:font/woff2;base64,") && svg.includes("<text "))
    exports[key] = hash(svg)
    await writeFile(join(output,key+".svg"),svg)
  }
  await writeFile(manifest,JSON.stringify({plugin:pin.plugin,renderer:pin.renderer,sources,exports},null,2))
}
const ref = JSON.parse(await readFile(manifest))
assert.deepEqual(ref.sources,sources,"Changed fixtures require new exports")
assert.deepEqual(ref.plugin,pin.plugin)
assert.deepEqual(ref.renderer,pin.renderer)
const browser = await chromium.launch()
try {
  const page = await browser.newPage({viewport:{width:1024,height:768},deviceScaleFactor:2})
  await page.route("**/*",async route => {
    const url = new URL(route.request().url())
    const file = url.pathname.slice(1)
    if (url.origin!=="https://fixture.invalid" ||
        !/^(?:(?:map|visual|bound|sketch)\.excalidraw\.html|component-[a-f0-9]+\.css|static\/excalidraw\/Excalifont-Regular-[a-f0-9]+\.woff2)$/.test(file))
      return route.abort()
    await route.fulfill({path:join(site,file)})
  })
  const results = []
  for (const file of fixtures) {
    const slug = file.replace(/\.md$/,"").toLowerCase()
    await page.goto("https://fixture.invalid/"+slug+".html")
    await page.evaluate(() => document.fonts.ready)
    for (const theme of themes) {
      const key = file+"-"+theme
      const reference = await readFile(join(output,key+".svg"),"utf8")
      assert.equal(hash(reference),ref.exports[key])
      const {png,...metrics} = await page.locator("glint-drawing > svg").evaluate(async (root,{reference,theme})=>{
        const host = root.parentElement
        host.dataset.theme = theme
        const clone = root.cloneNode(true)
        // Isolated SVG image documents cannot fetch webfonts or inherit page CSS.
        const faces=[]
        const sheets=[...document.styleSheets].filter(sheet=>sheet.href?.startsWith(location.origin+"/component-"))
        for(const rule of sheets.flatMap(sheet=>[...sheet.cssRules])) {
          if(rule.type!==CSSRule.FONT_FACE_RULE || !rule.cssText.includes("GlintExcalifont")) continue
          const path=rule.cssText.match(/url\("([^"]+)"\)/)[1]
          const response=await fetch(new URL(path,rule.parentStyleSheet.href))
          if(!response.ok) throw Error("Missing Excalifont subset")
          const data=btoa(String.fromCharCode(...new Uint8Array(await response.arrayBuffer())))
          faces.push(rule.cssText.replace(path,"data:font/woff2;base64,"+data))
        }
        if(!faces.length) throw Error("No local font rules")
        const style=document.createElementNS(root.namespaceURI,"style")
        style.textContent=faces.join("\n")
        clone.prepend(style)
        for(const key of ["--drawing-bg","--drawing-filter","--drawing-paper","color-scheme"])
          clone.style.setProperty(key,getComputedStyle(root).getPropertyValue(key))
        const originals=root.querySelectorAll("[data-element]")
        clone.querySelectorAll("[data-element]").forEach((el,i)=>{
          const css=getComputedStyle(originals[i])
          el.style.filter=css.filter
          el.style.fill=css.fill
          el.style.stroke=css.stroke
        })
        const box=root.viewBox.baseVal
        const actual=[box.width,box.height]
        const upstream=new DOMParser().parseFromString(reference,"image/svg+xml").documentElement
        const expected=upstream.viewBox.baseVal
        const target=[expected.width,expected.height]
        // SVG syntax differs (implicit line segments and separators). Compare
        // actual vertices and control points, independently of rasterization.
        const numbers=value=>value.match(/-?\d+(?:\.\d+)?/g).map(Number)
        const equal=(a,b)=>a.length===b.length && a.every((v,i)=>Math.abs(v-b[i])<1e-8)
        let geometry
        const diamond=clone.querySelector('[data-element="a"]')
        if(clone.querySelector('[data-element="wedge"]')){
          // The broad scene: every painted path, whatever generator drew it.
          const painted=svg=>[...svg.querySelectorAll("path")].filter(p=>!p.closest("defs,mask,clipPath"))
          const paths=painted(clone), expectedPaths=painted(upstream)
          geometry=paths.length===68 && paths.length===expectedPaths.length && paths.every((p,i)=>
            equal(numbers(p.getAttribute("d")),numbers(expectedPaths[i].getAttribute("d"))))
        }else if(diamond){
          const paths=[...diamond.querySelectorAll("path")]
          const exported=[...upstream.querySelectorAll("path")]
          geometry=paths.length===2 && exported.length===2 && paths.every((p,i)=>
            equal(numbers(p.getAttribute("d")),numbers(exported[i].getAttribute("d"))))
        }else if(clone.querySelector('[data-element="route"]')){
          const paths=clone.querySelectorAll("path")
          const expectedPaths=upstream.querySelectorAll("path")
          const label=clone.querySelector('[data-element="label"] text')
          const referenceLabel=upstream.querySelector("text")
          const [x,y]=numbers(label.closest("[data-element]").getAttribute("transform"))
          const [u,v]=numbers(referenceLabel.parentElement.getAttribute("transform"))
          geometry=label.textContent===referenceLabel.textContent &&
            equal([x-box.x,y-box.y],[u,v]) && paths.length===7 &&
            paths.length===expectedPaths.length && [...paths].every((p,i)=>
              equal(numbers(p.getAttribute("d")),numbers(expectedPaths[i].getAttribute("d"))))
        }else{
          const border=clone.querySelector('[data-element="panel"] rect')
          const exported=upstream.querySelector("rect[transform]")
          const [x,y]=numbers(border.closest("[data-element]").getAttribute("transform"))
          const [u,v]=numbers(exported.getAttribute("transform"))
          const size=el=>["width","height","rx"].map(attr=>parseFloat(el.getAttribute(attr)))
          const paths=clone.querySelectorAll('[data-element="stripe"] path, [data-element="turn"] path, [data-element="pen"] path')
          const expectedPaths=upstream.querySelectorAll("path")
          geometry=equal([x-box.x,y-box.y,...size(border)],[u,v,...size(exported)]) &&
            paths.length===8 && paths.length===expectedPaths.length && [...paths].every((p,i)=>
              equal(numbers(p.getAttribute("d")),numbers(expectedPaths[i].getAttribute("d"))))
        }
        // SVG image decoding uses intrinsic dimensions for text rasterization.
        // Preserve each scene's own viewport, including fractional heights.
        clone.setAttribute("width",box.width)
        clone.setAttribute("height",box.height)
        clone.style.cssText+=";width:"+box.width+"px;height:"+box.height+"px;max-height:none"
        const scale=devicePixelRatio
        const w=Math.ceil(Math.max(actual[0],target[0])*scale)
        const h=Math.ceil(Math.max(actual[1],target[1])*scale)
        if(w>4096||h>4096) throw Error("Oversized comparison")
        const canvas=document.createElement("canvas")
        canvas.width=3*w
        canvas.height=h
        const ctx=canvas.getContext("2d")
        // Always rasterize at the same origin, then copy pixels into the montage.
        const surface=document.createElement("canvas")
        surface.width=w
        surface.height=h
        const raster=surface.getContext("2d",{willReadFrequently:true})
        async function paint(src,size,x){
          const image=new Image()
          image.src="data:image/svg+xml;charset=utf-8,"+encodeURIComponent(src)
          await image.decode()
          raster.fillStyle=theme==="light"?"white":"#121212"
          raster.fillRect(0,0,w,h)
          raster.drawImage(image,0,0,size[0]*scale,size[1]*scale)
          const result=raster.getImageData(0,0,w,h)
          if(x!==undefined)ctx.putImageData(result,x,0)
          return result.data
        }
        const a=await paint(reference,target,0)
        const repeat=await paint(reference,target)
        if(!a.every((value,index)=>value===repeat[index]))throw Error("Unstable reference rasterization")
        const b=await paint(new XMLSerializer().serializeToString(clone),actual,w)
        // Control for the upstream export's per-drawing font subsetting.
        // Keep the raw reference and comparison unchanged in the first two panels.
        upstream.querySelector("style.style-fonts").textContent=faces.join("\n").replaceAll("GlintExcalifont","Excalifont")
        const control=await paint(new XMLSerializer().serializeToString(upstream),target)
        const diff=ctx.createImageData(w,h)
        let changed=0,absolute=0,matchedFontChanged=0,matchedFontMax=0,subsetChanged=0
        for(let i=0;i<a.length;i+=4){
          let max=0
          for(let j=i;j<i+3;j++){
            const delta=Math.abs(a[j]-b[j])
            absolute+=delta
            max=Math.max(max,delta)
          }
          if(max)changed++
          const delta=Math.max(...[0,1,2].map(j=>Math.abs(control[i+j]-b[i+j])))
          if(delta)matchedFontChanged++
          matchedFontMax=Math.max(matchedFontMax,delta)
          if(control[i]!==a[i]||control[i+1]!==a[i+1]||control[i+2]!==a[i+2])subsetChanged++
          diff.data[i]=max
          diff.data[i+3]=255
        }
        ctx.putImageData(diff,2*w,0)
        return {actual,target,geometry,scale,changed,matchedFontChanged,matchedFontMax,subsetChanged,pixels:w*h,meanAbsoluteRGB:absolute/(3*w*h),png:canvas.toDataURL().split(",")[1]}
      },{reference,theme})
      await writeFile(join(output,key+".png"),Buffer.from(png,"base64"))
      results.push({key,...metrics})
      console.log(key,JSON.stringify(metrics))
    }
  }
  await writeFile(join(output,"results.json"),JSON.stringify({chromium:browser.version(),results},null,2))
  for(const {actual,target,key,geometry,matchedFontChanged,matchedFontMax} of results) {
    assert.deepEqual(actual,target,key+" viewport")
    assert.ok(geometry,key+" geometry")
    // Nested translations round differently in the wide scene, which moves the
    // antialiasing of a few curve pixels by at most three of 255 levels.
    if(key.startsWith("Sketch")) assert.ok(matchedFontMax<=3 && matchedFontChanged<200,key+" pixels with identical font files")
    else assert.equal(matchedFontChanged,0,key+" pixels with identical font files")
  }
} finally {
  await browser.close()
}
