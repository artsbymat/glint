// Pass the compiled Glint executable. Covers the packed script and the editable component source.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { chromium } from "playwright";

assert(process.argv[2], "Expected the path to the Glint executable");
const glint = resolve(process.argv[2]);
const work = await mkdtemp(join(tmpdir(), "glint-explorer-"));
const args = ["build", "--no-og", "-o", "public"];
let browser;

async function serve() {
  const server = spawn(glint, [...args, "--serve", "--port", "0", "--wsPort", "0"], { cwd: work });
  let log = "";
  server.stderr.on("data", (chunk) => { log += chunk; });
  const origin = await new Promise((resolveOrigin, reject) => {
    const timeout = setTimeout(() => reject(new Error(log || "Glint did not start")), 30_000);
    server.once("error", reject);
    server.once("exit", (code) => reject(new Error(`Glint exited with status ${code}\n${log}`)));
    server.stdout.on("data", (chunk) => {
      log += chunk;
      const address = log.match(/listening at (http:\/\/[^\s]+)/)?.[1];
      if (address) {
        clearTimeout(timeout);
        resolveOrigin(address.replace(/\/$/, ""));
      }
    });
  });
  return { server, origin };
}

async function check(label) {
  const { server, origin } = await serve();
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
  try {
    const page = await context.newPage();
    page.setDefaultTimeout(10_000);
    const errors = [];
    page.on("pageerror", (error) => errors.push(error.message));
    await page.route("**/*", (route) =>
      new URL(route.request().url()).origin === new URL(origin).origin ? route.continue() : route.abort(),
    );
    await page.addInitScript(() => {
      window.treeSorts = 0;
      const sort = Array.prototype.sort;
      Array.prototype.sort = function (...rest) {
        if (this[0]?.slugSegments) window.treeSorts++;
        return sort.apply(this, rest);
      };
    });
    const list = page.locator(".explorer-ul").first();
    const folder = (path) => list.locator(`.folder-container[data-folderpath="${path}"]`);
    const toggle = (path) => folder(path).locator(".folder-icon").click();
    const files = () => list.locator(".nav-file-title").evaluateAll((links) =>
      links.map((link) => link.getAttribute("href")).sort());
    const visit = async (slug) => {
      await page.evaluate((url) => window.spaNavigate(new URL(url, location.href)), `/${slug}`);
      await page.waitForFunction((expected) => document.body.dataset.slug === expected, slug);
      await folder("area/index").waitFor();
    };

    await page.goto(origin);
    await folder("area/index").waitFor();
    const top = await files();
    assert.ok(!top.some((href) => href.includes("area/")), `${label}: closed folders stay empty: ${top}`);
    assert.equal(await folder("area/nested/index").count(), 0);
    const sorts = await page.evaluate(() => window.treeSorts);
    assert.ok(sorts > 0, `${label}: the first render sorts the tree`);

    await toggle("area/index");
    await list.getByRole("link", { name: "First note" }).waitFor();
    await list.locator('[data-path$=".canvas"] .explorer-page-type', { hasText: "Canvas" }).waitFor();
    await toggle("area/nested/index");
    await list.getByRole("link", { name: "Deep note" }).waitFor();
    const opened = await files();
    assert.equal(new Set(opened).size, opened.length, `${label}: each note is listed once`);

    await toggle("area/index");
    await toggle("area/index");
    assert.deepEqual(await files(), opened, `${label}: reopening a folder does not list its notes again`);

    await list.getByRole("link", { name: "Deep note" }).click();
    await page.waitForFunction(() => document.body.dataset.slug === "area/nested/deep");
    await list.locator("a.is-active", { hasText: "Deep note" }).waitFor();
    assert.deepEqual(await files(), opened, `${label}: open folders survive navigation`);

    await toggle("area/index");
    await visit("index");
    assert.equal(await list.getByRole("link", { name: "First note", includeHidden: true }).count(), 0);
    await visit("area/nested/deep");
    await list.locator("a.is-active", { hasText: "Deep note" }).waitFor();
    await visit("area/nested/index");
    await folder("area/nested/index").locator('.folder-button[aria-current="page"]').waitFor();
    assert.equal(await page.evaluate(() => window.treeSorts), sorts, `${label}: navigation reuses the tree`);

    await page.evaluate(async () => {
      const index = await fetchData;
      index["area/unlocked"] = { ...index["area/first"], slug: "area/unlocked", title: "Unlocked note", filePath: "area/unlocked.md" };
      document.dispatchEvent(new CustomEvent("content-index-updated", { detail: { slugs: ["area/unlocked"] } }));
      document.dispatchEvent(new CustomEvent("render"));
    });
    await list.getByRole("link", { name: "Unlocked note", includeHidden: true }).waitFor({ state: "attached" });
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
  pageTitle: Explorer fixture
  enableSPA: true
  theme: { name: default }
plugins:
  explorer: true
  content-page: true
  folder-page: true
  canvas-page: true
  article-title: true
`,
    "content/index.md": "Home",
    "content/area/first.md": "---\ntitle: First note\n---\nFirst",
    "content/area/board.canvas": '{"nodes":[],"edges":[]}',
    "content/area/nested/deep.md": "---\ntitle: Deep note\n---\nDeep",
  };
  for (const [path, text] of Object.entries(files)) {
    await mkdir(dirname(join(work, path)), { recursive: true });
    await writeFile(join(work, path), text);
  }
  browser = await chromium.launch();
  await check("packed script");
  const copied = spawnSync(glint, ["component", "eject", "explorer", "--script"], { cwd: work, encoding: "utf8" });
  assert.equal(copied.status, 0, copied.stderr);
  await check("component source");
  console.log("Explorer folders open on demand and navigation reuses the tree");
} finally {
  if (browser) await browser.close();
  await rm(work, { recursive: true, force: true });
}
