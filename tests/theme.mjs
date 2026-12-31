import assert from "node:assert/strict"
import { execFileSync } from "node:child_process"
import { cp, mkdir, mkdtemp, rm, writeFile } from "node:fs/promises"
import { join, resolve } from "node:path"
import { tmpdir } from "node:os"
import { chromium } from "playwright"
import { serve } from "../rust/excalidraw-serve.mjs"

const root = await mkdtemp(join(tmpdir(), "glint-cascade-"))
const binary = resolve(process.argv[2])
const browser = await chromium.launch()
const put = async (path, text) => {
  await mkdir(join(root, path, ".."), {recursive: true})
  await writeFile(join(root, path), text)
}
const build = () => execFileSync(binary, ["build", "--no-og"], {cwd: root})
try {
  await cp(new URL("../fixtures/layout-and-spa", import.meta.url), join(root, "content"), {recursive:true})
  await put("content/notes/example.md", "---\ntitle: Example note\npublish: true\ndate: 2025-01-01\ntags: [layout]\n---\n")
  await put("glint.config.yaml", "configuration: {theme: {name: default, fontOrigin: local}}\nplugins: {search: true, tag-list: false}\n")
  build()
  const {origin, close} = await serve(join(root, "public"))
  try {
    for (const customized of [false, true]) {
      if (customized) {
        await put("glint.config.yaml", "configuration: {theme: {name: evening, fontOrigin: local}}\nplugins: {search: true, tag-list: true, ./plugins/banner: true}\n")
        await put("themes/evening/theme.yaml", "name: evening\n")
        await put("themes/evening/style.css", ".search{--theme:yes;--order:theme;--priority:theme!important}")
        await put("plugins/banner/plugin.yaml", "name: banner\nversion: 1.0.0\nassets: {styles: [style.css]}\n")
        await put("plugins/banner/style.css", ".search{--plugin:yes;--order:plugin;--priority:plugin!important}")
        await put("components/search/style.css", ".search{--component:yes;--order:component;--priority:component!important}")
        await put("assets/styles/custom.css", ".search{--order:global;--priority:global!important}")
        await put("assets/scripts/custom.js", 'document.addEventListener("nav",()=>document.body.dataset.checked="yes")')
        build()
      }
      for (const colorScheme of ["light", "dark"]) {
        const page = await browser.newPage({colorScheme})
        await page.route("**/*", r => r.request().url().startsWith(origin + "/") ? r.continue() : r.abort())
        await page.goto(origin, { waitUntil: "networkidle" })
        const values = () => page.locator(".search").first().evaluate(element => {
          const style = getComputedStyle(element)
          return ["theme","plugin","component","order","priority","light","color-background","color-link"]
            .map(key => style.getPropertyValue("--" + key).trim())
        })
        const tokens = await values()
        assert.equal(tokens[5], "")
        assert.ok(tokens[6] && tokens[7])
        if (customized) {
          assert.deepEqual(tokens.slice(0, 5), ["yes","yes","yes","global","plugin"])
          assert.equal(await page.locator("body").getAttribute("data-checked"), "yes")
          await page.addStyleTag({content:".search{--order:outside;--priority:outside!important}"})
          assert.deepEqual((await values()).slice(3,5), ["outside","plugin"])
        }
        for (const width of [390,799,800,801,1199,1200,1201,1440]) {
          await page.setViewportSize({width, height:900})
          const layout = await page.evaluate(() => [
            getComputedStyle(document.querySelector("#glint-body")).gridTemplateColumns.split(" ").length,
            document.documentElement.scrollWidth - innerWidth,
          ])
          assert.deepEqual(layout, [width <= 800 ? 1 : width <= 1200 ? 2 : 3, 0], String(width))
        }
        for (const path of ["/tags/", "/tags/layout", "/notes/"]) {
          await page.goto(origin + path)
          for (const width of [1440, 390]) {
            await page.setViewportSize({width, height:900})
            const row = await page.locator(".page-listing .section").first().evaluate(section => [
              getComputedStyle(section).display,
              getComputedStyle(section.closest("ul")).listStyleType,
              getComputedStyle(section.querySelector(".tags")).display,
              getComputedStyle(section.querySelector(".tags > li")).display === "list-item",
              getComputedStyle(section.querySelector(".tags > li")).listStyleType,
              document.documentElement.scrollWidth - innerWidth,
            ])
            const tags = customized ? ["flex", false, "none"] : ["block", true, "circle"]
            if (width === 390 && !customized) tags[0] = "none"
            assert.deepEqual(row, ["grid", "none", ...tags, 0], path)
          }
        }
        await page.close()
      }
    }
  } finally { close() }
} finally {
  await browser.close()
  await rm(root, {recursive: true})
}
