// Run against built docs to check the cascade with real component markup.
import assert from "node:assert/strict"
import { chromium } from "playwright"
import { serve } from "../rust/excalidraw-serve.mjs"

const { origin, close } = await serve(process.argv[2] ?? "docs/public")
const browser = await chromium.launch()
try {
  for (const colorScheme of ["light", "dark"]) {
    const page = await browser.newPage({ colorScheme })
    await page.route("**/*", route => new URL(route.request().url()).origin === origin
      ? route.continue() : route.abort())
    await page.goto(origin + "/2-write/plan-a-trip-with-canvas-and-bases")
    for (const width of [390, 905, 1440]) {
      await page.setViewportSize({ width, height: 950 })
      const styles = await page.evaluate(() => {
        const rem = parseFloat(getComputedStyle(document.documentElement).fontSize)
        const probe = document.body.appendChild(document.createElement("span"))
        probe.style.color = "var(--color-text-muted)"
        const muted = getComputedStyle(probe).color
        probe.remove()
        const label = getComputedStyle(document.querySelector(".canvas-file-label a"))
        return {
          links: [...document.querySelectorAll(".reading-order a.internal")].map(link => {
            const css = getComputedStyle(link)
            return [parseFloat(css.paddingTop) / rem, parseFloat(css.paddingLeft) / rem, css.borderRadius]
          }),
          label: [label.color, label.backgroundColor, label.padding, label.borderRadius],
          muted,
          margin: getComputedStyle(document.querySelector(".explorer-ul > .overflow-end")).margin,
        }
      })
      const context = colorScheme + " at " + width
      assert.deepEqual(styles.links, [[0.75, 1, "8px"], [0.75, 1, "8px"]], context)
      assert.deepEqual(styles.label, [styles.muted, "rgba(0, 0, 0, 0)", "0px", "0px"], context)
      assert.equal(styles.margin, "0px", context)
    }
    await page.close()
  }
} finally {
  await browser.close()
  await close()
}
