// Serve fixtures/slides with docs/glint.config.yaml and pass the site URL.
import assert from "node:assert/strict";
import { chromium } from "playwright";

const base = new URL(process.argv[2]);
const browser = await chromium.launch();
try {
  const backgrounds = new Set();
  for (const width of [1280, 390]) {
    const page = await browser.newPage({
      viewport: { width, height: 800 },
      reducedMotion: width === 390 ? "reduce" : "no-preference",
      colorScheme: width === 390 ? "dark" : "light",
    });
    page.setDefaultTimeout(5000);
    await page.addInitScript(() => {
      document.addEventListener("nav", () => { window.readyPath = location.pathname; });
    });
    await page.route("**/*", route => new URL(route.request().url()).origin === base.origin
      ? route.continue() : route.abort());
    const start = page.locator("article > button[data-glint-slides]");
    const dialog = page.locator("dialog.glint-slides[open]");
    await page.goto(new URL("invalid", base).href);
    assert.equal(await start.count(), 0);
    await page.goto(base.href);
    await page.waitForFunction(() => window.readyPath === location.pathname);
    await page.evaluate(() => { window.initialDocument = true; });
    assert.equal(await start.count(), 0);
    await page.locator('article a[data-slug="manual"]').click();
    await start.waitFor();
    await page.waitForFunction(() => window.readyPath === location.pathname);
    assert(await page.evaluate(() => window.initialDocument));
    assert.equal(await dialog.count(), 0);
    await start.click();
    assert.equal(await dialog.locator("output").innerText(), "1 / 2");
    const appearance = await dialog.evaluate(element => {
      const style = getComputedStyle(element);
      return {
        background: style.backgroundColor,
        font: style.fontFamily,
        articleFont: getComputedStyle(element.closest("article")).fontFamily,
        width: element.clientWidth,
      };
    });
    assert.equal(appearance.font, appearance.articleFont);
    assert.equal(appearance.width, width);
    backgrounds.add(appearance.background);
    assert.equal(await dialog.locator("hr").count(), 1);
    assert.equal(await dialog.locator("code").innerText(), "---");
    const progress = dialog.getByRole("progressbar");
    assert.equal(await progress.evaluate(bar => bar.position), 0);
    await page.keyboard.press("Space");
    await dialog.locator("table").waitFor();
    assert.equal(await progress.evaluate(bar => bar.position), 1);
    assert.equal(await dialog.locator(".markdown-preview-view").evaluate(view =>
      view.getAnimations().some(animation => animation.effect.getTiming().duration === 240)),
      width !== 390);

    await dialog.locator("img").evaluate(image => image.decode());
    await dialog.getByLabel("Previous slide").click();
    await dialog.getByLabel("Next slide").click();
    await page.keyboard.press("ArrowLeft");
    await dialog.locator("code").waitFor();
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("Escape");
    await dialog.waitFor({ state: "detached" });
    assert(await start.evaluate(button => button === document.activeElement));
    await page.locator('article a[data-slug="automatic"]').click();
    assert.equal(await dialog.locator("output").innerText(), "1 / 1");
    await dialog.getByLabel("Close presentation").click();
    await start.click();
    await dialog.waitFor();
    await dialog.locator('a[data-slug="manual"]').click();
    await page.waitForURL("**/manual");
    await dialog.waitFor({ state: "detached" });
    await page.goto(new URL("automatic", base).href);
    await dialog.waitFor();
    await page.keyboard.press("Escape");
    await start.waitFor();
    const layoutWidth = width === 1280 ? 1920 : width;
    const height = width === 1280 ? 960 : 800;
    await page.setViewportSize({ width: layoutWidth, height });
    await page.goto(new URL("layout", base).href);
    await page.evaluate(() => document.documentElement.setAttribute("saved-theme", "dark"));
    await dialog.waitFor();
    for (const heading of ["h1", "h2"]) {
      await dialog.locator(".markdown-preview-view").evaluate(view =>
        Promise.all(view.getAnimations().map(animation => animation.finished)));
      const bounds = await dialog.locator(heading).boundingBox();
      const close = await dialog.getByLabel("Close presentation").boundingBox();
      const controls = await dialog.locator(".slide-controls").boundingBox();
      if (process.env.SLIDE_CAPTURE_DIR) {
        await page.screenshot({ path: `${process.env.SLIDE_CAPTURE_DIR}/layout-${layoutWidth}-${heading}.png` });
      }
      const scale = await dialog.locator(heading).evaluate(node =>
        parseFloat(getComputedStyle(node).fontSize) / parseFloat(getComputedStyle(node.closest("dialog")).fontSize));
      assert(scale > (heading === "h1" ? 2 : 1.4));
      assert(Math.abs(bounds.x + bounds.width / 2 - layoutWidth / 2) < 2);
      assert(close.x > layoutWidth - 80 && close.y < 30 && close.height <= 48);
      assert(controls.x > layoutWidth / 2 && controls.y > height - 70);
      const content = await dialog.locator(".markdown-preview-view").boundingBox();
      assert(Math.abs(content.y + content.height / 2 - height / 2) < 2);
      await page.keyboard.press("ArrowRight");
    }
    const viewport = dialog.locator(".markdown-preview-view");
    assert(await viewport.evaluate(node => {
      node.scrollTop = node.scrollHeight;
      return node.lastElementChild.getBoundingClientRect().bottom <= node.getBoundingClientRect().bottom + 1;
    }));
    await page.close();
  }
  assert.equal(backgrounds.size, 2);
} finally {
  await browser.close();
}
