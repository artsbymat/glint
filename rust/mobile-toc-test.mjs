// Serve fixtures/mobile-toc and pass its base URL.
import assert from "node:assert/strict";
import { chromium } from "playwright";

const base = new URL(process.argv[2]);
const browser = await chromium.launch();
try {
  const page = await browser.newPage({
    viewport: { width: 320, height: 640 },
    isMobile: true,
    hasTouch: true,
  });
  page.setDefaultTimeout(10_000);
  await page.route("**/*", (route) =>
    new URL(route.request().url()).origin === base.origin ? route.continue() : route.abort(),
  );
  await page.goto(base.href);
  await page.waitForFunction(() => typeof window.spaNavigate === "function");

  const toggle = page.getByRole("button", { name: "Table of Contents", exact: true });
  const panel = page.locator("#mobile-toc-panel");
  const list = panel.locator(".toc-content");
  assert.equal(await toggle.getAttribute("aria-expanded"), "false");
  assert.equal(await list.isVisible(), false);
  const box = await toggle.boundingBox();
  assert.ok(box && box.width >= 44 && box.height >= 44 && box.x >= 0 && box.x + box.width <= 320, JSON.stringify(box));
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));

  await toggle.tap();
  assert.equal(await toggle.getAttribute("aria-expanded"), "true");
  await list.waitFor({ state: "visible" });
  assert.ok(await panel.evaluate((element) =>
    document.querySelector(".article-title").nextElementSibling === element,
  ));
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  assert.equal(await page.evaluate(() => scrollY), 0);
  const linkBox = await list.getByRole("link", { name: "First section" }).boundingBox();
  assert.ok(linkBox);
  await page.mouse.move(linkBox.x + 10, linkBox.y + 10);
  await page.mouse.wheel(0, 280);
  await page.waitForFunction(() => scrollY > 0);
  assert.equal(await list.evaluate((element) => element.scrollTop), 0);
  assert.equal(await toggle.getAttribute("aria-expanded"), "true");

  const outlineStyle = () => {
    const list = document.querySelector("#mobile-toc-panel .toc-content");
    const link = list.querySelector("a");
    const nested = list.querySelector(".depth-1");
    return [getComputedStyle(list).borderLeftWidth, getComputedStyle(link).fontSize,
      getComputedStyle(link).color, getComputedStyle(nested).paddingLeft];
  };
  const mobileOutlineStyle = await page.evaluate(outlineStyle);
  await page.setViewportSize({ width: 1280, height: 900 });
  const desktopOutlineStyle = await page.evaluate(() => {
    const list = document.querySelector(".sidebar.right .toc-content");
    const link = list.querySelector("a");
    const nested = list.querySelector(".depth-1");
    return [getComputedStyle(list).borderLeftWidth, getComputedStyle(link).fontSize,
      getComputedStyle(link).color, getComputedStyle(nested).paddingLeft];
  });
  assert.deepEqual(mobileOutlineStyle, desktopOutlineStyle);
  await page.setViewportSize({ width: 320, height: 640 });
  await panel.getByRole("link", { name: "First section" }).focus();
  await page.keyboard.press("Escape");
  assert.equal(await list.isVisible(), false);
  assert.ok(await toggle.evaluate((element) => document.activeElement === element));

  await toggle.tap();
  await toggle.tap();
  assert.equal(await toggle.getAttribute("aria-expanded"), "false");
  assert.ok(await toggle.evaluate((element) => document.activeElement === element));
  await toggle.tap();
  await panel.getByRole("link", { name: "Return to the trail" }).tap();
  await page.waitForURL("**/#return-to-the-trail");
  assert.equal(await list.isVisible(), true);
  assert.equal(await toggle.getAttribute("aria-expanded"), "true");
  assert.equal(await page.evaluate(() => document.activeElement.id), "return-to-the-trail");

  await page.getByRole("link", { name: "the next example", exact: true }).tap();
  await page.waitForURL("**/second");
  assert.equal(await toggle.getAttribute("aria-expanded"), "false");
  assert.equal(await list.isVisible(), false);

  for (const width of [801, 1024, 1200]) {
    await page.setViewportSize({ width, height: 900 });
    assert.equal(await page.locator(".mobile-toc-toggle").isVisible(), false);
    await list.waitFor({ state: "visible" });
    assert.equal(await page.locator(".sidebar.right .toc").isVisible(), false);
    assert.deepEqual(await page.evaluate(outlineStyle), desktopOutlineStyle);
  }
  await panel.getByRole("link", { name: "Another section" }).tap();
  await page.waitForURL("**/second#another-section");
  assert.equal(await list.isVisible(), true);
  assert.equal(await page.evaluate(() => document.activeElement.id), "another-section");
  await page.setViewportSize({ width: 800, height: 900 });
  assert.equal(await toggle.isVisible(), true);
  assert.equal(await list.isVisible(), false);
  await page.setViewportSize({ width: 1201, height: 900 });
  assert.equal(await page.locator(".mobile-toc-toggle").isVisible(), false);
  assert.equal(await list.isVisible(), false);
  assert.equal(await page.locator(".sidebar.right .toc").isVisible(), true);

  await page.setViewportSize({ width: 320, height: 640 });
  await page.goto(new URL("no-outline", base).href);
  assert.equal(await page.locator(".mobile-toc-toggle").count(), 0);
  console.log("ToC passed inline mobile toggle, page scrolling, persistent tablet outline, focus, SPA reset, and desktop checks");
} finally {
  await browser.close();
}
