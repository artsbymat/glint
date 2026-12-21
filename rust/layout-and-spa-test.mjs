// Build fixtures/layout-and-spa, serve the output, and pass the base URL.
import assert from "node:assert/strict";
import { chromium } from "playwright";

const base = process.argv[2];
assert(base, "Expected the URL of the served layout fixture");
const origin = new URL(base).origin;
const browser = await chromium.launch();
try {
  const page = await browser.newPage({ viewport: { width: 1200, height: 900 } });
  page.setDefaultTimeout(10000);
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
      const grid = getComputedStyle(document.querySelector("#glint-body"));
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
  await page.keyboard.press("ControlOrMeta+Shift+K");
  const tagSearch = page.locator(".search-container.active");
  const searchInput = tagSearch.locator(".search-bar");
  assert.equal(await searchInput.inputValue(), "#");
  await tagSearch.getByRole("option", { name: "#examples/second", exact: true }).click();
  assert.equal(await searchInput.inputValue(), "#examples/second ");
  const results = tagSearch.locator(".result-card:not(.no-match)");
  await results.filter({ hasText: "Second example" }).waitFor();
  assert.equal(await results.count(), 1);
  await searchInput.fill("Second #layout");
  await results.locator(".match-tag").filter({ hasText: "#layout" }).waitFor();
  assert.equal(await results.count(), 1);
  await page.keyboard.press("Escape");
  await tagSearch.getByRole("option").first().waitFor({ state: "hidden" });
  await page.keyboard.press("Escape");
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
  await search.locator(".search-bar").fill("Second example");
  await search.locator(".result-card").filter({ hasText: "Second example" }).first().waitFor();
  await page.keyboard.press("Escape");

  await page.evaluate(() => {
    const external = document.createElement("meta");
    external.name = "synthetic-external-head";
    document.head.append(external);
    window.externalHead = external;
    window.originalCanonical = document.head.querySelector('link[rel="canonical"]');
  });
  const explorer = page.locator(".explorer-ul").first();
  await explorer.getByRole("link", { name: "Second example" }).click();
  await page.waitForFunction(() => document.title.includes("Second example"));
  await explorer.locator("a.is-active").filter({ hasText: "Second example" }).waitFor();
  assert.ok(await page.evaluate(() =>
    window.externalHead?.parentElement === document.head &&
    !window.originalCanonical.isConnected &&
    document.head.querySelector('link[rel="canonical"]').getAttribute("href").endsWith("/second"),
  ), "SPA preserves the external node and replaces page metadata");
  await page.locator(".mermaid-diagram .expand-button").click();
  const diagram = page.locator("#mermaid-container.active .mermaid-content svg");
  const bounds = async () => {
    await diagram.evaluate(async (svg) => {
      await Promise.all(svg.parentElement.getAnimations().map((animation) => animation.finished));
    });
    const box = await diagram.boundingBox();
    assert.ok(box, "The expanded Mermaid diagram is visible");
    return { x: box.x + box.width / 2, y: box.y + box.height / 2, width: box.width };
  };
  const initial = await bounds();
  for (const [label, direction] of [["Zoom in", 1], ["Zoom out", -1], ["Zoom out", -1]]) {
    const before = await bounds();
    await page.getByRole("button", { name: label }).click();
    const after = await bounds();
    assert.ok(direction * (after.width - before.width) > 1, `${label} changes the diagram size`);
    assert.ok(
      Math.abs(after.x - initial.x) < 1 && Math.abs(after.y - initial.y) < 1,
      `${label} keeps the diagram centered (shift: ${after.x - initial.x}, ${after.y - initial.y})`,
    );
  }
  await page.keyboard.press("Escape");
  await page.locator("main").getByRole("link", { name: "Return to the example" }).click();
  await page.waitForFunction(() => document.title.includes("Layout example"));
  assert.ok(await page.evaluate(() =>
    window.externalHead?.parentElement === document.head &&
    document.head.querySelectorAll('link[rel="canonical"]').length === 1,
  ), "External node survives a second navigation without duplicate page metadata");

  const mobile = await browser.newPage({
    viewport: { width: 390, height: 844 },
    isMobile: true,
    hasTouch: true,
  });
  await mobile.route("**/*", (route) =>
    new URL(route.request().url()).origin === origin ? route.continue() : route.abort(),
  );
  await mobile.goto(base);
  await mobile.locator(".search-button").tap();
  const mobileSearch = mobile.locator(".search-container.active");
  await mobileSearch.locator(".search-bar").fill("#");
  await mobileSearch.getByRole("option", { name: "#layout", exact: true }).tap();
  await mobileSearch.locator(".result-card").filter({ hasText: "Second example" }).waitFor();
  await mobile.keyboard.press("Escape");

  const mobileToggle = mobile.locator(".mobile-explorer");
  await mobileToggle.tap();
  assert.equal(await mobileToggle.getAttribute("aria-expanded"), "true");
  await mobile.locator(".explorer-ul").getByRole("link", { name: "Second example" }).tap();
  await mobile.waitForFunction(() => document.title.includes("Second example"));
  assert.equal(await mobileToggle.getAttribute("aria-expanded"), "false",
    "Explorer closes after mobile SPA navigation");
  assert.equal(await mobile.locator(".explorer").evaluate((panel) =>
    panel.classList.contains("collapsed")), true);
  assert.equal(await mobile.locator("html").evaluate((root) =>
    root.classList.contains("mobile-no-scroll")), false);

  console.log("Responsive layout, text and tag search, SPA head preservation, and mobile Explorer passed");
} finally {
  await browser.close();
}
