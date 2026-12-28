// Pass the served fixture URL and an ignored directory for screenshots.
import assert from "node:assert/strict";
import { mkdir } from "node:fs/promises";
import { join } from "node:path";
import { chromium } from "playwright";

const [baseUrl, output] = process.argv.slice(2);
assert(baseUrl && output, "Expected a fixture URL and screenshot directory");
await mkdir(output, { recursive: true });
const browser = await chromium.launch();
const active = ".bases-view.is-active";
const items = (locator) => locator.locator("[data-base-item]").evaluateAll(
  (nodes) => nodes.map((node) => node.dataset.baseItem),
);
const localScroll = (locator) => locator.evaluate((element) => {
  const scrolled = element.scrollWidth > element.clientWidth;
  element.scrollLeft = 80;
  return scrolled && element.scrollLeft > 0;
});

try {
  for (const [size, viewport] of Object.entries({
    desktop: { width: 1280, height: 900 },
    mobile: { width: 390, height: 844 },
  })) {
    for (const theme of ["light", "dark"]) {
      const page = await browser.newPage({ viewport, colorScheme: theme });
      await page.addInitScript((value) => localStorage.setItem("theme", value), theme);
      await page.route("**/*", async (route) => {
        const url = new URL(route.request().url());
        if (!url.href.startsWith(baseUrl)) return route.abort();
        if (/\/item-\d+$/.test(url.pathname)) {
          url.pathname += ".html";
          return route.fulfill({ response: await route.fetch({ url: url.href }) });
        }
        return route.continue();
      });
      await page.goto(new URL("catalog.base.html", baseUrl).href, { waitUntil: "networkidle" });
      assert.equal(await page.locator("html").getAttribute("saved-theme"), theme);
      const base = page.locator(".glint-bases");
      const picker = base.getByRole("combobox", { name: "View", exact: true });
      const panel = base.locator(active);
      assert.equal(await base.locator("[data-base-tools]:visible").innerText(), "5 of 6 results");
      assert.equal(await panel.locator("tfoot .bases-summary-value").innerText(), "27");
      const original = await items(panel);
      const groups = await panel.locator(".bases-table-group-header").allTextContents();
      const score = panel.getByRole("button", { name: "Score", exact: true });
      const icon = () => score.locator("span").evaluate((node) => getComputedStyle(node).opacity);
      await page.mouse.move(0, 0);
      assert.equal(await icon(), "0");
      const table = panel.locator(".glint-bases-table-scroll");
      assert.equal(await table.getAttribute("data-overflow"), "right");
      assert.match(await table.evaluate((area) => getComputedStyle(area).maskImage), /0px, .*100% - (?!0px)/);
      await table.evaluate((area) => { area.scrollLeft = area.scrollWidth; });
      await panel.locator('[data-overflow="left"]').waitFor();
      await table.evaluate((area) => { area.scrollLeft = 0; });
      await panel.locator('[data-overflow="right"]').waitFor();
      await score.focus();
      assert.equal(await icon(), "1");
      const arrow = () => score.locator("path").getAttribute("d");
      const unsorted = await arrow();
      await page.keyboard.press("Enter");
      assert.equal(await panel.locator("th[aria-sort=ascending]").count(), 1);
      const ascending = await arrow();
      assert.notEqual(ascending, unsorted);
      assert.deepEqual(await items(panel), ["item-2", "item-1", "item-3", "item-4", "item-10"]);
      await page.keyboard.press("Space");
      assert.equal(await panel.locator("th[aria-sort=descending]").count(), 1);
      assert.ok(![unsorted, ascending].includes(await arrow()));
      assert.deepEqual(await items(panel), ["item-1", "item-2", "item-3", "item-10", "item-4"]);
      await page.keyboard.press("Enter");
      assert.equal(await arrow(), unsorted);
      assert.deepEqual(await items(panel), original);
      assert.deepEqual(await panel.locator(".bases-table-group-header").allTextContents(), groups);
      assert.equal(await panel.locator("tfoot .bases-summary-value").innerText(), "27");
      await page.keyboard.press("Tab");
      assert.notEqual(await score.evaluate((button) => button === document.activeElement), true);
      await score.blur();
      for (const [index, name] of ["table", "list", "cards", "gallery", "board"].entries()) {
        await picker.selectOption(String(index));
        assert.equal(await panel.getAttribute("data-view-type"), name);
        if (index > 0) {
          const sort = base.getByRole("combobox", { name: "Sort results" });
          const before = await items(panel);
          await sort.selectOption({ label: "Score ↓" });
          assert.notDeepEqual(await items(panel), before);
          if (name === "cards") {
            await sort.selectOption({ label: "date ↑" });
            assert.deepEqual(await items(panel), ["item-11", "item-2", "item-3", "item-4", "item-1", "item-10"]);
            await sort.selectOption({ label: "file name ↑" });
            assert.deepEqual(await items(panel), ["item-1", "item-2", "item-3", "item-4", "item-10", "item-11"]);
          }
          await sort.selectOption({ label: "Original order" });
          assert.deepEqual(await items(panel), before);
        }
        if (size === "desktop" && name === "cards") {
          const preview = page.locator(".popover.active-popover");
          await panel.locator(".bases-card").first().hover();
          await page.waitForTimeout(500);
          assert.equal(await preview.count(), 0, "plain hover keeps the card readable");
          await page.keyboard.down("Control");
          await preview.waitFor();
          await page.keyboard.up("Control");
          await page.mouse.move(0, 0);
          await preview.waitFor({ state: "detached" });
          await page.keyboard.down("Control");
          await panel.locator(".bases-card").nth(1).hover();
          await preview.waitFor();
          await page.keyboard.up("Control");
          await page.mouse.move(0, 0);
          await preview.waitFor({ state: "detached" });
        }
        await base.screenshot({ path: join(output, `${size}-${theme}-${name}.png`) });
        if (name === "board") {
          assert.equal(await panel.locator(".bases-board-card-label", { hasText: "file name" }).count(), 0);
          assert(await panel.locator(".bases-board-card-label", { hasText: "Score" }).count());
        }
        if (size === "mobile" && ["table", "board"].includes(name)) {
          const area = name === "table" ? ".glint-bases-table-scroll" : ".bases-board-wrapper";
          assert(await localScroll(panel.locator(area)), `${name} should scroll locally`);
          assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
        }
      }
      await picker.focus();
      await page.keyboard.press("ArrowUp");
      assert.equal(await panel.getAttribute("data-view-type"), "gallery");
      await page.goto(baseUrl, { waitUntil: "networkidle" });
      const [all, named, inline] = await page.locator(".glint-bases").all();
      assert.equal(await named.locator(".glint-bases-name").innerText(), "Board");
      assert.equal(await inline.locator(".glint-bases-name").innerText(), "Inline catalog");
      assert.equal(await named.locator("[data-base-picker]").count(), 0);
      const inlineOrder = await items(inline);
      const namedOrder = await items(named);
      await all.locator("[data-base-picker]").selectOption("1");
      await all.getByRole("combobox", { name: "Sort results" }).selectOption({ label: "Score ↓" });
      assert.deepEqual(await items(inline), inlineOrder);
      assert.equal(await named.locator(active).getAttribute("data-view-type"), "board");
      assert.deepEqual(await items(named), namedOrder);
      const listOrder = await items(all.locator(active));
      await named.getByRole("combobox", { name: "Sort results" }).selectOption({ label: "Score ↓" });
      assert.notDeepEqual(await items(named), namedOrder);
      assert.deepEqual(await items(all.locator(active)), listOrder);
      assert.deepEqual(await items(inline), inlineOrder);
      await page.evaluate(() => { window.basesSpaSentinel = true; });
      await all.locator(active).getByRole("link", { name: "Item 1", exact: true }).first().click();
      await page.waitForURL("**/item-1");
      await page.getByRole("heading", { name: "Item 1", exact: true }).first().waitFor();
      assert(await page.evaluate(() => window.basesSpaSentinel));
      await page.goBack();
      await page.locator("[data-base-column]").first().press("Enter");
      assert.equal(await page.locator("th[aria-sort=ascending]").count(), 1);
      await page.close();
      console.log(`${size} ${theme} passed`);
    }
  }
} finally {
  await browser.close();
}
