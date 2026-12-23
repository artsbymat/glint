// Linux. Run from the repository root with a release binary.
import assert from "node:assert/strict"
import {execFileSync} from "node:child_process"
import {mkdtemp,rm,stat,writeFile,mkdir} from "node:fs/promises"
import {tmpdir} from "node:os"
import {join} from "node:path"
import {chromium} from "playwright"
import {serve} from "./excalidraw-serve.mjs"

const root = await mkdtemp(join(tmpdir(),"glint-bench-"))
const site = join(root,"site")
const {origin,close} = await serve(site)
const browser = await chromium.launch()
try {
  console.log(browser.version(),"case build_ms rss_KiB html_bytes paint_ms zoom_ms controls retained_JS_bytes")
  for (const size of [100,1000,5000,10000,50100,"inline"]) {
    const src = join(root,String(size))
    await mkdir(src)
    const inline = size === "inline"
    const n = inline ? 100 : size
    const columns = Math.ceil(Math.sqrt(n))
    const elements = Array.from({length:n},(_,i)=>({
      type:"rectangle",id:"r"+i,x:i%columns*24,y:Math.floor(i/columns)*24,width:20,height:20,roughness:0
    }))
    await writeFile(join(src,"Grid.excalidraw"),JSON.stringify({elements}))
    await writeFile(join(src,"index.md"),"Home")
    if (inline) await writeFile(join(src,"Copies.md"),"![[Grid.excalidraw]]\n\n".repeat(50))
    const build = execFileSync("python3",["-c",`
import resource, subprocess, sys, time
start = time.monotonic()
subprocess.run(sys.argv[1:], stdout=subprocess.DEVNULL, check=True)
print(round(1000*(time.monotonic()-start)), resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss)
`,process.argv[2],"build","--no-og","-d",src,"-c","fixtures/excalidraw/glint.config.yaml","-o",site]).toString().trim()
    const path = inline ? "/copies" : "/grid.excalidraw"
    const page = await browser.newPage({viewport:{width:1280,height:800}})
    await page.route(url=>url.origin!==origin,r=>r.abort())
    const cdp = await page.context().newCDPSession(page)
    const heap = async () => {
      await cdp.send("HeapProfiler.collectGarbage")
      return (await cdp.send("Runtime.getHeapUsage")).usedSize
    }
    await page.goto(origin)
    const before = await heap()
    await page.goto(origin+path)
    const [paint,zoom,controls] = await page.evaluate(async()=>{
      const frames = ()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve(performance.now()))))
      const paint = await frames()
      const svg = document.querySelector("glint-drawing > svg")
      const box = svg.getAttribute("viewBox")
      const start = performance.now()
      document.querySelector('button[aria-label="Zoom in"]').click()
      const zoom = await frames()-start
      if (box === svg.getAttribute("viewBox")) throw Error("Zoom failed")
      return [Math.round(paint),Math.round(zoom),document.querySelectorAll(".drawing-controls").length]
    })
    assert.equal(await page.locator("glint-drawing [data-element]").count(),inline ? 50*n : n)
    if (inline) {
      assert(controls > 0 && controls < 50)
      const last = page.locator("glint-drawing").last()
      await last.scrollIntoViewIfNeeded()
      await last.locator(".drawing-controls").waitFor()
    }
    await page.evaluate(()=>window.spaNavigate(new URL("/",location.origin)))
    await page.waitForFunction(()=>!document.querySelector("glint-drawing"))
    await page.waitForTimeout(500)
    console.log(size,build,(await stat(site+path+".html")).size,paint,zoom,controls,await heap()-before)
    await page.close()
  }
} finally {
  await browser.close()
  close()
  await rm(root,{recursive:true,force:true})
}
