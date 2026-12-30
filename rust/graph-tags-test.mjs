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
const work = await mkdtemp(join(tmpdir(), "glint-graph-tags-"));
let browser;

// Stands in for D3 and PixiJS: records the graph data, then stops before drawing.
function recordGraphs() {
  Object.defineProperty(HTMLScriptElement.prototype, "integrity", { set() {} });
  window.graphs = [];
  const chain = new Proxy(function () {}, { get: () => chain, apply: () => chain });
  let nodes;
  window.d3 = new Proxy({}, {
    get: (_, name) => (value) => {
      if (name === "forceSimulation") nodes = value;
      if (name === "forceLink") {
        window.graphs.push({
          labels: nodes.map((node) => node.text).sort(),
          links: value.map(({ source, target }) => `${source.text} > ${target.text}`).sort(),
        });
        throw new Error("Graph recorded");
      }
      return chain;
    },
  });
  window.PIXI = {
    Application: class {
      canvas = document.createElement("canvas");
      ticker = { stop() {} };
      stage = { addChild() {} };
      async init() {}
    },
    Container: class {},
    Ticker: { system: { stop() {} } },
  };
}

async function check(label) {
  const server = spawn(glint, ["build", "--no-og", "-o", "public", "--serve", "--port", "0", "--wsPort", "0"], { cwd: work });
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
  try {
    let log = "";
    server.stderr.on("data", (chunk) => { log += chunk; });
    const origin = await new Promise((resolveOrigin, reject) => {
      const timeout = setTimeout(() => reject(new Error(log || "Glint did not start")), 30_000);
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
    const page = await context.newPage();
    page.setDefaultTimeout(10_000);
    const errors = [];
    page.on("pageerror", (error) => errors.push(error.message));
    await page.addInitScript(recordGraphs);
    await page.route("**/*", (route) => {
      const url = new URL(route.request().url());
      if (url.origin === new URL(origin).origin) return route.continue();
      return url.hostname === "cdn.jsdelivr.net" && url.pathname.endsWith(".js")
        ? route.fulfill({ contentType: "text/javascript", headers: { "access-control-allow-origin": "*" }, body: "" })
        : route.abort();
    });
    const graph = async (count) => {
      await page.waitForFunction((expected) => window.graphs.length >= expected, count);
      return page.evaluate((index) => window.graphs[index], count - 1);
    };

    await page.goto(`${origin}/trip`);
    await graph(1);
    const overLeftSidebar = () => page.evaluate(() => {
      const hit = document.elementFromPoint(40, 150);
      return hit?.closest(".global-graph-outer.active") ? "graph" :
        hit?.closest(".sidebar.left") ? "sidebar" : "other";
    });
    assert.equal(await overLeftSidebar(), "sidebar");
    await page.locator(".global-graph-icon").first().click();
    assert.deepEqual(await graph(2), {
      labels: ["#travel", "#travel/food", "Home", "Snacks", "Trip"],
      links: ["Snacks > #travel/food", "Trip > #travel"],
    }, `${label}: each tag appears once and the tag index is left out`);

    assert.equal(await overLeftSidebar(), "graph", `${label}: overlay covers the left sidebar`);
    await page.mouse.click(40, 150);
    await page.locator(".global-graph-outer.active").waitFor({state: "hidden"});
    assert.equal(await overLeftSidebar(), "sidebar");

    await page.goto(`${origin}/tags/travel/`);
    assert.deepEqual(await graph(1), { labels: ["#travel", "Trip"], links: ["Trip > #travel"] },
      `${label}: a parent tag page shows its notes`);

    await page.goto(`${origin}/tags/`);
    assert.deepEqual(await graph(1), { labels: [], links: [] }, `${label}: the tag index has no node`);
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
  pageTitle: Graph fixture
  baseUrl: example.com
  enableSPA: true
plugins:
  graph: true
  content-page: true
  tag-page: true
  article-title: true
layout:
  byPageType:
    tag:
      exclude: []
`,
    "content/index.md": "---\ntitle: Home\n---\nWelcome. See [[tags/index|all tags]].",
    "content/trip.md": "---\ntitle: Trip\ntags: [travel]\n---\nPlan",
    "content/snacks.md": "---\ntitle: Snacks\ntags: [travel/food]\n---\nList",
  };
  for (const [path, text] of Object.entries(files)) {
    await mkdir(dirname(join(work, path)), { recursive: true });
    await writeFile(join(work, path), text);
  }
  browser = await chromium.launch();
  await check("packed script");
  await writeFile(join(work, "glint.config.yaml"),
    files["glint.config.yaml"].replace("  enableSPA: true", "  enableSPA: true\n  theme: {name: default, fontOrigin: local}"));
  await check("default theme");
  const copied = spawnSync(glint, ["component", "eject", "graph", "--script"], { cwd: work, encoding: "utf8" });
  assert.equal(copied.status, 0, copied.stderr);
  await check("component source");
  console.log("The graph shows each tag once and leaves out the tag index");
} finally {
  if (browser) await browser.close();
  await rm(work, { recursive: true, force: true });
}
