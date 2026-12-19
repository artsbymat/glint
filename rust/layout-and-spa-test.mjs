// Build fixtures/layout-and-spa, serve the output, and pass the base URL.
import assert from "node:assert/strict";
import { chromium } from "playwright";

const base = process.argv[2];
assert(base, "Expected the URL of the served layout fixture");
const origin = new URL(base).origin;
const browser = await chromium.launch();
try {
  const page = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  await page.route("**/*", (route) =>
    new URL(route.request().url()).origin === origin ? route.continue() : route.abort(),
  );
  await page.goto(base, { waitUntil: "networkidle" });

  for (const [width, columns, left, right] of [
    [799, 1, "row", "row"],
    [800, 1, "row", "row"],
    [801, 2, "column", "row"],
    [1199, 2, "column", "row"],
    [1200, 2, "column", "row"],
    [1201, 3, "column", "column"],
  ]) {
    await page.setViewportSize({ width, height: 900 });
    const layout = await page.evaluate(() => {
      const grid = getComputedStyle(document.querySelector("#quartz-body"));
      return [
        grid.gridTemplateAreas.match(/"([^"]+)"/)?.[1].split(" ").length,
        grid.gridTemplateColumns.split(" ").length,
        getComputedStyle(document.querySelector(".sidebar.left")).flexDirection,
        getComputedStyle(document.querySelector(".sidebar.right")).flexDirection,
      ];
    });
    assert.deepEqual(layout, [columns, columns, left, right], `Layout at ${width}px`);
  }

  await page.setViewportSize({ width: 1200, height: 900 });
  await page.locator(".search-button").click();
  const search = page.locator(".search-container.active .search-space");
  await search.waitFor();
  const widthAt = async (width) => {
    await page.setViewportSize({ width, height: 900 });
    return search.evaluate((dialog) =>
      dialog.getBoundingClientRect().width / dialog.parentElement.getBoundingClientRect().width,
    );
  };
  const tablet = await widthAt(1199);
  assert.ok(tablet >= 0.89 && tablet <= 0.93, `Tablet Search width: ${tablet}`);
  assert.ok(Math.abs(await widthAt(1200) - tablet) < 0.002, "Search stays tablet-width at 1200px");
  assert.ok(await widthAt(1201) < tablet, "Search returns to desktop width above 1200px");
  await page.keyboard.press("Escape");

  await page.evaluate(() => {
    const external = document.createElement("meta");
    external.name = "synthetic-external-head";
    document.head.append(external);
    window.externalHead = external;
    window.originalCanonical = document.head.querySelector('link[rel="canonical"]');
  });
  await page.locator("main").getByRole("link", { name: "Open second page" }).click();
  await page.waitForFunction(() => document.title.includes("Second example"));
  assert.ok(await page.evaluate(() =>
    window.externalHead?.parentElement === document.head &&
    !window.originalCanonical.isConnected &&
    document.head.querySelector('link[rel="canonical"]').getAttribute("href").endsWith("/second"),
  ), "SPA preserves the external node and replaces page metadata");
  await page.locator("main").getByRole("link", { name: "Return to the example" }).click();
  await page.waitForFunction(() => document.title.includes("Layout example"));
  assert.ok(await page.evaluate(() =>
    window.externalHead?.parentElement === document.head &&
    document.head.querySelectorAll('link[rel="canonical"]').length === 1,
  ), "External node survives a second navigation without duplicate page metadata");

  console.log("Responsive layout, Search, and SPA head preservation passed");
} finally {
  await browser.close();
}
