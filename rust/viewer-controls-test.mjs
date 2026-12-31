// Pass the site built from fixtures/excalidraw. Exercise both camera adapters.
import assert from "node:assert/strict"
import { launch } from "./excalidraw-browser.mjs"
import { serve } from "./excalidraw-serve.mjs"

const { origin, close } = await serve(process.argv[2])
const browser = await launch()
try {
  for (const [path, selector] of [
    ["board.canvas", ".canvas-container"],
    ["launch.excalidraw", "glint-drawing"],
  ]) {
    for (const mobile of [false, true]) {
      const page = await browser.newPage({
        viewport: { width: mobile ? 390 : 1280, height: 800 },
        isMobile: mobile,
        hasTouch: mobile,
        reducedMotion: "reduce",
      })
      page.setDefaultTimeout(4000)
      await page.route("**/*", (r) =>
        r
          .request()
          .url()
          .startsWith(origin + "/")
          ? r.continue()
          : r.abort(),
      )
      await page.goto(origin + "/" + path)
      const host = page.locator(selector).first()
      const bar = host.locator(".viewer-tools").first()
      await bar.waitFor()
      const matrix = () =>
        host.evaluate((el) => {
          const viewport = el.querySelector(":scope > .canvas-viewport")
          const m = viewport
            ? new DOMMatrix(getComputedStyle(viewport).transform)
            : el.querySelector(":scope > svg").getScreenCTM()
          return [m.a, m.e, m.f]
        })
      const fit = async () => bar.locator(".canvas-reset-view").click()
      const initial = await matrix()
      const near = (a, b) => assert.ok(Math.abs(a - b) < 0.01, `${path}: ${a} vs ${b}`)
      if (mobile) {
        const sizes = await bar
          .locator("button")
          .evaluateAll((nodes) => nodes.map((b) => b.getBoundingClientRect().toJSON()))
        assert.equal(sizes.length, 5)
        assert.ok(sizes.every((b) => b.width >= 44 && b.height >= 44 && b.right <= 390 && b.bottom <= 800))
        await page.touchscreen.tap(82, 120)
        await page.touchscreen.tap(82, 120)
        near((await matrix())[0], 2 * initial[0])
        await fit()
        const session = await page.context().newCDPSession(page)
        const touch = (type, xs) =>
          session.send("Input.dispatchTouchEvent", {
            type,
            touchPoints: xs.map((x, id) => ({ x, y: 125, id })),
          })
        await touch("touchStart", [80, 160])
        await touch("touchMove", [60, 220])
        await touch("touchEnd", [])
        near((await matrix())[0], initial[0] * 2)
        assert.equal(await page.evaluate(() => visualViewport.scale), 1)
      } else {
        await page.mouse.move(100, 120)
        await page.mouse.wheel(0, 32)
        await page.waitForTimeout(100)
        const pan = await matrix()
        near(pan[0], initial[0])
        near(pan[2], initial[2] - 32)
        await page.keyboard.down("Control")
        await page.mouse.wheel(0, -100)
        await page.keyboard.up("Control")
        await page.waitForTimeout(100)
        const scaled = await matrix()
        assert.ok(scaled[0] > pan[0])
        near((100 - scaled[1]) / scaled[0], (100 - pan[1]) / pan[0])
        near((120 - scaled[2]) / scaled[0], (120 - pan[2]) / pan[0])
        await fit()
        await page.mouse.dblclick(90, 98)
        near((await matrix())[0], initial[0] * 2)
        await host.focus()
        await page.keyboard.press("0")
        near((await matrix())[0], initial[0])
        await page.keyboard.press("ArrowRight")
        near((await matrix())[1], initial[1] - 48)
        await page.keyboard.press("f")
        await page.waitForFunction(() => document.fullscreenElement)
        await page.keyboard.press("Escape")
        await page.waitForFunction(() => !document.fullscreenElement)
      }
      await bar.locator(".viewer-percent").click()
      near((await matrix())[0], 1)
      await bar.locator(".canvas-zoom-in").click()
      const saved = await matrix()
      near(saved[0], 1.25)
      await page.reload()
      await bar.waitFor()
      const restored = await matrix()
      restored.forEach((n, i) => near(n, saved[i]))
      await page.emulateMedia({ reducedMotion: "no-preference" })
      await bar.locator(".canvas-zoom-out").click()
      await page.waitForFunction(
        (el) => el.textContent === "100%",
        await bar.locator(".viewer-percent").elementHandle(),
      )
      await fit()
      await page.waitForFunction(
        ([el, scale]) => {
          const viewport = el.querySelector(":scope > .canvas-viewport")
          const current = viewport
            ? new DOMMatrix(getComputedStyle(viewport).transform).a
            : el.querySelector(":scope > svg").getScreenCTM().a
          return Math.abs(current - scale) < 0.00001
        },
        [await host.elementHandle(), initial[0]],
      )
      await page.close()
      console.log(path, mobile ? "mobile" : "desktop", "passed")
    }
  }
} finally {
  await browser.close()
  close()
}
