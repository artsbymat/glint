// Run from the repository root with a built Glint binary.
import {spawn} from "node:child_process"
import {mkdtemp,rm,writeFile} from "node:fs/promises"
import {tmpdir} from "node:os"
import {join} from "node:path"
import {chromium} from "playwright"

const root = await mkdtemp(join(tmpdir(),"glint-live-"))
const browser = await chromium.launch()
const note = text => writeFile(join(root,"Note.md"),text)
await note("BeforeChange")
await writeFile(join(root,"index.md"),"![[Map.excalidraw]]")
await writeFile(join(root,"Map.excalidraw"),JSON.stringify({elements:[
  {id:"note",type:"embeddable",width:300,height:200,link:"[[Note]]"}
]}))
const child = spawn(process.argv[2],["build","--serve","--port","0","--wsPort","0","--no-og",
  "-d",root,"-c","fixtures/excalidraw/glint.config.yaml","-o",root+"-site"])
try {
  const url = await new Promise((resolve,reject)=>{
    const timer = setTimeout(()=>reject(Error("Server timeout")),15000)
    const check = chunk=>{
      const match = String(chunk).match(/http:\/\/(?:127\.0\.0\.1|localhost):\d+/)
      if (match) {clearTimeout(timer); resolve(match[0])}
    }
    child.stdout.on("data",check)
    child.stderr.on("data",check)
    child.on("error",reject)
  })
  const page = await browser.newPage()
  await page.route(url=>url.hostname!=="127.0.0.1" && url.hostname!=="localhost",r=>r.abort())
  const socket = page.waitForEvent("websocket")
  await page.goto(url)
  const drawing = page.locator("glint-drawing")
  await drawing.getByText("BeforeChange").waitFor()
  await socket
  await note("AfterChange")
  await drawing.getByText("AfterChange").waitFor()
  await note("---\ndraft: true\n---\nAfterChange")
  await page.waitForEvent("load")
  await drawing.waitFor()
  if ((await page.content()).includes("AfterChange")) throw Error("Draft stayed visible")
} finally {
  child.kill()
  await browser.close()
  for (const dir of [root,root+"-site"]) await rm(dir,{recursive:true,force:true})
}
