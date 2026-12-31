// Serve fixtures/tweets with SPA enabled and pass the base URL.
import assert from "node:assert/strict";
import { chromium } from "playwright";

const base = new URL(process.argv[2]);
const widget = "https://platform.twitter.com/widgets.js";
const id = "1234567890123456789";
const browser = await chromium.launch();
try {
  const page = await browser.newPage();
  page.setDefaultTimeout(6000);
  let requests = 0;
  let blocked = false;
  await page.route("**/*", route => {
    const url = new URL(route.request().url());
    if (url.origin === base.origin) return route.continue();
    if (url.href !== widget) return route.abort();
    requests++;
    if (blocked) return route.abort();
    return route.fulfill({
      contentType: "application/javascript",
      body: `window.twttr = {widgets: {
        async createTweet(id, container, options) {
          if (!options.dnt) throw Error("Expected DNT");
          const el = document.createElement("strong");
          el.textContent = id;
          el.dataset.theme = options.theme;
          const frame = document.createElement("iframe");
          frame.srcdoc = "<body style='background:white'></body>";
          frame.style.height = "8px";
          container.append(el, frame);
          return el;
        }
      }};`,
    });
  });
  await page.addInitScript(() => localStorage.setItem("theme", "dark"));
  await page.goto(base.href, { waitUntil: "networkidle" });
  assert.equal(requests, 0);
  await page.evaluate(() => { window.initialDocument = document; });
  for (const label of ["Open posts", "Open copy"]) {
    await page.locator("main").getByRole("link", {name: label}).click();
    const tweets = page.locator("main article glint-tweet");
    await tweets.first().waitFor();
    assert.ok(await page.evaluate(() => window.initialDocument === document));
    assert.equal(await tweets.count(), 2);
    if (label === "Open posts") {
      assert.equal(requests, 0);
      assert.equal(await tweets.first().locator("a").getAttribute("href"), `https://x.com/example/status/${id}`);
    }
    await tweets.first().scrollIntoViewIfNeeded();
    await tweets.last().locator("strong").waitFor();
    assert.deepEqual(await tweets.locator("strong").allTextContents(), [id, "9876543210987654321"]);
    assert.equal(await tweets.locator("a:visible").count(), 0);
    assert.equal(requests, 1);
    if (label === "Open posts") {
      assert.equal(await tweets.locator('strong[data-theme="dark"]').count(), 2);
      assert.equal(await tweets.first().locator("iframe").evaluate(frame => getComputedStyle(frame).clipPath), "inset(0px round 12px)");
      await page.evaluate(() => document.documentElement.setAttribute("saved-theme", "light"));
      await tweets.last().locator('strong[data-theme="light"]').waitFor();
      assert.equal(await tweets.locator('strong[data-theme="dark"]').count(), 0);
      await page.locator("main article").getByRole("link", {name: "More posts"}).click();
      await page.locator('main glint-tweet[data-id="1234567890123456790"]').waitFor();
      await tweets.first().scrollIntoViewIfNeeded();
      await tweets.last().locator("strong").waitFor();
      assert.deepEqual(await tweets.locator("strong").allTextContents(), ["1234567890123456790", "9876543210987654322"]);
    }
    await page.locator("main article").getByRole("link", {name: "Return home"}).click();
    await page.locator("main").getByRole("link", {name: "Open copy"}).waitFor();
  }

  blocked = true;
  await page.goto(new URL("posts", base).href, { waitUntil: "networkidle" });
  const failed = page.waitForEvent("requestfailed", request => request.url() === widget);
  const link = page.locator("main article glint-tweet a").first();
  await link.scrollIntoViewIfNeeded();
  await failed;
  assert.ok(await link.isVisible());
  assert.equal(await link.getAttribute("href"), `https://x.com/example/status/${id}`);
  console.log("Lazy Tweet loading, SPA navigation, transclusion and blocked script fallback passed");
} finally {
  await browser.close();
}
