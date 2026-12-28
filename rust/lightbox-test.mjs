// Serve fixtures/lightbox and pass its base URL.
import assert from "node:assert/strict";
import { chromium } from "playwright";

const base = new URL(process.argv[2]);
const browser = await chromium.launch();
try {
  const page = await browser.newPage({ viewport: { width: 1000, height: 700 } });
  page.setDefaultTimeout(10_000);
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.route("**/*", (route) =>
    new URL(route.request().url()).origin === base.origin ? route.continue() : route.abort(),
  );
  await page.goto(base.href);
  await page.waitForFunction(() => typeof window.spaNavigate === "function");
  const dialog = page.locator("dialog.glint-lightbox");
  const picture = page.locator("[data-glint-lightbox]");
  await picture.waitFor();
  assert.equal(await picture.count(), 1);

  await picture.click();
  const large = await dialog.locator("img").boundingBox();
  const small = await picture.boundingBox();
  assert.equal(Math.round(small.width), 300);
  assert.ok(large.width > 900 && large.x >= 0 && large.x + large.width <= 1000, JSON.stringify(large));
  assert.ok(large.y >= 0 && large.y + large.height <= 700, JSON.stringify(large));
  if (process.argv[3]) await page.screenshot({ path: process.argv[3] });
  await dialog.locator("img").click();
  assert.equal(await dialog.count(), 1);
  await page.keyboard.press("Escape");
  await dialog.waitFor({ state: "detached" });

  await picture.focus();
  for (const key of ["Enter", "Space"]) {
    await page.keyboard.press(key);
    await dialog.waitFor();
    await dialog.getByRole("button", { name: "Close" }).click();
    await dialog.waitFor({ state: "detached" });
    assert.ok(await picture.evaluate((image) => image === document.activeElement), key);
  }
  await picture.click();
  await page.mouse.click(500, 5);
  await dialog.waitFor({ state: "detached" });

  await page.getByRole("img", { name: "Linked" }).click();
  await page.waitForURL("**/other*");
  assert.equal(await dialog.count(), 0);
  const second = page.getByRole("button", { name: "Second picture" });
  await second.waitFor();
  await page.evaluate(() => {
    document.querySelector("article").style.paddingBottom = "3000px";
    window.scrollTo(0, 60);
    window.sameDocument = true;
    window.navigations = 0;
    document.addEventListener("prenav", () => window.navigations++);
  });
  const settle = () => page.waitForTimeout(300);
  const state = () => page.evaluate(() => [location.pathname, scrollY, history.state?.glintLightbox ?? false,
    window.sameDocument, window.navigations]);
  await settle();
  const before = await state();
  for (const close of ["back", "escape", "back", "outside"]) {
    await second.click();
    await dialog.waitFor();
    if (close === "back") await page.evaluate(() => history.back());
    else if (close === "escape") await page.keyboard.press("Escape");
    else await page.mouse.click(500, 5);
    await dialog.waitFor({ state: "detached" });
    await settle();
    assert.deepEqual(await state(), before, close);
  }
  await second.click();
  await dialog.waitFor();
  await page.reload();
  await second.waitFor();
  await settle();
  assert.equal((await state())[2], false);
  assert.equal(await dialog.count(), 0);

  await second.click();
  await dialog.waitFor();
  await page.evaluate(() => history.go(-2));
  await dialog.waitFor({ state: "detached" });
  await page.locator('[data-glint-lightbox][alt="wide.svg"]').waitFor();
  assert.equal(await picture.count(), 1);

  await page.goto(new URL("locked", base).href);
  await page.locator("input[type=password]").fill("demo");
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: "Private picture" }).click();
  await dialog.waitFor();
  await page.keyboard.press("Escape");
  await dialog.waitFor({ state: "detached" });

  const mobile = await browser.newPage({ viewport: { width: 360, height: 640 }, isMobile: true, hasTouch: true });
  await mobile.goto(new URL("other", base).href);
  await mobile.locator("[data-glint-lightbox]").tap();
  const box = await mobile.locator("dialog.glint-lightbox img").boundingBox();
  assert.ok(box.x >= 0 && box.x + box.width <= 360, JSON.stringify(box));
  const close = await mobile.locator("dialog.glint-lightbox button").boundingBox();
  assert.ok(close.width >= 44 && close.height >= 44);
  await mobile.locator("dialog.glint-lightbox button").tap();
  await mobile.locator("dialog.glint-lightbox").waitFor({ state: "detached" });
  await mobile.locator("[data-glint-lightbox]").tap();
  await mobile.locator("dialog.glint-lightbox").waitFor();
  await mobile.evaluate(() => history.back());
  await mobile.locator("dialog.glint-lightbox").waitFor({ state: "detached" });
  assert.ok(mobile.url().endsWith("/other"), mobile.url());
  assert.deepEqual(errors, []);
  console.log("lightbox ok");
} finally {
  await browser.close();
}
