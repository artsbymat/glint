// Pass the compiled Glint executable. The fixture is copied before testing live edits.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { copyFile, cp, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";

assert(process.argv[2], "Expected the path to the Glint executable");
const glint = resolve(process.argv[2]);
const fixture = fileURLToPath(new URL("../fixtures/multilingual/", import.meta.url));
const work = await mkdtemp(join(tmpdir(), "glint-multilingual-"));
let server;
let browser;

try {
  await cp(fixture, work, { recursive: true });
  const args = ["build", "--no-og", "--strict-links", "-o", "public"];
  const translation = join(work, "content/en/manual/setup.md");
  const duplicate = join(work, "content/en/duplicate.md");
  await copyFile(translation, duplicate);

  const failed = spawnSync(glint, args, { cwd: work, encoding: "utf8" });
  assert.notEqual(failed.status, 0);
  assert.match(failed.stderr, /duplicate translationKey "installation" for en/);
  assert.match(failed.stderr, /en\/duplicate\.md/);
  assert.match(failed.stderr, /en\/manual\/setup\.md/);
  await rm(duplicate);

  server = spawn(glint, [...args, "--serve", "--port", "0", "--wsPort", "0", "--baseDir", "garden"], { cwd: work });
  let log = "";
  server.stderr.on("data", (chunk) => { log += chunk; });
  const origin = await new Promise((resolveOrigin, reject) => {
    const timeout = setTimeout(() => reject(new Error(log || "Glint did not start")), 15_000);
    server.once("error", reject);
    server.once("exit", (code) => {
      clearTimeout(timeout);
      reject(new Error(`Glint exited with status ${code}\n${log}`));
    });
    server.stdout.on("data", (chunk) => {
      log += chunk;
      const address = log.match(/listening at (http:\/\/[^\s]+\/garden)/)?.[1];
      if (address) {
        clearTimeout(timeout);
        resolveOrigin(address);
      }
    });
  });
  browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
  page.setDefaultTimeout(10_000);
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.route("**/*", (route) =>
    new URL(route.request().url()).origin === new URL(origin).origin ? route.continue() : route.abort(),
  );

  async function checkLanguage(lang, searchTitle, ownTopic, otherTopic) {
    assert.equal(await page.locator("html").getAttribute("lang"), lang);
    const explorer = page.locator(".explorer-content").first();
    const ownLink = explorer.getByRole("link", { name: ownTopic, exact: true });
    if (lang === "en-US") {
      const folder = explorer.locator('.folder-container[data-folderpath="en/guide/index"]');
      await folder.waitFor();
      assert.equal(await ownLink.count(), 0);
      await folder.locator(".folder-icon").click();
    }
    await ownLink.waitFor();
    assert.equal(await explorer.getByRole("link", { name: otherTopic, exact: true, includeHidden: true }).count(), 0);
    await page.locator(".search-button").first().click();
    await page.locator(".search-bar").fill("fixtureneedle");
    await page.locator(".result-card").first().waitFor();
    assert.deepEqual(await page.locator(".result-card .suggestion-title").allTextContents(), [searchTitle]);
    await page.keyboard.press("Escape");
  }

  await page.goto(`${origin}/guide/install`);
  await checkLanguage("id-ID", "Default installation", "Default topic", "English topic");
  const switcher = page.locator(".language-switcher");
  assert.equal(await switcher.locator("option:checked").textContent(), "ID");
  await switcher.selectOption({ label: "EN" });
  await page.waitForURL("**/en/manual/setup");
  await checkLanguage("en-US", "English setup", "English topic", "Default topic");
  assert.equal(await page.locator("head link[rel=canonical]").getAttribute("href"), "https://example.com/garden/en/manual/setup");
  assert.deepEqual(await page.locator("head link[rel=alternate][hreflang]").evaluateAll(
    (links) => Object.fromEntries(links.map((link) => [link.hreflang, link.href])),
  ), {
    "en-US": "https://example.com/garden/en/manual/setup",
    "id-ID": "https://example.com/garden/guide/install",
  });
  assert.equal(await page.locator("article a[data-slug='guide/topic']").count(), 1);
  assert.ok(await page.locator("article .transclude").getByText("English transclusion body.").count());

  const tags = await page.request.get(`${origin}/en/tags/setup`);
  assert.equal(tags.status(), 200);
  const tagHtml = await tags.text();
  assert.match(tagHtml, /English setup/);
  assert.doesNotMatch(tagHtml, /Default installation/);

  // A normal internal link across languages must also change the scoped indexes.
  await page.locator("article").getByRole("link", { name: "Default topic" }).click();
  await page.waitForURL("**/guide/topic");
  await checkLanguage("id-ID", "Default installation", "Default topic", "English topic");
  assert.equal(await switcher.count(), 0);
  // Use a narrow touch viewport and exercise both directions.
  const mobile = await browser.newPage({
    viewport: { width: 320, height: 640 }, isMobile: true, hasTouch: true,
  });
  await mobile.route("**/*", (route) =>
    new URL(route.request().url()).origin === new URL(origin).origin ? route.continue() : route.abort(),
  );
  await mobile.goto(`${origin}/guide/install`);
  const mobileSwitcher = mobile.getByRole("combobox", { name: "Language" });
  for (const [current, next, target] of [
    ["ID", "EN", "**/en/manual/setup"],
    ["EN", "ID", "**/guide/install"],
  ]) {
    assert.equal(await mobileSwitcher.locator("option:checked").textContent(), current);
    const box = await mobileSwitcher.boundingBox();
    assert.ok(box && box.x >= 0 && box.x + box.width <= 320 && box.height >= 44, JSON.stringify(box));
    assert.ok(await mobile.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    await mobileSwitcher.selectOption({ label: next });
    await mobile.waitForURL(target);
  }
  await mobile.close();

  await page.goto(`${origin}/guide/install`);
  await rm(translation);

  const deadline = Date.now() + 15_000;
  while ((await page.request.get(`${origin}/en/manual/setup`)).status() !== 404) {
    assert.ok(Date.now() < deadline, "Deleted translation was not removed from the preview");
    await new Promise((done) => setTimeout(done, 200));
  }
  const rebuiltPage = await page.request.get(`${origin}/guide/install`);
  assert.equal(rebuiltPage.status(), 200);
  const rebuiltHtml = await rebuiltPage.text();
  assert.doesNotMatch(rebuiltHtml, /class="language-switcher"/);
  assert.doesNotMatch(rebuiltHtml, /rel="alternate" hreflang=/);
  assert.deepEqual(errors, []);
  console.log("Multilingual search, Explorer, links, metadata, and live rebuilding passed");
} finally {
  if (browser) await browser.close();
  if (server && server.exitCode === null && server.signalCode === null) {
    const exited = once(server, "close");
    server.kill();
    await exited;
  }
  await rm(work, { recursive: true, force: true });
}
