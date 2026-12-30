// Pass a served layout-and-spa fixture URL and an external capture directory.
import assert from "node:assert/strict";
import { mkdir } from "node:fs/promises";
import { join } from "node:path";
import { chromium } from "playwright";

const [, , base, output] = process.argv;
assert(base && output, "Expected a fixture URL and capture directory");
const origin = new URL(base).origin;
await mkdir(output, { recursive: true });
const browser = await chromium.launch();
try {
  for (const [width, height] of [[1440, 900], [390, 844]]) {
    for (const colorScheme of ["light", "dark"]) {
      const samples = [];
      for (let trial = 0; trial < 5; trial++) {
        const page = await browser.newPage({ viewport: { width, height }, colorScheme });
        page.setDefaultTimeout(10000);
        await page.route("**/*", (route) =>
          new URL(route.request().url()).origin === origin ? route.continue() : route.abort(),
        );
        await page.goto(base, { waitUntil: "networkidle" });
        assert.equal(await page.locator("html").getAttribute("saved-theme"), colorScheme);
        const transfer = await page.evaluate(() => {
          const entries = [...performance.getEntriesByType("navigation"),
            ...performance.getEntriesByType("resource")].filter(
            (entry) => new URL(entry.name).origin === location.origin,
          );
          const bytes = (list) => list.reduce((sum, entry) => sum + entry.transferSize, 0);
          return {
            total: bytes(entries),
            css: bytes(entries.filter((entry) => new URL(entry.name).pathname.endsWith(".css"))),
            duplicates: entries.length - new Set(entries.map(entry => entry.name)).size,
            js: bytes(entries.filter((entry) => new URL(entry.name).pathname.endsWith(".js"))),
          };
        });
        assert(transfer.js > 0);
        if (!trial) await page.screenshot({ path: join(output, width + "-" + colorScheme + ".png") });
        const link = page.locator("article a[data-slug=second]").first();
        await link.evaluate((a) => a.addEventListener("click", () => {
          window.clickStart = performance.now();
        }, { once: true }));
        await link.click();
        await page.locator("article").getByText("Second page", { exact: true }).first().waitFor();
        const navigationMs = await page.evaluate(() => performance.now() - window.clickStart);
        assert(Number.isFinite(navigationMs), "Expected SPA navigation");
        samples.push({ ...transfer, navigationMs });
        await page.close();
      }
      console.log(JSON.stringify({ width, colorScheme, samples }));
    }
  }
} finally {
  await browser.close();
}
