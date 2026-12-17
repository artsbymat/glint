#!/usr/bin/env node
// Stage 1 visual regression capture for Quartz (original) and quartz-rs.
// Usage:
//   node rust/visual-regression.mjs --profile docs --js-dir <original-build> \
//     --rs-dir <rust-build> --out <ignored-output-dir> [--pages a,b] [--repeat-pages a,b]
// Captures one browser worker serially: desktop/mobile x light/dark for every
// non-redirect HTML page common to both builds. Artifacts stay in --out.

import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..');

function parseArgs(argv) {
  const args = {
    profile: 'docs',
    pages: '',
    repeatPages: '',
    viewports: 'desktop,mobile',
    themes: 'light,dark',
    out: '',
    jsDir: '',
    rsDir: '',
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    const next = () => {
      i += 1;
      if (i >= argv.length) throw new Error(`Missing value for ${arg}`);
      return argv[i];
    };
    if (arg === '--profile') args.profile = next();
    else if (arg === '--js-dir') args.jsDir = next();
    else if (arg === '--rs-dir') args.rsDir = next();
    else if (arg === '--out') args.out = next();
    else if (arg === '--pages') args.pages = next();
    else if (arg === '--repeat-pages') args.repeatPages = next();
    else if (arg === '--viewports') args.viewports = next();
    else if (arg === '--themes') args.themes = next();
    else if (arg === '--help' || arg === '-h') {
      console.log('Usage: node rust/visual-regression.mjs --profile <name> --js-dir <dir> --rs-dir <dir> --out <dir>');
      process.exit(0);
    } else {
      throw new Error(`Unknown argument: ${arg}`);
    }
  }
  if (!args.jsDir || !args.rsDir || !args.out) {
    throw new Error('--js-dir, --rs-dir and --out are required');
  }
  return args;
}

const loadPlaywright = () => import("playwright");
const findBrowserExecutable = () => process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE;

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.htm': 'text/html; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.mjs': 'application/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.map': 'application/json; charset=utf-8',
  '.xml': 'application/xml; charset=utf-8',
  '.txt': 'text/plain; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.webp': 'image/webp',
  '.gif': 'image/gif',
  '.ico': 'image/x-icon',
  '.woff': 'font/woff',
  '.woff2': 'font/woff2',
  '.ttf': 'font/ttf',
  '.otf': 'font/otf',
  '.wasm': 'application/wasm',
};

function startStaticServer(directory) {
  const rootDir = path.resolve(directory);
  const server = http.createServer((req, res) => {
    let pathname;
    try {
      pathname = decodeURIComponent(new URL(req.url, 'http://127.0.0.1').pathname);
    } catch {
      res.writeHead(400, { 'content-type': 'text/plain' });
      res.end('Bad request');
      return;
    }
    const candidates = pathname.endsWith('/')
      ? [path.join(pathname, 'index.html')]
      : [pathname, `${pathname}.html`, path.join(pathname, 'index.html')];
    for (const candidate of candidates) {
      const file = path.resolve(rootDir, `.${candidate}`);
      if (file !== rootDir && !file.startsWith(`${rootDir}${path.sep}`)) continue;
      if (!fs.existsSync(file) || !fs.statSync(file).isFile()) continue;
      const stat = fs.statSync(file);
      res.writeHead(200, {
        'content-type': MIME[path.extname(file).toLowerCase()] || 'application/octet-stream',
        'content-length': stat.size,
        'cache-control': 'no-store',
      });
      if (req.method === 'HEAD') res.end();
      else fs.createReadStream(file).pipe(res);
      return;
    }
    res.writeHead(404, { 'content-type': 'text/plain; charset=utf-8' });
    res.end('Not found');
  });
  return new Promise((resolve, reject) => {
    server.on('error', reject);
    server.listen(0, '127.0.0.1', () => resolve({ server, port: server.address().port }));
  });
}

function walkHtml(directory, prefix = '') {
  const entries = [];
  for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
    const rel = prefix ? `${prefix}/${entry.name}` : entry.name;
    if (entry.isDirectory()) entries.push(...walkHtml(path.join(directory, entry.name), rel));
    else if (entry.isFile() && entry.name.endsWith('.html')) entries.push(rel);
  }
  return entries;
}

function isRedirectHtml(html) {
  if (/http-equiv\s*=\s*["']?refresh/i.test(html)) return true;
  if (/location\.replace\s*\(/.test(html)) return true;
  if (!/<body[\s>]/i.test(html)) return true;
  return false;
}

function discoverPages(directory) {
  const realPages = [];
  const redirects = [];
  for (const rel of walkHtml(directory).sort()) {
    const html = fs.readFileSync(path.join(directory, rel), 'utf8');
    if (rel !== '404.html' && isRedirectHtml(html)) redirects.push(rel);
    else realPages.push(rel);
  }
  return { realPages, redirects };
}

function pageUrl(rel) {
  if (rel === 'index.html') return '/';
  if (rel.endsWith('/index.html')) return `/${rel.slice(0, -'index.html'.length)}`;
  return `/${rel.replace(/\.html$/, '')}`;
}

const VIEWPORTS = {
  desktop: { width: 1440, height: 900, isMobile: false, hasTouch: false },
  mobile: { width: 390, height: 844, isMobile: true, hasTouch: true },
};

const DEFAULT_REPEAT_PAGES = [
  'index.html',
  'features/latex.html',
  'features/syntax-highlighting.html',
  'features/bases.html',
  'features/canvas.html',
  'canvas.canvas.html',
  'base.base.html',
  'tags/component.html',
  'plugins/encryptedpages-demo.html',
  '404.html',
];

const VISUAL_ASSETS_DIR = path.join(repoRoot, 'rust', '.parity', 'visual-assets');
const ASSET_MIME = {
  '.css': 'text/css; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.woff2': 'font/woff2',
  '.woff': 'font/woff',
  '.ttf': 'font/ttf',
};

function localVisualAsset(pathname) {
  if (!pathname.startsWith('/__visual_assets/')) return null;
  const rel = pathname.slice('/__visual_assets/'.length);
  const file = path.resolve(VISUAL_ASSETS_DIR, rel);
  if (!file.startsWith(`${path.resolve(VISUAL_ASSETS_DIR)}${path.sep}`)) return null;
  if (!fs.existsSync(file) || !fs.statSync(file).isFile()) return null;
  return file;
}

// External CDN resources are fulfilled from pinned local copies so original
// Quartz and quartz-rs render with identical fonts/math/graph assets offline.
function mapExternalAsset(url) {
  const host = url.hostname;
  const pathname = url.pathname;
  if (pathname.startsWith('/__visual_assets/')) {
    const local = localVisualAsset(pathname);
    if (local) return local;
  }
  if (host === 'fonts.googleapis.com' && pathname.startsWith('/css2')) {
    return path.join(VISUAL_ASSETS_DIR, 'google-fonts', 'fonts.css');
  }
  if (host === 'cdn.jsdelivr.net' && pathname.startsWith('/npm/katex@0.16.11/dist/')) {
    const rest = pathname.slice('/npm/katex@0.16.11/dist/'.length);
    if (rest === 'katex.min.css') return path.join(VISUAL_ASSETS_DIR, 'katex-0.16.11', 'katex.min.css');
    if (rest === 'contrib/copy-tex.min.js') {
      return path.join(VISUAL_ASSETS_DIR, 'katex-0.16.11', 'copy-tex.min.js');
    }
    if (rest.startsWith('fonts/')) {
      const file = path.join(VISUAL_ASSETS_DIR, 'katex-0.16.11', 'fonts', path.basename(rest));
      if (fs.existsSync(file)) return file;
    }
  }
  if (host === 'cdn.jsdelivr.net' && pathname === '/npm/d3@7.9.2/dist/d3.min.js') {
    return path.join(VISUAL_ASSETS_DIR, 'd3-7.9.2.min.js');
  }
  if (host === 'cdn.jsdelivr.net' && pathname === '/npm/pixi.js@8.23.0/dist/pixi.min.js') {
    return path.join(VISUAL_ASSETS_DIR, 'pixi-8.23.0.min.js');
  }
  return null;
}

function isBlockedAnalytics(url) {
  return url.hostname === 'plausible.io' || url.hostname.endsWith('.plausible.io');
}

// The Canvas link-node demo embeds https://jsoncanvas.org/spec/1.0/ in an iframe.
// External document content is out of scope for visual parity; replace it with a
// deterministic local empty document so both sides render the same blank frame.
function isBlockedExternalDocument(url) {
  return url.hostname === 'jsoncanvas.org' || url.hostname.endsWith('.jsoncanvas.org');
}

const BLOCKED_IFRAME_HTML =
  '<!doctype html><html><head><meta charset="utf-8"><style>html,body{margin:0;padding:0;background:transparent}</style></head><body></body></html>';

function fulfillFile(route, file) {
  const contentType = ASSET_MIME[path.extname(file).toLowerCase()] || 'application/octet-stream';
  return route.fulfill({
    status: 200,
    contentType,
    headers: {
      'access-control-allow-origin': '*',
      'cross-origin-resource-policy': 'cross-origin',
      'cache-control': 'no-store',
    },
    body: fs.readFileSync(file),
  });
}

const ANIMATION_CSS =
  '*,*::before,*::after{animation:none!important;transition:none!important;scroll-behavior:auto!important;caret-color:transparent!important}';

const FIXED_NOW = 1797120000000;

function initScript({ fixedNow }) {
  const RealDate = Date;
  class FixedDate extends RealDate {
    constructor(...args) {
      if (args.length === 0) super(fixedNow);
      else super(...args);
    }
    static now() {
      return fixedNow;
    }
  }
  FixedDate.parse = RealDate.parse;
  FixedDate.UTC = RealDate.UTC;
  window.Date = FixedDate;
  let seed = 0x12345678;
  Math.random = () => {
    seed |= 0;
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };

  let d3;
  Object.defineProperty(window, 'd3', {
    configurable: true,
    set(value) { d3 = value; },
    get() {
      if (d3?.forceSimulation) {
        const { forceSimulation } = d3;
        d3.forceSimulation = (nodes) => {
          // Use D3's deterministic starting positions and skip wall-clock ticks.
          for (const node of nodes) {
            node.x = NaN;
            node.y = NaN;
          }
          const simulation = forceSimulation(nodes).stop();
          simulation.restart = () => {
            simulation.tick(300);
            window.__visualGraphTicks = 300;
            return simulation;
          };
          return simulation;
        };
        Object.defineProperty(window, 'd3', { configurable: true, writable: true, value: d3 });
      }
      return d3;
    },
  });
}

function rgbFromCss(value) {
  const match = /rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:[,\s/]+([\d.]+))?\s*\)/i.exec(value || '');
  if (!match) return null;
  const alpha = match[4] === undefined ? 1 : Number(match[4]);
  if (alpha === 0) return null;
  return [Math.round(Number(match[1])), Math.round(Number(match[2])), Math.round(Number(match[3]))];
}

async function settlePage(page) {
  await page.evaluate(() => document.fonts.ready.then(() => true));
  // Mermaid diagrams render asynchronously after the nav/render event and
  // otherwise shift the whole article during the first full-page screenshot.
  await page
    .waitForFunction(
      () => {
        const diagrams = [...document.querySelectorAll('.mermaid')];
        return diagrams.every(
          (node) =>
            node.querySelector('svg') ||
            node.children.length > 0 ||
            !node.textContent.trim(),
        );
      },
      null,
      { timeout: 8000 },
    )
    .catch(() => {});
  await page.evaluate(async () => {
    window.scrollTo(0, 0);
    for (const img of document.images) {
      if (img.loading === 'lazy') img.loading = 'eager';
    }
    await Promise.all(
      [...document.images].map((img) => {
        if (img.complete) return img.decode ? img.decode().catch(() => {}) : Promise.resolve();
        return new Promise((resolve) => {
          img.addEventListener('load', resolve, { once: true });
          img.addEventListener('error', resolve, { once: true });
        });
      }),
    );
    window.scrollTo(0, 0);
    const signature = () =>
      `${document.documentElement.scrollWidth}x${document.documentElement.scrollHeight}:${document.querySelectorAll('*').length}`;
    let last = signature();
    let stable = 0;
    const deadline = performance.now() + 2500;
    while (performance.now() < deadline && stable < 3) {
      await new Promise((resolve) => requestAnimationFrame(resolve));
      const current = signature();
      if (current === last) stable += 1;
      else {
        last = current;
        stable = 0;
      }
    }
    window.scrollTo(0, 0);
  });
}

async function measurePage(page) {
  return page.evaluate(() => {
    const doc = document.documentElement;
    const bodyStyle = document.body ? getComputedStyle(document.body) : null;
    const htmlStyle = getComputedStyle(doc);
    const components = [];
    const add = (type, element, index) => {
      if (!element) return;
      const rect = element.getBoundingClientRect();
      const style = getComputedStyle(element);
      if (rect.width <= 0 || rect.height <= 0) return;
      if (style.display === 'none' || style.visibility === 'hidden' || Number(style.opacity) === 0) return;
      components.push({
        type,
        key: `${type}#${index}`,
        x: Math.round((rect.left + window.scrollX) * 100) / 100,
        y: Math.round((rect.top + window.scrollY) * 100) / 100,
        width: Math.round(rect.width * 100) / 100,
        height: Math.round(rect.height * 100) / 100,
        tag: element.tagName,
        className: String(element.className || '').slice(0, 160),
      });
    };

    const pluginCounts = new Map();
    for (const element of document.querySelectorAll('[data-quartz-plugin]')) {
      const plugin = element.getAttribute('data-quartz-plugin') || 'unknown';
      const index = (pluginCounts.get(plugin) || 0) + 1;
      pluginCounts.set(plugin, index);
      add(`plugin:${plugin}`, element, index);
    }
    [...document.querySelectorAll('.katex-display')].forEach((el, index) => add('katex-display', el, index + 1));
    [...document.querySelectorAll('.katex')]
      .filter((el) => !el.closest('.katex-display'))
      .forEach((el, index) => add('katex-inline', el, index + 1));
    [...document.querySelectorAll('figure')]
      .filter((figure) => figure.querySelector('pre[data-language]'))
      .forEach((el, index) => add('shiki', el, index + 1));
    [...document.querySelectorAll('pre')]
      .filter((pre) => !pre.closest('figure'))
      .forEach((el, index) => add('code-plain', el.closest('.el-pre') || el, index + 1));
    [...document.querySelectorAll('.bases-page')].forEach((el, index) => add('bases', el, index + 1));
    [...document.querySelectorAll('.canvas-container')].forEach((el, index) => add('canvas', el, index + 1));
    add('sidebar-left', document.querySelector('aside.sidebar.left'), 1);
    add('sidebar-right', document.querySelector('aside.sidebar.right'), 1);
    add('footer', document.querySelector('footer'), 1);
    add('page-header', document.querySelector('.page-header'), 1);

    return {
      title: document.title,
      scrollWidth: doc.scrollWidth,
      scrollHeight: doc.scrollHeight,
      bodyBg: bodyStyle?.backgroundColor || '',
      htmlBg: htmlStyle.backgroundColor || '',
      bodyClass: document.body?.className || '',
      savedTheme: doc.getAttribute('saved-theme') || '',
      components,
      graphTicks: window.__visualGraphTicks ?? null,
    };
  });
}

async function capturePage({ page, baseUrl, rel, side, profile, outDir, viewportName, theme, run }) {
  const url = `${baseUrl}${pageUrl(rel)}`;
  const consoleErrors = [];
  const pageErrors = [];
  const failedLocalRequests = [];
  const badLocalRequests = [];
  const externalRequests = [];
  const externalFailures = [];
  const blockedExternalDocuments = [];

  const onConsole = (message) => {
    if (message.type() === 'error') consoleErrors.push(message.text().slice(0, 400));
  };
  const onPageError = (error) => pageErrors.push(String(error?.message || error).slice(0, 400));
  const onRequest = (request) => {
    try {
      const parsed = new URL(request.url());
      if (isBlockedExternalDocument(parsed) && !blockedExternalDocuments.includes(parsed.hostname)) {
        blockedExternalDocuments.push(parsed.hostname);
      }
    } catch {
      // Ignore non-URL requests.
    }
  };
  const onRequestFailed = (request) => {
    try {
      const parsed = new URL(request.url());
      const failure = request.failure()?.errorText || 'failed';
      if (parsed.hostname === '127.0.0.1' || parsed.hostname === 'localhost') {
        failedLocalRequests.push({ path: parsed.pathname, error: failure });
      } else {
        externalRequests.push(parsed.hostname);
        externalFailures.push({
          host: parsed.hostname,
          path: parsed.pathname,
          error: failure,
          resourceType: request.resourceType(),
        });
      }
    } catch {
      // Ignore non-URL requests such as data: or blob:.
    }
  };
  const onResponse = (response) => {
    try {
      const parsed = new URL(response.url());
      if ((parsed.hostname === '127.0.0.1' || parsed.hostname === 'localhost') && response.status() >= 400) {
        badLocalRequests.push({ path: parsed.pathname, status: response.status() });
      }
    } catch {
      // Ignore non-HTTP responses.
    }
  };

  page.on('console', onConsole);
  page.on('pageerror', onPageError);
  page.on('request', onRequest);
  page.on('requestfailed', onRequestFailed);
  page.on('response', onResponse);

  let response = null;
  let navigationError = null;
  try {
    response = await page.goto(url, { waitUntil: 'load', timeout: 45000 });
    await page
      .waitForFunction(
        (expected) => document.body && document.body.classList.contains(`theme-${expected}`),
        theme,
        { timeout: 5000 },
      )
      .catch(() => {});
    await page.addStyleTag({ content: ANIMATION_CSS });
    await settlePage(page);
  } catch (error) {
    navigationError = String(error?.message || error).slice(0, 500);
  }

  let documentMeta = {
    title: '',
    scrollWidth: 0,
    scrollHeight: 0,
    bodyBg: '',
    htmlBg: '',
    bodyClass: '',
    savedTheme: '',
    components: [],
  };
  try {
    documentMeta = await measurePage(page);
  } catch {
    // Keep the empty metadata; capture still records the failed scenario.
  }

  const screenshotRel = path.posix.join(
    run === 'repeat' ? 'repeat' : 'screenshots',
    side,
    viewportName,
    theme,
    rel.replace(/\.html$/, '.png'),
  );
  const screenshotAbs = path.join(outDir, screenshotRel);
  fs.mkdirSync(path.dirname(screenshotAbs), { recursive: true });
  let width = 0;
  let height = 0;
  let screenshotError = null;
  let layoutRetries = 0;
  if (!navigationError) {
    for (let attempt = 0; attempt < 3; attempt += 1) {
      try {
        const buffer = await page.screenshot({
          path: screenshotAbs,
          fullPage: true,
          animations: 'disabled',
          caret: 'hide',
        });
        if (buffer.length >= 24) {
          width = buffer.readUInt32BE(16);
          height = buffer.readUInt32BE(20);
        }
        screenshotError = null;
      } catch (error) {
        screenshotError = String(error?.message || error).slice(0, 500);
        break;
      }
      const after = await page
        .evaluate(() => ({
          scrollWidth: document.documentElement.scrollWidth,
          scrollHeight: document.documentElement.scrollHeight,
        }))
        .catch(() => null);
      if (
        !after ||
        (after.scrollWidth === documentMeta.scrollWidth && after.scrollHeight === documentMeta.scrollHeight)
      ) {
        break;
      }
      layoutRetries += 1;
      if (attempt === 2) break;
      await settlePage(page).catch(() => {});
      try {
        documentMeta = await measurePage(page);
      } catch {
        // Keep previous metadata if re-measure fails.
      }
    }
  }

  page.off('console', onConsole);
  page.off('pageerror', onPageError);
  page.off('request', onRequest);
  page.off('requestfailed', onRequestFailed);
  page.off('response', onResponse);

  const bodyBg = rgbFromCss(documentMeta.bodyBg) || rgbFromCss(documentMeta.htmlBg) || [255, 255, 255];
  return {
    profile,
    side,
    run,
    page: rel,
    url: pageUrl(rel),
    viewport: viewportName,
    theme,
    status: response ? response.status() : null,
    title: documentMeta.title,
    screenshot: screenshotRel,
    width,
    height,
    bodyBg,
    bodyBgCss: documentMeta.bodyBg,
    htmlBgCss: documentMeta.htmlBg,
    bodyClass: documentMeta.bodyClass,
    savedTheme: documentMeta.savedTheme,
    scrollWidth: documentMeta.scrollWidth,
    scrollHeight: documentMeta.scrollHeight,
    components: documentMeta.components,
    graphTicks: documentMeta.graphTicks,
    consoleErrors,
    pageErrors,
    failedLocalRequests,
    badLocalRequests,
    externalRequests: [...new Set(externalRequests)],
    externalFailures,
    blockedExternalDocuments,
    navigationError,
    screenshotError,
    layoutRetries,
  };
}

async function main() {
  const args = parseArgs(process.argv.slice(2));
  const outDir = path.resolve(args.out);
  fs.mkdirSync(outDir, { recursive: true });

  const quartzDir = path.resolve(args.jsDir);
  const rustDir = path.resolve(args.rsDir);
  const quartzPages = discoverPages(quartzDir);
  const rustPages = discoverPages(rustDir);
  const rustReal = new Set(rustPages.realPages);
  const quartzReal = new Set(quartzPages.realPages);
  let commonPages = quartzPages.realPages.filter((rel) => rustReal.has(rel));
  const onlyQuartz = quartzPages.realPages.filter((rel) => !rustReal.has(rel));
  const onlyRust = rustPages.realPages.filter((rel) => !quartzReal.has(rel));

  if (args.pages) {
    const wanted = new Set(args.pages.split(',').map((item) => item.trim()).filter(Boolean));
    commonPages = commonPages.filter((rel) => wanted.has(rel) || wanted.has(rel.replace(/\.html$/, '')));
  }
  const repeatPages = (args.repeatPages
    ? args.repeatPages.split(',')
    : DEFAULT_REPEAT_PAGES
  )
    .map((item) => item.trim())
    .filter(Boolean)
    .map((item) => (item.endsWith('.html') ? item : `${item}.html`))
    .filter((rel) => commonPages.includes(rel));

  const viewportNames = args.viewports.split(',').map((item) => item.trim()).filter((item) => VIEWPORTS[item]);
  const themes = args.themes.split(',').map((item) => item.trim()).filter((item) => item === 'light' || item === 'dark');

  const { chromium } = await loadPlaywright();
  const executablePath = findBrowserExecutable();
  const browser = await chromium.launch({
    headless: true,
    executablePath,
    args: [
      '--no-sandbox',
      '--disable-dev-shm-usage',
      '--disable-background-networking',
      '--disable-default-apps',
      '--disable-sync',
      '--disable-features=Translate,BackForwardCache,AcceptCHFrame,MediaRouter,OptimizationHints',
    ],
  });
  const browserVersion = browser.version();
  console.log(
    `[visual] profile=${args.profile} pages=${commonPages.length} onlyQuartz=${onlyQuartz.length} onlyRust=${onlyRust.length} ` +
      `scenarios/page=${viewportNames.length * themes.length} repeatPages=${repeatPages.length} browser=${browserVersion}`,
  );

  const records = [];
  const sideDirs = [
    { side: 'quartz', dir: quartzDir },
    { side: 'rust', dir: rustDir },
  ];

  for (const { side, dir } of sideDirs) {
    const { server, port } = await startStaticServer(dir);
    const baseUrl = `http://127.0.0.1:${port}`;
    try {
      for (const run of ['primary', 'repeat']) {
        const runPages = run === 'primary' ? commonPages : repeatPages;
        if (runPages.length === 0) continue;
        for (const viewportName of viewportNames) {
          const viewportSpec = VIEWPORTS[viewportName];
          for (const theme of themes) {
            const context = await browser.newContext({
              viewport: { width: viewportSpec.width, height: viewportSpec.height },
              isMobile: viewportSpec.isMobile,
              hasTouch: viewportSpec.hasTouch,
              deviceScaleFactor: 1,
              colorScheme: theme,
              locale: 'en-US',
              timezoneId: 'UTC',
              reducedMotion: 'reduce',
            });
            await context.addInitScript(initScript, { fixedNow: FIXED_NOW });
            await context.route('**/*', async (route) => {
              let parsed;
              try {
                parsed = new URL(route.request().url());
              } catch {
                // data:/blob: requests are local to the document.
                return route.continue();
              }
              if (parsed.hostname === '127.0.0.1' || parsed.hostname === 'localhost') {
                const local = localVisualAsset(parsed.pathname);
                if (local) return fulfillFile(route, local);
                return route.continue();
              }
              const mapped = mapExternalAsset(parsed);
              if (mapped && fs.existsSync(mapped)) return fulfillFile(route, mapped);
              if (isBlockedAnalytics(parsed)) {
                return route.fulfill({ status: 200, contentType: 'application/javascript', body: '' });
              }
              if (isBlockedExternalDocument(parsed)) {
                const isDocument = route.request().resourceType() === 'document';
                return route.fulfill({
                  status: 200,
                  contentType: isDocument ? 'text/html; charset=utf-8' : 'application/octet-stream',
                  headers: {
                    'access-control-allow-origin': '*',
                    'cache-control': 'no-store',
                  },
                  body: isDocument ? BLOCKED_IFRAME_HTML : '',
                });
              }
              return route.abort();
            });
            const page = await context.newPage();
            page.setDefaultTimeout(45000);
            const started = Date.now();
            for (const rel of runPages) {
              const record = await capturePage({
                page,
                baseUrl,
                rel,
                side,
                profile: args.profile,
                outDir,
                viewportName,
                theme,
                run,
              });
              records.push(record);
            }
            console.log(
              `[visual] ${side} ${run} ${viewportName}/${theme}: ${runPages.length} pages in ${((Date.now() - started) / 1000).toFixed(1)}s`,
            );
            await page.close();
            await context.close();
          }
        }
      }
    } finally {
      await new Promise((resolve) => server.close(resolve));
    }
  }

  await browser.close();

  const payload = {
    meta: {
      profile: args.profile,
      quartzDir,
      rustDir,
      pages: commonPages,
      onlyQuartz,
      onlyRust,
      quartzRedirects: quartzPages.redirects,
      rustRedirects: rustPages.redirects,
      viewports: viewportNames,
      themes,
      repeatPages,
      browserVersion,
      playwright: '1.66.0',
      fixedNow: FIXED_NOW,
      graphCapture: 'D3 default initial positions and 300 synchronous force ticks',
      visualAssetsDir: path.relative(repoRoot, VISUAL_ASSETS_DIR),
      externalRouting: {
        fonts: 'fonts.googleapis.com/css2 -> local font stylesheet and TTF files',
        katex: 'cdn.jsdelivr.net/npm/katex@0.16.11 -> local CSS/fonts/copy-tex',
        d3: 'cdn.jsdelivr.net/npm/d3@7.9.2 -> local d3 7.9.0',
        pixi: 'cdn.jsdelivr.net/npm/pixi.js@8.23.0 -> local pixi-8.23.0.min.js',
        analytics: 'plausible.io -> empty 200 script (blocked)',
        canvasIframe: 'jsoncanvas.org -> local empty HTML document placeholder (external content blocked)',
        otherExternal: 'aborted and reported as externalFailures',
      },
      generatedAt: new Date().toISOString(),
    },
    records,
  };
  fs.writeFileSync(path.join(outDir, 'capture.json'), `${JSON.stringify(payload, null, 2)}\n`);
  console.log(`[visual] wrote ${records.length} records to ${path.join(outDir, 'capture.json')}`);
}

export { loadPlaywright, findBrowserExecutable, startStaticServer, discoverPages };

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main().catch((error) => {
  console.error(error);
  process.exit(1);
});
