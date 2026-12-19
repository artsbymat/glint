// Build fixtures/nested-popovers, serve the output, and pass the base URL.
import assert from "node:assert/strict";
import { chromium } from "playwright";

const base = process.argv[2];
assert(base, "Expected the URL of the served popover fixture");

const browser = await chromium.launch();
try {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
  await page.route("**/*", (route) =>
    new URL(route.request().url()).origin === new URL(base).origin
      ? route.continue()
      : route.abort(),
  );
  await page.addInitScript(() => {
    window.previewEvents = [];
    document.addEventListener("popover", ({ detail }) => {
      window.previewEvents.push({
        id: detail.element.id,
        attached: document.body.contains(detail.element),
      });
    });
  });
  await page.goto(base, { waitUntil: "networkidle" });
  const active = page.locator("body > .popover.active-popover");
  const guide = active.filter({ hasText: "Guide introduction." });
  const details = active.filter({ hasText: "Details body." });
  const openGuide = page.locator("main").getByRole("link", { name: "Open guide preview" });

  await openGuide.hover();
  await guide.waitFor();
  await guide.getByRole("link", { name: "Open details preview" }).hover();
  await details.waitFor();
  assert.equal(await active.count(), 2);
  assert.equal(await details.getAttribute("data-parent-popover"), await guide.getAttribute("id"));
  assert.equal(await details.locator('[id="popover-internal-example-section"]').count(), 1);

  await details.getByText("Details body.").hover();
  assert.equal(await active.count(), 2);
  await guide.getByText("Guide introduction.").hover();
  await details.waitFor({ state: "detached" });
  assert.equal(await active.count(), 1);

  await page.mouse.move(0, 0);
  await guide.waitFor({ state: "detached" });
  await openGuide.hover();
  await guide.waitFor();
  await guide.getByRole("link", { name: "Open details preview" }).hover();
  await details.waitFor();
  assert.deepEqual(await page.evaluate(() => window.previewEvents), [
    { id: await guide.getAttribute("id"), attached: true },
    { id: await details.getAttribute("id"), attached: true },
  ]);

  console.log("Nested popovers and preview events passed");
} finally {
  await browser.close();
}
