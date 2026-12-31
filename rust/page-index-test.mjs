// Pass the compiled Glint executable. Covers the packed scripts and the editable component sources.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { chromium } from "playwright";

assert(process.argv[2], "Expected the path to the Glint executable");
const glint = resolve(process.argv[2]);
const work = await mkdtemp(join(tmpdir(), "glint-page-index-"));
let browser;

async function check(label) {
  const server = spawn(glint, ["build", "--no-og", "-o", "public", "--serve", "--port", "0", "--wsPort", "0", "--baseDir", "garden"], { cwd: work });
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
  try {
    let log = "";
    server.stderr.on("data", (chunk) => { log += chunk; });
    const origin = await new Promise((resolveOrigin, reject) => {
      const timeout = setTimeout(() => reject(new Error(log || "Glint did not start")), 30_000);
      server.once("exit", (code) => reject(new Error(`Glint exited with status ${code}\n${log}`)));
      server.stdout.on("data", (chunk) => {
        log += chunk;
        const address = log.match(/listening at (http:\/\/[^\s]+\/garden)/)?.[1];
        if (address) {
          clearTimeout(timeout);
          resolveOrigin(address);
        }
      });
    });
    const page = await context.newPage();
    page.setDefaultTimeout(10_000);
    const errors = [];
    const indexes = [];
    let blockText = false;
    page.on("pageerror", (error) => errors.push(error.message));
    await page.route("**/*", (route) => {
      const url = new URL(route.request().url());
      if (url.origin !== new URL(origin).origin) return route.abort();
      if (url.pathname.endsWith("Index.json")) indexes.push(url.pathname);
      return blockText && url.pathname.endsWith("/contentIndex.json") ? route.abort() : route.continue();
    });
    const results = async (query) => {
      await page.locator(".search-button").first().click();
      await page.locator(".search-bar").fill("");
      await page.locator(".search-bar").fill(query);
      await page.locator(".result-card").first().waitFor();
      const titles = await page.locator(".result-card .suggestion-title").allTextContents();
      await page.keyboard.press("Escape");
      return titles;
    };

    await page.goto(`${origin}/area/nested/open`);
    await page.locator('.explorer-ul a[href="/garden/area/nested/open"]').waitFor();
    assert.deepEqual(indexes, ["/garden/static/pageIndex.json"], `${label}: opening a page skips note text`);
    const { promise: indexReady, resolve: releaseIndex } = Promise.withResolvers();
    await page.route("**/contentIndex.json", async (route) => {
      await indexReady;
      // Keep the first note large enough to yield before the next note.
      const response = await route.fetch();
      const notes = await response.json();
      Object.values(notes)[0].content += " synthetic".repeat(80000);
      indexes.push(new URL(route.request().url()).pathname);
      await route.fulfill({ response, json: notes });
    }, { times: 1 });
    const progress = page.getByRole("progressbar", { name: "Preparing search" });
    const [titles] = await Promise.all([
      results("needleword"),
      (async () => {
        try {
          await progress.waitFor();
          assert.equal(await progress.getAttribute("value"), null);
          await progress.evaluate((bar) => {
            window.searchProgressValues = [];
            new MutationObserver(() => window.searchProgressValues.push(bar.value))
              .observe(bar, { attributeFilter: ["value"] });
          });
        } finally {
          releaseIndex();
        }
      })(),
    ]);
    assert.deepEqual(titles, ["Open note"], `${label}: search finds note text`);
    const values = await page.evaluate(() => window.searchProgressValues);
    assert.ok(values.some(value => value > 0 && value < 1), `${label}: indexing advances the progress bar`);
    assert.equal(values.at(-1), 1, `${label}: indexing completes the progress bar`);
    assert.equal(await page.locator(".results-container progress").count(), 0);
    for (const query of ["needlew", "NEEDLE", "cafe", "réad", "part", "two-part", "生", "last"]) {
      assert.deepEqual(await results(query), ["Open note"], `${label}: ${query} finds note text`);
    }
    assert.notDeepEqual(await results("eedleword"), ["Open note"], `${label}: search matches word starts`);
    assert.deepEqual(await results("#garden"), ["Open note"], `${label}: search finds tags`);
    assert.equal(indexes.filter((path) => path.endsWith("/contentIndex.json")).length, 1);

    await page.keyboard.press("/");
    await page.locator(".search-container.active").waitFor();
    await page.locator(".search-bar").fill("");
    await page.keyboard.type("a/b");
    assert.equal(await page.locator(".search-bar").inputValue(), "a/b", `${label}: slash opens search and stays typeable`);
    await page.keyboard.press("Escape");

    await page.goto(`${origin}/area/nested/locked`);
    await page.locator(".encrypted-page-input").fill("synthetic-pass");
    await page.locator(".encrypted-page-submit").click();
    await page.getByText("Sealed text").first().waitFor();
    await page.locator('.explorer-ul a[href="/garden/area/nested/locked"]').waitFor({ state: "attached" });
    assert.ok(indexes.includes("/garden/static/encryptedContentIndex.json"), `${label}: ${indexes}`);
    assert.deepEqual(await results("Locked note"), ["Locked note"], `${label}: unlocked notes join search`);

    blockText = true;
    await page.goto(origin);
    await page.locator(".explorer-ul .folder-container").first().waitFor();
    assert.deepEqual(await results("Open note"), ["Open note"], `${label}: titles stay searchable without note text`);
    assert.deepEqual(errors, []);

    await page.route("**/contentIndex.json", (route) => route.fulfill({ json: null }), { times: 1 });
    await page.goto(origin);
    await page.locator(".explorer-ul .folder-container").first().waitFor();
    await page.locator(".search-button").first().click();
    await page.locator(".search-bar").fill("needleword");
    await page.getByRole("status").filter({ hasText: "Could not prepare search" }).waitFor();
    assert.equal(await page.locator(".results-container progress").count(), 0);
    assert.deepEqual(errors, []);
  } finally {
    await context.close();
    if (server.exitCode === null && server.signalCode === null) {
      const exited = once(server, "close");
      server.kill();
      await exited;
    }
  }
}

try {
  const files = {
    "glint.config.yaml": `configuration:
  pageTitle: Index fixture
  baseUrl: example.com/garden
  enableSPA: true
plugins:
  explorer: true
  search: true
  content-page: true
  article-title: true
  encrypted-pages: { enabled: true, iterations: 1000, unlistWhenEncrypted: true }
`,
    "content/index.md": "---\ntitle: Home\n---\nWelcome",
    "content/area/nested/open.md": "---\ntitle: Open note\ntags: [garden]\n---\nneedleword Café ready two-part 静的生成 lastword",
    "content/area/nested/locked.md": "---\ntitle: Locked note\npassword: synthetic-pass\n---\nSealed text",
  };
  for (const [path, text] of Object.entries(files)) {
    await mkdir(dirname(join(work, path)), { recursive: true });
    await writeFile(join(work, path), text);
  }
  browser = await chromium.launch();
  await check("packed scripts");
  for (const component of ["search", "encrypted-pages"]) {
    const copied = spawnSync(glint, ["component", "eject", component, "--script"], { cwd: work, encoding: "utf8" });
    assert.equal(copied.status, 0, copied.stderr);
  }
  await check("component sources");
  console.log("Pages load the slim index, and search loads note text on first use");
} finally {
  if (browser) await browser.close();
  await rm(work, { recursive: true, force: true });
}
