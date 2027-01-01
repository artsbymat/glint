// Serve fixtures/slides with docs/glint.config.yaml and pass the site URL and optional browser name.
import assert from "node:assert/strict";
import { chromium, firefox, webkit } from "playwright";

const base = new URL(process.argv[2]);
const engine = { chromium, firefox, webkit }[process.argv[3] ?? "chromium"];
const browser = await engine.launch();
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
      const tenth = node.querySelector("ol > li:nth-child(10)");
      const context = document.createElement("canvas").getContext("2d");
      context.font = getComputedStyle(tenth).font;
      const space = tenth.getBoundingClientRect().left - node.getBoundingClientRect().left;
      if (space < context.measureText("10. ").width) return false;
      node.scrollTop = node.scrollHeight;
      return node.lastElementChild.getBoundingClientRect().bottom <= node.getBoundingClientRect().bottom + 1;
    }));
    await page.keyboard.press("ArrowRight");
    const tasks = dialog.getByRole("checkbox");
    assert.equal(await tasks.nth(0).isChecked(), true);
    assert.equal(await tasks.nth(1).isChecked(), false);
    for (const item of [tasks.first(), dialog.locator(".callout-icon")]) {
      assert(await item.evaluate(node => {
        const font = parseFloat(getComputedStyle(node.parentElement).fontSize);
        const box = node.getBoundingClientRect();
        return box.width >= .8 * font && box.height >= .8 * font;
      }));
    }
    assert(await tasks.nth(1).evaluate(input =>
      getComputedStyle(input.closest("li")).textDecorationLine === "none"));
    await tasks.nth(1).click();
    assert(await tasks.nth(1).isChecked());
    await page.keyboard.press("Escape");
    const article = page.locator("article > .markdown-preview-view");
    assert(await article.getByRole("checkbox").nth(1).isChecked());
    await start.click();
    assert.equal(await dialog.locator("output").innerText(), "1 / 4");
    await page.keyboard.press("Alt+ArrowRight");
    assert.equal(await dialog.locator("output").innerText(), "1 / 4");
    for (let i = 0; i < 5; i++) await page.keyboard.press("ArrowRight");
    assert.equal(await dialog.locator("output").innerText(), "4 / 4");
    assert(await tasks.nth(1).isChecked());
    await page.close();
  }
  assert.equal(backgrounds.size, 2);
  for (const colorScheme of ["light", "dark"]) {
    const page = await browser.newPage({ colorScheme, hasTouch: true, reducedMotion: "reduce" });
    page.setDefaultTimeout(5000);
    const errors = [];
    page.on("pageerror", error => errors.push(error.message));
    await page.route("**/*", route => new URL(route.request().url()).origin === base.origin
      ? route.continue() : route.abort());
    await page.goto(new URL("layout", base).href);
    const dialog = page.locator("dialog.glint-slides[open]");
    const view = dialog.locator(".markdown-preview-view");
    const next = dialog.getByLabel("Next slide");
    const previous = dialog.getByLabel("Previous slide");
    await dialog.waitFor();
    await page.evaluate(() => document.fonts.ready);
    assert(await next.evaluate(button => button.getBoundingClientRect().width >= 44));
    for (const [width, height] of [[320, 568], [844, 390], [768, 1024], [1366, 768], [1920, 960], [2560, 1440]]) {
      await page.setViewportSize({ width, height });
      const label = engine.name() + " " + colorScheme + " " + width;
      await page.keyboard.press("ArrowLeft");
      assert(await previous.isDisabled(), label);
      for (let index = 0; index < 4; index++) {
        if (index) await next.tap();
        assert.equal(await dialog.locator("output").innerText(), (index + 1) + " / 4", label);
        const bounds = await view.boundingBox();
        const close = await dialog.getByLabel("Close presentation").boundingBox();
        const controls = await dialog.locator(".slide-controls").boundingBox();
        assert(close.y + close.height <= bounds.y + 1, label + " close");
        assert(bounds.y + bounds.height <= controls.y + 1, label + " controls");
        assert(await view.evaluate(el => el.scrollWidth <= el.clientWidth + 1 && el.scrollTop === 0),
          label + " overflow on slide " + (index + 1));
        if (index === 2) await view.evaluate(el => { el.scrollTop = el.scrollHeight; });
      }
      assert(await next.isDisabled(), label);
      await page.keyboard.press("ArrowRight");
      await previous.tap();
      assert.equal(await view.evaluate(el => el.scrollTop), 0, label);
      await page.keyboard.press("ArrowLeft");
      await page.keyboard.press("ArrowLeft");
      assert(await previous.isDisabled(), label);
    }
    assert.deepEqual(errors, []);
    await page.close();
  }
} finally {
  await browser.close();
}
