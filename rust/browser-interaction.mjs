#!/usr/bin/env node
// Stage 2 browser interaction parity harness for Quartz (original) and quartz-rs.
//
// Usage:
//   node rust/browser-interaction.mjs --profile docs \
//     --js-dir <original-build> --rs-dir <rust-build> --out <ignored-output-dir> \
//     [--scenarios a,b] [--sides js,rs]
//   node rust/browser-interaction.mjs --merge <run-dir> [<run-dir> ...] --out <dir>
//
// Every scenario runs in its own browser context, serially, once against the
// original Quartz build and once against quartz-rs. Each run records behavior
// contracts (what the plugin must do), normalized observations (what it did),
// console/page errors, failed local requests and blocked external requests.
// Reports keep artifacts under --out (gitignored rust/.parity).
//
// Playwright is a development-only tool; the Rust runtime stays Node-free.

import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..');
const VIEWPORTS = {
  desktop: { width: 1440, height: 900, isMobile: false, hasTouch: false },
  mobile: { width: 390, height: 844, isMobile: true, hasTouch: true },
};
const FIXED_NOW = 1797120000000;
const VISUAL_ASSETS_DIR = path.join(repoRoot, 'rust', '.parity', 'visual-assets');
const PROFILE_CONTENT = {
  // Both profiles build the same public docs content; only configuration order
  // differs. The harness never reads content sources itself.
};

function parseArgs(argv) {
  const args = {
    profile: 'docs',
    scenarios: '',
    sides: 'js,rs',
    jsDir: '',
    rsDir: '',
    out: '',
    merges: [],
    headless: true,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    const next = () => {
      i += 1;
      if (i >= argv.length) throw new Error(`Missing value for ${arg}`);
      return argv[i];
    };
    if (arg === '--profile') args.profile = next();
    else if (arg === '--scenarios') args.scenarios = next();
    else if (arg === '--sides') args.sides = next();
    else if (arg === '--js-dir') args.jsDir = next();
    else if (arg === '--rs-dir') args.rsDir = next();
    else if (arg === '--out') args.out = next();
    else if (arg === '--merge') args.merges.push(next());
    else if (arg === '--headed') args.headless = false;
    else if (!arg.startsWith('--')) args.merges.push(arg);
    else if (arg === '--help' || arg === '-h') {
      console.log(
        'Usage: node rust/browser-interaction.mjs --profile <name> --js-dir <dir> --rs-dir <dir> --out <dir>',
      );
      console.log('       node rust/browser-interaction.mjs --merge <run-dir>... --out <dir>');
      process.exit(0);
    } else throw new Error(`Unknown argument: ${arg}`);
  }
  if (!args.out) throw new Error('--out is required');
  if (args.merges.length === 0 && (!args.jsDir || !args.rsDir)) {
    throw new Error('--js-dir and --rs-dir are required unless --merge is used');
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
const ASSET_MIME = {
  '.css': 'text/css; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.woff2': 'font/woff2',
  '.woff': 'font/woff',
  '.ttf': 'font/ttf',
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

function localVisualAsset(pathname) {
  if (!pathname.startsWith('/__visual_assets/')) return null;
  const rel = pathname.slice('/__visual_assets/'.length);
  const file = path.resolve(VISUAL_ASSETS_DIR, rel);
  if (!file.startsWith(`${path.resolve(VISUAL_ASSETS_DIR)}${path.sep}`)) return null;
  if (!fs.existsSync(file) || !fs.statSync(file).isFile()) return null;
  return file;
}

// Pinned external assets are served from local copies so both builds render with
// identical fonts, math and graph libraries while staying offline.
function mapExternalAsset(url) {
  const host = url.hostname;
  const pathname = url.pathname;
  const local = localVisualAsset(pathname);
  if (local) return local;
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

// The Canvas link-node demo embeds https://jsoncanvas.org/spec/1.0/. External
// document content is out of scope; a deterministic empty document is served so
// both builds get the same blank frame and no network access.
function isBlockedExternalDocument(url) {
  return url.hostname === 'jsoncanvas.org' || url.hostname.endsWith('.jsoncanvas.org');
}

const BLOCKED_IFRAME_HTML =
  '<!doctype html><html><head><meta charset="utf-8"><style>html,body{margin:0;padding:0;background:transparent}</style></head><body></body></html>';

const ANIMATION_CSS =
  '*,*::before,*::after{animation:none!important;transition:none!important;scroll-behavior:auto!important;caret-color:transparent!important}';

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
  // Shared, page-side text normalizer so observations ignore whitespace noise.
  window.__norm = (value, limit = 120) =>
    String(value ?? '')
      .replace(/\s+/g, ' ')
      .trim()
      .slice(0, limit);
}

// ---------------------------------------------------------------------------
// PNG ink measurement
//
// Graph and Canvas draw into a WebGL canvas whose pixels cannot be read with
// getImageData without a WebGL readback. Screenshotting the element and
// measuring how many pixels differ from the dominant background color proves
// the drawing happened without comparing volatile shader output.

function decodePng(buffer) {
  if (buffer.readUInt32BE(0) !== 0x89504e47) throw new Error('not a PNG');
  let pos = 8;
  let width = 0;
  let height = 0;
  let bitDepth = 8;
  let colorType = 6;
  const idat = [];
  while (pos < buffer.length) {
    const length = buffer.readUInt32BE(pos);
    const type = buffer.toString('ascii', pos + 4, pos + 8);
    const data = buffer.subarray(pos + 8, pos + 8 + length);
    if (type === 'IHDR') {
      width = data.readUInt32BE(0);
      height = data.readUInt32BE(4);
      bitDepth = data[8];
      colorType = data[9];
      if (data[12] !== 0) throw new Error('interlaced PNG unsupported');
    } else if (type === 'IDAT') idat.push(data);
    else if (type === 'IEND') break;
    pos += 12 + length;
  }
  if (bitDepth !== 8) throw new Error(`unsupported bit depth ${bitDepth}`);
  const channels = colorType === 6 ? 4 : colorType === 2 ? 3 : 1;
  const bpp = channels;
  const stride = width * bpp;
  const raw = zlib.inflateSync(Buffer.concat(idat));
  const out = Buffer.alloc(height * stride);
  let previous = Buffer.alloc(stride);
  let offset = 0;
  for (let y = 0; y < height; y += 1) {
    const filter = raw[offset];
    offset += 1;
    const line = raw.subarray(offset, offset + stride);
    offset += stride;
    const current = Buffer.alloc(stride);
    for (let x = 0; x < stride; x += 1) {
      const a = x >= bpp ? current[x - bpp] : 0;
      const b = previous[x];
      const c = x >= bpp ? previous[x - bpp] : 0;
      let value;
      switch (filter) {
        case 0:
          value = line[x];
          break;
        case 1:
          value = line[x] + a;
          break;
        case 2:
          value = line[x] + b;
          break;
        case 3:
          value = line[x] + ((a + b) >> 1);
          break;
        case 4: {
          const p = a + b - c;
          const pa = Math.abs(p - a);
          const pb = Math.abs(p - b);
          const pc = Math.abs(p - c);
          value = line[x] + (pa <= pb && pa <= pc ? a : pb <= pc ? b : c);
          break;
        }
        default:
          throw new Error(`bad filter ${filter}`);
      }
      current[x] = value & 0xff;
    }
    current.copy(out, y * stride);
    previous = current;
  }
  return { width, height, channels, pixels: out };
}

function inkRatio(buffer, threshold = 24) {
  const { width, height, channels, pixels } = decodePng(buffer);
  const histogram = new Map();
  for (let i = 0; i < pixels.length; i += channels) {
    const key = ((pixels[i] >> 3) << 10) | ((pixels[i + 1] >> 3) << 5) | (pixels[i + 2] >> 3);
    histogram.set(key, (histogram.get(key) || 0) + 1);
  }
  let background = 0;
  let best = -1;
  for (const [key, count] of histogram) {
    if (count > best) {
      best = count;
      background = key;
    }
  }
  const bg = [(background >> 10) & 31, (background >> 5) & 31, background & 31];
  let ink = 0;
  for (let i = 0; i < pixels.length; i += channels) {
    const distance =
      Math.abs((pixels[i] >> 3) - bg[0]) +
      Math.abs((pixels[i + 1] >> 3) - bg[1]) +
      Math.abs((pixels[i + 2] >> 3) - bg[2]);
    if (distance > threshold / 8) ink += 1;
  }
  return Math.round((ink / (width * height)) * 10000) / 10000;
}

// ---------------------------------------------------------------------------
// Browser plumbing

function routeContext(context, baseOrigin) {
  const record = {
    blockedExternal: [],
    externalRequests: [],
    badLocalResponses: [],
    failedLocalRequests: [],
    analyticsBlocked: 0,
  };
  context.route('**/*', async (route) => {
    let parsed;
    try {
      parsed = new URL(route.request().url());
    } catch {
      return route.continue();
    }
    if (parsed.origin === baseOrigin) {
      const local = mapExternalAsset(parsed);
      if (local) return route.fulfill({ status: 200, contentType: ASSET_MIME[path.extname(local).toLowerCase()] || 'application/octet-stream', headers: { 'access-control-allow-origin': '*', 'cache-control': 'no-store' }, body: fs.readFileSync(local) });
      return route.continue();
    }
    if (isBlockedAnalytics(parsed)) {
      record.analyticsBlocked += 1;
      return route.fulfill({ status: 204, body: '', contentType: 'application/javascript' });
    }
    const asset = mapExternalAsset(parsed);
    if (asset) return route.fulfill({ status: 200, contentType: ASSET_MIME[path.extname(asset).toLowerCase()] || 'application/octet-stream', headers: { 'access-control-allow-origin': '*', 'cache-control': 'no-store' }, body: fs.readFileSync(asset) });
    if (isBlockedExternalDocument(parsed)) {
      if (!record.blockedExternal.includes(parsed.hostname)) record.blockedExternal.push(parsed.hostname);
      return route.fulfill({ status: 200, contentType: 'text/html', body: BLOCKED_IFRAME_HTML });
    }
    if (!record.externalRequests.includes(parsed.hostname)) record.externalRequests.push(parsed.hostname);
    return route.abort();
  });
  return record;
}

function attachPageRecorders(page, requests, origin) {
  const record = { consoleErrors: [], pageErrors: [], unhandledRejections: [] };
  page.on('console', (message) => {
    if (message.type() === 'error') record.consoleErrors.push(message.text().slice(0, 400));
  });
  page.on('pageerror', (error) => record.pageErrors.push(String(error?.message || error).slice(0, 400)));
  page.on('response', (response) => {
    const status = response.status();
    try {
      const url = new URL(response.url());
      if (url.origin === origin) {
        if (status >= 400) requests.badLocalResponses.push(`${status} ${url.pathname}`);
      }
    } catch {
      // ignore
    }
  });
  page.on('requestfailed', (request) => {
    try {
      const url = new URL(request.url());
      if (url.origin === origin) {
        requests.failedLocalRequests.push(`${request.failure()?.errorText || 'failed'} ${url.pathname}`);
      }
    } catch {
      // ignore
    }
  });
  return record;
}

async function settle(page, extra = 0) {
  await page.evaluate(() => document.fonts.ready.then(() => true));
  await page.evaluate(async () => {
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
    let last = `${document.querySelectorAll('*').length}`;
    let stable = 0;
    const deadline = performance.now() + 1500;
    while (performance.now() < deadline && stable < 3) {
      await new Promise((resolve) => requestAnimationFrame(resolve));
      const current = `${document.querySelectorAll('*').length}`;
      if (current === last) stable += 1;
      else {
        last = current;
        stable = 0;
      }
    }
  });
  if (extra) await page.waitForTimeout(extra);
}

function round(value, digits = 2) {
  const factor = 10 ** digits;
  return Math.round(value * factor) / factor;
}

function parseTransform(value) {
  const match = /translate\(\s*(-?[\d.]+)px,\s*(-?[\d.]+)px\)\s*scale\(\s*(-?[\d.]+)\)/.exec(value || '');
  if (!match) return null;
  return { x: round(Number(match[1])), y: round(Number(match[2])), scale: round(Number(match[3]), 3) };
}

const viewportInfo = (name) => VIEWPORTS[name];

// ---------------------------------------------------------------------------
// Scenarios
//
// Each scenario returns normalized observations and records contracts with
// `check`. Observations are compared between builds; contracts state what each
// build must do regardless of the other. Steps double as repro instructions.

const SCENARIOS = [
  {
    id: 'spa-navigation',
    title: 'SPA navigation, route announcer and history',
    priority: 'P1',
    viewport: 'desktop',
    theme: 'light',
    steps: [
      'Open / and set window.__marker',
      'Click the first internal article link',
      'Wait for the route announcer to announce the new title',
      'Go back, then forward',
    ],
    async run(s) {
      await s.open('/');
      await s.page.evaluate(() => {
        window.__spaMarker = 'alive';
      });
      const link = s.page.locator('article a.internal[href]:not([href^="#"])').first();
      if ((await link.count()) === 0) return s.missing('article internal link');
      await link.click();
      await s.page.waitForTimeout(1200);
      const forward = await s.facts(() => ({
        path: location.pathname,
        title: document.title,
        heading: document.querySelector('h1')?.textContent.trim() ?? '',
        marker: window.__spaMarker ?? null,
        announcer: document.querySelector('route-announcer')?.textContent.trim() ?? '',
      }));
      s.observe('forward', forward);
      s.check('internal click updates the URL', forward.path !== '/', forward.path);
      s.check('no full page reload (window state survives)', forward.marker === 'alive', forward.marker);
      s.check('title and heading update', forward.heading.length > 0, forward.heading);
      s.check('route announcer announces the page', forward.announcer.length > 0, forward.announcer);
      await s.shot('after-forward');

      await s.page.goBack();
      await s.page.waitForTimeout(1200);
      const back = await s.facts(() => ({
        path: location.pathname,
        title: document.title,
        heading: document.querySelector('h1')?.textContent.trim() ?? '',
        marker: window.__spaMarker ?? null,
      }));
      s.observe('back', back);
      s.check('Back returns to /', back.path === '/', back.path);
      s.check('Back keeps the SPA session', back.marker === 'alive', back.marker);

      await s.page.goForward();
      await s.page.waitForTimeout(1200);
      const again = await s.facts(() => ({ path: location.pathname, marker: window.__spaMarker ?? null }));
      s.observe('forward-again', again);
      s.check('Forward replays the navigation', again.path === forward.path, again.path);
    },
  },

  {
    id: 'search-open-close',
    title: 'Search opens with Ctrl+K, closes with Escape',
    priority: 'P1',
    viewport: 'desktop',
    theme: 'light',
    steps: ['Open /', 'Press Control+K', 'Press Escape', 'Click the search button'],
    async run(s) {
      await s.open('/');
      await s.page.keyboard.press('Control+k');
      await s.page.waitForTimeout(400);
      const open = await s.facts(() => ({
        active: document.querySelector('.search-container')?.classList.contains('active') ?? false,
        expanded: document.querySelector('.search-button')?.getAttribute('aria-expanded') ?? null,
        focus: document.activeElement?.className ?? '',
      }));
      s.observe('opened', open);
      s.check('Ctrl+K activates the search container', open.active, String(open.active));
      s.check('search button reports aria-expanded=true', open.expanded === 'true', String(open.expanded));
      s.check('keyboard focus moves to the search input', open.focus.includes('search-bar'), open.focus);

      await s.page.keyboard.press('Escape');
      await s.page.waitForTimeout(400);
      const closed = await s.facts(() => ({
        active: document.querySelector('.search-container')?.classList.contains('active') ?? false,
        expanded: document.querySelector('.search-button')?.getAttribute('aria-expanded') ?? null,
      }));
      s.observe('closed', closed);
      s.check('Escape closes the search container', !closed.active, String(closed.active));
      s.check('search button reports aria-expanded=false', closed.expanded === 'false', String(closed.expanded));

      await s.page.locator('.search-button').click();
      await s.page.waitForTimeout(400);
      const reopened = await s.facts(() => ({ active: document.querySelector('.search-container')?.classList.contains('active') ?? false }));
      s.observe('reopened', reopened);
      s.check('the search button reopens search', reopened.active, String(reopened.active));
    },
  },

  {
    id: 'search-results-keyboard',
    title: 'Search results: filtering, arrow keys and Enter',
    priority: 'P1',
    viewport: 'desktop',
    theme: 'light',
    steps: ['Open /', 'Press Control+K', 'Type "bases"', 'Press ArrowDown twice', 'Press Enter'],
    async run(s) {
      await s.open('/');
      await s.page.keyboard.press('Control+k');
      await s.page.locator('.search-bar').fill('bases');
      await s.page.waitForFunction(
        () => document.querySelectorAll('.search-layout .result-card').length > 0,
        null,
        { timeout: 5000 },
      ).catch(() => {});
      const results = await s.facts(() => ({
        displayClass: document.querySelector('.search-layout')?.className ?? '',
        cards: [...document.querySelectorAll('.search-layout .result-card')].map((card) => ({
          title: card.querySelector('.suggestion-title')?.textContent.trim() ?? card.innerText.trim().split('\n')[0],
          href: card.getAttribute('href'),
        })),
        selected: document.querySelector('.result-card.focus, .result-card.is-selected')?.querySelector('.suggestion-title')?.textContent.trim() ?? null,
      }));
      s.observe('results', results);
      s.check('typing shows a result list', results.cards.length > 0, `${results.cards.length} cards`);
      s.check('the first result is preselected', results.selected !== null, String(results.selected));
      await s.shot('results');

      await s.page.keyboard.press('ArrowDown');
      await s.page.keyboard.press('ArrowDown');
      await s.page.waitForTimeout(350);
      const moved = await s.facts(() => ({
        selected: document.querySelector('.result-card.focus, .result-card.is-selected')?.querySelector('.suggestion-title')?.textContent.trim() ?? null,
      }));
      s.observe('selected-after-arrows', moved);
      s.check('arrow keys move the selection', moved.selected !== null && moved.selected !== results.selected, `${results.selected} -> ${moved.selected}`);

      await s.page.keyboard.press('Enter');
      await s.page.waitForTimeout(1200);
      const navigated = await s.facts(() => ({ path: location.pathname, heading: document.querySelector('h1')?.textContent.trim() ?? '' }));
      s.observe('navigated', navigated);
      s.check('Enter opens the selected result', navigated.path !== '/', navigated.path);

      await s.page.keyboard.press('Control+k');
      await s.page.waitForTimeout(400);
      const reopened = await s.facts(() => ({ active: document.querySelector('.search-container')?.classList.contains('active') ?? false }));
      s.check('search reopens after navigation', reopened.active, String(reopened.active));
    },
  },

  {
    id: 'search-tag-suggestions',
    title: 'Search tag suggestions',
    priority: 'P2',
    viewport: 'desktop',
    theme: 'light',
    steps: ['Open /', 'Press Control+K', 'Type "#plugin"'],
    async run(s) {
      await s.open('/');
      await s.page.keyboard.press('Control+k');
      await s.page.locator('.search-bar').fill('#plugin');
      await s.page.waitForTimeout(700);
      const tags = await s.facts(() => {
        const box = document.querySelector('.tag-suggestions');
        return {
          display: box ? getComputedStyle(box).display : null,
          text: box?.innerText.trim() ?? '',
          items: [...(box?.children ?? [])].map((child) => child.textContent.trim()).filter(Boolean),
        };
      });
      s.observe('suggestions', tags);
      s.check('tag suggestions become visible', tags.display === 'block', String(tags.display));
      s.check('tag suggestions list plugin tags', /#plugin\//.test(tags.text), tags.text.slice(0, 60));
      await s.shot('tag-suggestions');
    },
  },

  {
    id: 'explorer-desktop',
    title: 'Explorer: collapse, folder expand and file navigation',
    priority: 'P1',
    viewport: 'desktop',
    theme: 'light',
    steps: ['Open /', 'Click the Explorer title button', 'Click it again', 'Click a folder chevron', 'Click a file'],
    async run(s) {
      await s.open('/');
      const initial = await s.facts(() => ({
        explorerClass: document.querySelector('div.explorer')?.className ?? '',
        expanded: document.querySelector('.title-button')?.getAttribute('aria-expanded') ?? null,
        contentDisplay: getComputedStyle(document.querySelector('.explorer-content')).display,
        folders: [...document.querySelectorAll('.explorer .folder-container')].map((folder) => ({
          name: window.__norm(folder.querySelector('.folder-title')?.textContent),
          open: folder.parentElement?.querySelector('.folder-outer')?.classList.contains('open') ?? false,
        })),
        firstFiles: [...document.querySelectorAll('.explorer .nav-file-title')].slice(0, 5).map((link) => window.__norm(link.textContent)),
      }));
      s.observe('initial', initial);
      s.check('explorer renders folder and file entries', initial.firstFiles.length > 0, `${initial.firstFiles.length} files`);

      await s.page.locator('.title-button').click();
      await s.page.waitForTimeout(350);
      const collapsed = await s.facts(() => ({
        explorerClass: document.querySelector('div.explorer')?.className ?? '',
        expanded: document.querySelector('.title-button')?.getAttribute('aria-expanded') ?? null,
      }));
      s.observe('collapsed', collapsed);
      s.check('title button collapses the explorer', collapsed.explorerClass.includes('collapsed'), collapsed.explorerClass);
      s.check('title button reports aria-expanded=false', collapsed.expanded === 'false', String(collapsed.expanded));
      await s.shot('collapsed');

      await s.page.locator('.title-button').click();
      await s.page.waitForTimeout(350);
      const expanded = await s.facts(() => ({
        explorerClass: document.querySelector('div.explorer')?.className ?? '',
        expanded: document.querySelector('.title-button')?.getAttribute('aria-expanded') ?? null,
      }));
      s.observe('expanded', expanded);
      s.check('title button expands the explorer again', !expanded.explorerClass.includes('collapsed'), expanded.explorerClass);

      const folder = s.page.locator('.explorer .folder-container .folder-icon').first();
      await folder.click();
      await s.page.waitForTimeout(450);
      const opened = await s.facts(() => {
        const container = document.querySelector('.explorer .folder-container');
        const outer = container?.parentElement?.querySelector('.folder-outer');
        return {
          open: outer?.classList.contains('open') ?? false,
          visibleFiles: outer ? [...outer.querySelectorAll('.nav-file-title')].filter((link) => link.offsetParent !== null).length : 0,
        };
      });
      s.observe('folder-opened', opened);
      s.check('folder chevron opens the folder', opened.open, String(opened.open));
      s.check('opened folder shows its files', opened.visibleFiles > 0, `${opened.visibleFiles} files`);

      const file = s.page.locator('.explorer .nav-file-title:visible').first();
      const href = await file.getAttribute('href');
      await file.click();
      await s.page.waitForTimeout(1200);
      const navigated = await s.facts(() => ({ path: location.pathname, heading: document.querySelector('h1')?.textContent.trim() ?? '' }));
      s.observe('file-navigation', { href, ...navigated });
      s.check('clicking a file navigates to it', href !== null && navigated.path !== '/', navigated.path);
    },
  },

  {
    id: 'explorer-mobile',
    title: 'Mobile explorer overlay',
    priority: 'P1',
    viewport: 'mobile',
    theme: 'light',
    steps: ['Open / on a 390x844 touch viewport', 'Tap the mobile explorer toggle', 'Tap it again'],
    async run(s) {
      await s.open('/');
      const initial = await s.facts(() => ({
        toggleVisible: (() => {
          const toggle = document.querySelector('.explorer-toggle.mobile-explorer');
          return !!toggle && getComputedStyle(toggle).display !== 'none';
        })(),
        explorerClass: document.querySelector('div.explorer')?.className ?? '',
        htmlClass: document.documentElement.className,
      }));
      s.observe('initial', initial);
      s.check('mobile explorer toggle is visible', initial.toggleVisible, String(initial.toggleVisible));
      s.check('explorer starts collapsed on mobile', initial.explorerClass.includes('collapsed'), initial.explorerClass);

      await s.page.locator('.explorer-toggle.mobile-explorer').click();
      await s.page.waitForTimeout(500);
      const opened = await s.facts(() => {
        const content = document.querySelector('.explorer-content');
        const rect = content?.getBoundingClientRect();
        return {
          explorerClass: document.querySelector('div.explorer')?.className ?? '',
          htmlClass: document.documentElement.className,
          contentWidth: rect ? Math.round(rect.width) : 0,
          overlay: rect ? Math.round(rect.height) >= window.innerHeight - 1 : false,
        };
      });
      s.observe('opened', opened);
      s.check('tap opens the explorer', !opened.explorerClass.includes('collapsed'), opened.explorerClass);
      s.check('open explorer locks page scrolling', opened.htmlClass.includes('mobile-no-scroll'), opened.htmlClass);
      s.check('open explorer covers the viewport height', opened.overlay, `${opened.contentWidth}px wide`);
      await s.shot('opened');

      await s.page.locator('.explorer-toggle.mobile-explorer').click();
      await s.page.waitForTimeout(450);
      const closed = await s.facts(() => ({
        explorerClass: document.querySelector('div.explorer')?.className ?? '',
        htmlClass: document.documentElement.className,
      }));
      s.observe('closed', closed);
      s.check('tap closes the explorer', closed.explorerClass.includes('collapsed'), closed.explorerClass);
      s.check('closing restores page scrolling', !closed.htmlClass.includes('mobile-no-scroll'), closed.htmlClass);
    },
  },

  {
    id: 'graph-local',
    title: 'Local graph renders on a page',
    priority: 'P1',
    viewport: 'desktop',
    theme: 'light',
    steps: ['Open /plugins/shortpermalinks', 'Scroll the local graph into view', 'Screenshot the graph element'],
    async run(s) {
      await s.open('/plugins/shortpermalinks');
      await s.require('.graph-container');
      await s.page.locator('.graph-container').scrollIntoViewIfNeeded();
      await s.page.waitForTimeout(1500);
      const graph = await s.facts(() => {
        const container = document.querySelector('.graph-container');
        const canvas = container?.querySelector('canvas');
        return {
          canvases: container?.querySelectorAll('canvas').length ?? 0,
          width: canvas?.width ?? 0,
          height: canvas?.height ?? 0,
          cursor: container ? getComputedStyle(container).cursor : null,
          hint: container?.getAttribute('aria-label') ?? null,
        };
      });
      const ink = await s.shotElement('graph', '.graph-container');
      s.observe('graph', {
        canvases: graph.canvases,
        widthBucket: Math.round(graph.width / 10) * 10,
        heightBucket: Math.round(graph.height / 10) * 10,
        drawn: ink > 0.01,
      });
      s.check('local graph creates a canvas', graph.canvases > 0, `${graph.canvases} canvases`);
      s.check('local graph canvas has a size', graph.width > 0 && graph.height > 0, `${graph.width}x${graph.height}`);
      s.check('local graph draws nodes', ink > 0.01, `ink ${ink}`);
    },
  },

  {
    id: 'graph-global',
    title: 'Global graph opens, draws and closes',
    priority: 'P1',
    viewport: 'desktop',
    theme: 'light',
    steps: ['Open /plugins/shortpermalinks', 'Click the global graph icon', 'Press Escape'],
    async run(s) {
      await s.open('/plugins/shortpermalinks');
      await s.require('.global-graph-icon');
      await s.page.locator('.global-graph-icon').click();
      await s.page.waitForTimeout(1500);
      const before = await s.facts(() => {
        const outer = document.querySelector('.global-graph-outer');
        const canvas = outer?.querySelector('canvas');
        return {
          active: outer?.classList.contains('active') ?? false,
          canvases: outer?.querySelectorAll('canvas').length ?? 0,
          width: canvas?.width ?? 0,
          display: outer ? getComputedStyle(outer).display : null,
          iconLabel: document.querySelector('.global-graph-icon')?.getAttribute('aria-label') ?? null,
        };
      });
      const ink = await s.shotElement('global-graph', '.global-graph-container');
      s.observe('opened', { active: before.active, canvases: before.canvases, widthBucket: Math.round(before.width / 10) * 10, drawn: ink > 0.01 });
      s.check('global graph icon labels itself', (before.iconLabel || '').length > 0, String(before.iconLabel));
      s.check('global graph opens', before.active, String(before.active));
      s.check('global graph renders a canvas', before.canvases > 0 && before.width > 0, `${before.width}px`);
      s.check('global graph draws nodes', ink > 0.01, `ink ${ink}`);

      await s.page.keyboard.press('Escape');
      await s.page.waitForTimeout(400);
      const closed = await s.facts(() => ({ active: document.querySelector('.global-graph-outer')?.classList.contains('active') ?? false }));
      s.observe('closed', closed);
      s.check('Escape closes the global graph', !closed.active, String(closed.active));
    },
  },

  {
    id: 'popover-preview',
    title: 'Popover preview and documented suppression',
    priority: 'P1',
    analysis:
      'Quartz v5.5.0 serializes the heading anchor from packages/github-flavored-markdown as a boolean attribute (data-no-popover=""), but popover.inline.ts only skips links whose dataset value is exactly "true", so the preview still opens. The docs promise data-no-popover="true" for heading anchors. Rust emits the literal string "true" and therefore honours the documented suppression. Upstream bug; keep the Rust difference.',
    viewport: 'desktop',
    theme: 'light',
    steps: ['Open /plugins/shortpermalinks', 'Hover an internal article link', 'Move the pointer away', 'Hover a heading anchor link'],
    async run(s) {
      await s.open('/plugins/shortpermalinks');
      const link = s.page.locator('article a.internal:not([data-no-popover])').first();
      if ((await link.count()) === 0) return s.missing('internal article link');
      await link.hover();
      try {
        await s.page.waitForFunction(() => document.querySelector('.popover.active-popover'), null, { timeout: 6000 });
      } catch {
        // recorded by the contract below
      }
      await s.page.waitForTimeout(500);
      const shown = await s.facts(() => {
        const popover = document.querySelector('.popover.active-popover');
        return {
          active: !!popover,
          id: popover?.id ?? null,
          hints: popover?.querySelectorAll('.popover-hint').length ?? 0,
          text: window.__norm(popover?.querySelector('.popover-inner')?.textContent ?? '', 200),
        };
      });
      s.observe('shown', shown);
      s.check('hover opens an active popover', shown.active, String(shown.active));
      s.check('popover contains page content', shown.hints > 0 && shown.text.length > 0, `${shown.hints} hints`);
      await s.shot('popover');
      await s.dom('popover', '.popover.active-popover');

      await s.page.mouse.move(5, 5);
      await s.page.waitForTimeout(450);
      const hidden = await s.facts(() => ({ active: document.querySelectorAll('.popover.active-popover').length }));
      s.observe('hidden', hidden);
      s.check('leaving the link hides the popover', hidden.active === 0, `${hidden.active} active`);

      const anchor = s.page.locator('article a[data-no-popover]').first();
      if ((await anchor.count()) > 0) {
        const count = () => s.facts(() => document.querySelectorAll('body > .popover').length);
        const before = await count();
        await anchor.hover();
        await s.page.waitForTimeout(700);
        const after = await s.facts(() => ({
          count: document.querySelectorAll('body > .popover').length,
          active: document.querySelectorAll('.popover.active-popover').length,
        }));
        s.observe('suppressed-anchor', { before, after });
        s.check('data-no-popover links suppress previews', after.count === before && after.active === 0, `${after.count} previews`);
      }
    },
  },

  {
    id: 'toc-navigation',
    title: 'Table of contents navigation and collapse',
    priority: 'P1',
    viewport: 'desktop',
    theme: 'light',
    steps: ['Open /plugins/shortpermalinks', 'Click the third TOC entry', 'Click the TOC header'],
    async run(s) {
      await s.open('/plugins/shortpermalinks');
      await s.require('.toc');
      const initial = await s.facts(() => ({
        links: [...document.querySelectorAll('.toc a[data-for]')].map((entry) => ({
          text: window.__norm(entry.textContent, 80),
          href: entry.getAttribute('href'),
        })),
        expanded: document.querySelector('.toc-header')?.getAttribute('aria-expanded') ?? null,
      }));
      s.observe('initial', initial);
      s.check('TOC lists headings', initial.links.length > 0, `${initial.links.length} links`);
      s.check('TOC header reports expanded', initial.expanded === 'true', String(initial.expanded));

      await s.page.locator('.toc a[data-for]').nth(2).click();
      await s.page.waitForTimeout(900);
      const clicked = await s.facts(() => ({
        hash: location.hash,
        scrollY: Math.round(window.scrollY),
        inView: [...document.querySelectorAll('.toc a.in-view')].map((entry) => entry.getAttribute('href')),
      }));
      s.observe('clicked', clicked);
      s.check('TOC entry updates the URL hash', clicked.hash.length > 1, clicked.hash);
      s.check('TOC entry scrolls the page', clicked.scrollY > 0, `${clicked.scrollY}px`);
      await s.shot('toc-clicked');
      await s.dom('toc', '.toc');

      await s.page.locator('.toc-header').click();
      await s.page.waitForTimeout(400);
      const collapsed = await s.facts(() => ({
        expanded: document.querySelector('.toc-header')?.getAttribute('aria-expanded') ?? null,
        collapsedClass: document.querySelector('.toc-content')?.classList.contains('collapsed') ?? false,
      }));
      s.observe('collapsed', collapsed);
      s.check('TOC header collapses the list', collapsed.expanded === 'false' && collapsed.collapsedClass, String(collapsed.expanded));
    },
  },

  {
    id: 'backlinks-navigation',
    title: 'Backlinks render and navigate',
    priority: 'P1',
    viewport: 'desktop',
    theme: 'light',
    steps: ['Open /plugins/shortpermalinks', 'Read the backlinks list', 'Click the first backlink'],
    async run(s) {
      await s.open('/plugins/shortpermalinks');
      await s.require('.backlinks');
      const initial = await s.facts(() => ({
        heading: window.__norm(document.querySelector('.backlinks h3')?.textContent ?? '', 60),
        links: [...document.querySelectorAll('.backlinks a.internal')].map((link) => ({
          text: window.__norm(link.textContent, 60),
          href: link.getAttribute('href'),
        })),
      }));
      s.observe('initial', initial);
      s.check('backlinks section has a heading', initial.heading.length > 0, initial.heading);
      s.check('backlinks list linking pages', initial.links.length > 0, `${initial.links.length} links`);

      await s.page.locator('.backlinks a.internal').first().click();
      await s.page.waitForTimeout(1200);
      const navigated = await s.facts(() => ({ path: location.pathname, heading: document.querySelector('h1')?.textContent.trim() ?? '' }));
      s.observe('navigated', navigated);
      s.check('backlink click navigates', navigated.path !== '/plugins/shortpermalinks', navigated.path);
    },
  },

  {
    id: 'tags-navigation',
    title: 'Tag list and tag page listing',
    priority: 'P1',
    viewport: 'desktop',
    theme: 'light',
    steps: ['Open /features/', 'Click the first tag', 'Inspect the tag page listing'],
    async run(s) {
      await s.open('/features/');
      const list = await s.facts(() => ({
        tags: [...document.querySelectorAll('.tags a')].map((link) => ({
          text: window.__norm(link.textContent, 40),
          href: link.getAttribute('href'),
        })),
      }));
      s.observe('tag-list', { count: list.tags.length, first: list.tags.slice(0, 6) });
      s.check('article shows its tags', list.tags.length > 0, `${list.tags.length} tags`);

      await s.page.locator('.tags a').first().click();
      await s.page.waitForTimeout(1200);
      const page = await s.facts(() => ({
        path: location.pathname,
        title: document.title,
        breadcrumbs: document.querySelectorAll('.breadcrumb-container').length,
        entries: document.querySelectorAll('.page-listing .section-li').length,
        listingLinks: document.querySelectorAll('.page-listing a.internal').length,
      }));
      s.observe('tag-page', page);
      s.check('tag click opens a tag page', page.path.startsWith('/tags/'), page.path);
      s.check('tag page lists tagged pages', page.entries > 0, `${page.entries} entries`);
      s.check('tag page keeps breadcrumbs', page.breadcrumbs > 0, `${page.breadcrumbs} breadcrumbs`);
      await s.shot('tag-page');
    },
  },

  {
    id: 'shortlink-copy',
    title: 'Copy short link button',
    priority: 'P1',
    viewport: 'desktop',
    theme: 'light',
    steps: ['Open /plugins/shortpermalinks', 'Click "Copy short link"', 'Read the clipboard', 'Wait 2.2s'],
    async run(s) {
      await s.open('/plugins/shortpermalinks');
      await s.require('.short-permalink-copy');
      const data = await s.facts(() => ({
        url: document.querySelector('.short-permalink-copy')?.dataset.url ?? null,
        href: document.querySelector('.short-permalink-copy')?.dataset.href ?? null,
        label: window.__norm(document.querySelector('.short-permalink-label')?.textContent ?? '', 40),
      }));
      await s.page.locator('.short-permalink-copy').click();
      await s.page.waitForTimeout(400);
      const copied = await s.facts(async () => {
        const button = document.querySelector('.short-permalink-copy');
        let clipboard = null;
        try {
          clipboard = await navigator.clipboard.readText();
        } catch (error) {
          clipboard = `unavailable: ${String(error).slice(0, 40)}`;
        }
        return {
          label: window.__norm(button?.querySelector('.short-permalink-label')?.textContent ?? '', 40),
          copiedClass: button?.classList.contains('copied') ?? false,
          clipboard,
        };
      });
      s.observe('copied', { data, ...copied });
      s.check('button shows the copied state', copied.label === 'Copied' && copied.copiedClass, `${copied.label}/${copied.copiedClass}`);
      s.check('clipboard holds the short link', copied.clipboard === data.url, String(copied.clipboard).slice(0, 60));
      await s.shot('copied');

      await s.page.waitForTimeout(2200);
      const reset = await s.facts(() => ({
        label: window.__norm(document.querySelector('.short-permalink-label')?.textContent ?? '', 40),
        copiedClass: document.querySelector('.short-permalink-copy')?.classList.contains('copied') ?? false,
      }));
      s.observe('reset', reset);
      s.check('button label resets after two seconds', reset.label === data.label && !reset.copiedClass, `${reset.label}/${reset.copiedClass}`);
    },
  },

  {
    id: 'darkmode-persistence',
    title: 'Dark mode toggles and persists across SPA navigation and reload',
    priority: 'P1',
    viewport: 'desktop',
    theme: 'light',
    steps: ['Open /', 'Click the dark mode button', 'Navigate to another page via a link', 'Reload'],
    async run(s) {
      await s.open('/');
      await s.require('.darkmode');
      const before = await s.facts(() => ({ theme: document.documentElement.getAttribute('saved-theme'), body: document.body.className }));
      await s.page.locator('.darkmode').click();
      await s.page.waitForTimeout(400);
      const after = await s.facts(() => ({
        theme: document.documentElement.getAttribute('saved-theme'),
        stored: localStorage.getItem('theme'),
        body: document.body.className,
      }));
      s.observe('toggled', { before, after });
      s.check('dark mode switches the theme', after.theme === 'dark' && after.stored === 'dark', `${after.theme}/${after.stored}`);
      s.check('body follows the theme', after.body.includes('theme-dark'), after.body);
      await s.shot('dark');

      await s.page.evaluate(() => {
        window.__spaMarker = 'alive';
      });
      await s.page.locator('article a.internal[href]:not([href^="#"])').first().click();
      await s.page.waitForTimeout(1200);
      const navigated = await s.facts(() => ({
        path: location.pathname,
        theme: document.documentElement.getAttribute('saved-theme'),
        marker: window.__spaMarker ?? null,
      }));
      s.observe('after-navigation', navigated);
      s.check('dark mode survives SPA navigation', navigated.theme === 'dark' && navigated.marker === 'alive', `${navigated.theme}/${navigated.marker}`);

      await s.page.reload({ waitUntil: 'load' });
      await settle(s.page, 500);
      const reloaded = await s.facts(() => ({
        theme: document.documentElement.getAttribute('saved-theme'),
        stored: localStorage.getItem('theme'),
      }));
      s.observe('after-reload', reloaded);
      s.check('dark mode survives a reload', reloaded.theme === 'dark' && reloaded.stored === 'dark', `${reloaded.theme}/${reloaded.stored}`);
    },
  },

  {
    id: 'reader-mode',
    title: 'Reader mode hides the sidebars',
    priority: 'P2',
    viewport: 'desktop',
    theme: 'light',
    steps: ['Open /', 'Click the reader mode button', 'Click it again'],
    async run(s) {
      await s.open('/');
      await s.require('.readermode');
      const before = await s.facts(() => ({ mode: document.documentElement.getAttribute('reader-mode') }));
      await s.page.locator('.readermode').click();
      await s.page.mouse.move(720, 500);
      await s.page.waitForTimeout(500);
      const on = await s.facts(() => ({
        mode: document.documentElement.getAttribute('reader-mode'),
        sidebars: [...document.querySelectorAll('aside.sidebar')].map((sidebar) => getComputedStyle(sidebar).opacity),
      }));
      s.observe('on', { before, on });
      s.check('reader mode sets the document attribute', on.mode === 'on', String(on.mode));
      s.check('reader mode dims both sidebars', on.sidebars.length > 0 && on.sidebars.every((value) => Number(value) === 0), on.sidebars.join(','));
      await s.shot('reader-on');

      await s.page.locator('.readermode').click();
      await s.page.mouse.move(720, 500);
      await s.page.waitForTimeout(500);
      const off = await s.facts(() => ({
        mode: document.documentElement.getAttribute('reader-mode'),
        sidebars: [...document.querySelectorAll('aside.sidebar')].map((sidebar) => getComputedStyle(sidebar).opacity),
      }));
      s.observe('off', off);
      s.check('reader mode toggles back off', off.mode === 'off', String(off.mode));
      s.check('sidebars return', off.sidebars.every((value) => Number(value) === 1), off.sidebars.join(','));
    },
  },

  {
    id: 'keyboard-accessibility',
    title: 'Keyboard focus order and accessible names',
    priority: 'P2',
    viewport: 'desktop',
    theme: 'light',
    steps: ['Open /', 'Press Tab six times', 'Focus the Explorer title button and press Enter', 'Read aria-labels'],
    async run(s) {
      await s.open('/');
      const names = await s.facts(() => {
        const name = (element) =>
          element?.getAttribute('aria-label') || window.__norm(element?.innerText ?? '', 40);
        return {
          search: name(document.querySelector('.search-button')),
          darkmode: name(document.querySelector('.darkmode')),
          reader: name(document.querySelector('.readermode')),
          explorer: name(document.querySelector('.title-button')),
          mobileExplorer: name(document.querySelector('.explorer-toggle.mobile-explorer')),
        };
      });
      s.observe('accessible-names', names);
      s.check('search button has an accessible name', (names.search || '').length > 0, String(names.search));
      s.check('dark mode button has an accessible name', (names.darkmode || '').length > 0, String(names.darkmode));
      s.check('reader mode button has an accessible name', (names.reader || '').length > 0, String(names.reader));
      s.check('explorer button has an accessible name', (names.explorer || '').length > 0, String(names.explorer));

      const order = [];
      for (let i = 0; i < 6; i += 1) {
        await s.page.keyboard.press('Tab');
        order.push(
          await s.facts(() => ({
            tag: document.activeElement?.tagName ?? '',
            cls: String(document.activeElement?.className ?? '').slice(0, 60),
            text: window.__norm(document.activeElement?.innerText ?? '', 30),
          })),
        );
      }
      s.observe('tab-order', order);
      s.check('Tab moves focus through page controls', order.some((entry) => entry.tag === 'BUTTON' || entry.tag === 'A'), order.map((entry) => entry.tag).join(','));

      await s.page.locator('.title-button').focus();
      await s.page.keyboard.press('Enter');
      await s.page.waitForTimeout(400);
      const toggled = await s.facts(() => ({
        explorerClass: document.querySelector('div.explorer')?.className ?? '',
        expanded: document.querySelector('.title-button')?.getAttribute('aria-expanded') ?? null,
      }));
      s.observe('explorer-enter', toggled);
      s.check('Enter activates the focused Explorer button', toggled.explorerClass.includes('collapsed') && toggled.expanded === 'false', `${toggled.explorerClass}/${toggled.expanded}`);
    },
  },

  {
    id: 'encrypted-wrong-password',
    title: 'Encrypted page rejects a wrong password',
    priority: 'P1',
    viewport: 'desktop',
    theme: 'light',
    steps: [
      'Open /plugins/encryptedpages-demo',
      'Type a wrong password and press Unlock',
      'Read the error, input value and session storage',
    ],
    async run(s) {
      await s.open('/plugins/encryptedpages-demo', 800);
      await s.require('.encrypted-page');
      const locked = await s.facts(() => {
        const container = document.querySelector('.encrypted-page');
        return {
          containers: document.querySelectorAll('.encrypted-page').length,
          form: !!container?.querySelector('.encrypted-page-form'),
          inputType: container?.querySelector('.encrypted-page-input')?.getAttribute('type') ?? null,
          button: window.__norm(container?.querySelector('.encrypted-page-submit')?.textContent ?? '', 30),
          label: window.__norm(container?.querySelector('.encrypted-page-label')?.textContent ?? '', 80),
        };
      });
      s.observe('locked', locked);
      s.check('encrypted page shows one password form', locked.containers === 1 && locked.form, `${locked.containers} containers`);
      await s.dom('locked', '.encrypted-page');
      s.check('the password input is masked', locked.inputType === 'password', String(locked.inputType));
      s.check('the form explains itself', locked.label.length > 0 && locked.button.length > 0, locked.label);

      await s.page.locator('.encrypted-page-input').fill('wrong-password');
      await s.page.locator('.encrypted-page-submit').click();
      await s.page.waitForTimeout(1500);
      const rejected = await s.facts(() => ({
        containers: document.querySelectorAll('.encrypted-page').length,
        error: window.__norm(document.querySelector('.encrypted-page-error')?.textContent ?? '', 80),
        errorDisplay: document.querySelector('.encrypted-page-error') ? getComputedStyle(document.querySelector('.encrypted-page-error')).display : null,
        inputValue: document.querySelector('.encrypted-page-input')?.value ?? null,
        passwords: sessionStorage.getItem('encrypted-pages-passwords'),
        heading: window.__norm(document.querySelector('h1')?.textContent ?? '', 60),
      }));
      s.observe('rejected', rejected);
      s.check('wrong password shows an error', rejected.errorDisplay === 'block' && rejected.error.length > 0, rejected.error);
      s.check('wrong password keeps the page locked', rejected.containers === 1, `${rejected.containers} containers`);
      s.check('wrong password is cleared from the input', rejected.inputValue === '', String(rejected.inputValue));
      s.check('wrong password is not cached', rejected.passwords === null, String(rejected.passwords));
      await s.shot('wrong-password');
    },
  },

  {
    id: 'encrypted-unlock',
    title: 'Encrypted page unlocks with the documented password and reveals its index entry',
    priority: 'P1',
    analysis:
      'The encrypted demo must keep its headings private until unlock and expose three working TOC links afterwards.',
    viewport: 'desktop',
    theme: 'light',
    steps: [
      'Open /plugins/encryptedpages-demo',
      'Type the documented password "quartz" and press Enter',
      'Check the decrypted content and cached password',
      'Search for the unlisted page',
      'Open home and revisit the encrypted page via SPA with the cached password',
    ],
    async run(s) {
      await s.open('/plugins/encryptedpages-demo', 800);
      await s.require('.encrypted-page');
      const tocBefore = await s.facts(() => document.querySelectorAll('.toc a[data-for]').length);
      await s.page.locator('.encrypted-page-input').fill('quartz');
      await s.page.keyboard.press('Enter');
      try {
        await s.page.waitForFunction(() => !document.querySelector('.encrypted-page'), null, { timeout: 15000 });
      } catch {
        // contract below fails
      }
      await s.page.waitForTimeout(500);
      const unlocked = await s.facts(() => ({
        containers: document.querySelectorAll('.encrypted-page').length,
        heading: window.__norm(document.querySelector('h1')?.textContent ?? '', 80),
        firstParagraph: window.__norm(document.querySelector('article .el-p')?.textContent ?? '', 120),
        passwords: sessionStorage.getItem('encrypted-pages-passwords'),
        tocAfter: document.querySelectorAll('.toc a[data-for]').length,
        codeBlocks: document.querySelectorAll('article pre').length,
      }));
      s.observe('unlocked', { tocBefore, ...unlocked });
      s.check('locked page hides private headings', tocBefore === 0, `${tocBefore} TOC entries`);
      const validToc = await s.facts(() => [...document.querySelectorAll('.toc a[data-for]')].every(
        a => a.hash === '#' + a.dataset.for && document.getElementById(a.dataset.for)?.closest('article'),
      ));
      s.check('unlock restores three working TOC links', unlocked.tocAfter === 3 && validToc, `${unlocked.tocAfter} entries`);
      s.check('correct password decrypts the page', unlocked.containers === 0, `${unlocked.containers} locked containers`);
      s.check('decrypted content is readable', /Congratulations/i.test(unlocked.firstParagraph), unlocked.firstParagraph.slice(0, 60));
      s.check('password is cached for the session', unlocked.passwords === '["quartz"]', String(unlocked.passwords));
      await s.shot('unlocked');
      await s.dom('unlocked', 'article');

      await s.page.keyboard.press('Control+k');
      await s.page.locator('.search-bar').fill('Encrypted Pages Demo');
      await s.page.waitForTimeout(1500);
      const search = await s.facts(() => ({
        display: document.querySelector('.search-layout') ? getComputedStyle(document.querySelector('.search-layout')).display : null,
        cards: [...document.querySelectorAll('.search-layout .result-card')].map((card) => window.__norm(card.innerText, 80)),
      }));
      s.observe('search-after-unlock', search);
      s.check('unlocked unlisted page appears in search', search.cards.some((card) => card.includes('Encrypted Pages Demo')), search.cards.slice(0, 3).join(' | '));

      await s.open('/');
      await s.page.evaluate(() => window.spaNavigate(new URL('/plugins/encryptedpages-demo', location.href)));
      await s.page.waitForFunction(() => document.querySelector('article .el-p')?.textContent.includes('Congratulations'));
      const restored = await s.facts(() => document.querySelectorAll('.toc a[data-for]').length);
      s.check('SPA restores the unlocked TOC once', restored === 3, `${restored} entries`);
    },
  },

  {
    id: 'bases-tabs',
    title: 'Bases view tabs, keyboard navigation and view types',
    priority: 'P1',
    viewport: 'desktop',
    theme: 'light',
    steps: [
      'Open /base.base',
      'Click the second tab',
      'Press ArrowRight',
      'Open the board and gallery views',
    ],
    async run(s) {
      await s.open('/base.base');
      await s.require('.bases-page');
      const initial = await s.facts(() => ({
        tabs: [...document.querySelectorAll('[role=tab]')].map((tab) => ({
          text: window.__norm(tab.innerText, 40),
          linked: document.getElementById(tab.getAttribute('aria-controls'))?.getAttribute('aria-labelledby') === tab.id,
          selected: tab.getAttribute('aria-selected'),
          tabIndex: tab.tabIndex,
        })),
        views: [...document.querySelectorAll('.bases-view')].map((view) => ({
          index: view.dataset.viewIndex,
          type: view.dataset.viewType,
          active: view.classList.contains('is-active'),
          rows: view.querySelectorAll('tbody tr').length,
        })),
      }));
      s.observe('initial', initial);
      s.check('each tab and its panel reference each other', initial.tabs.every((tab) => tab.linked), 'aria-controls and aria-labelledby');
      s.check('Bases renders a tablist', initial.tabs.length > 1, `${initial.tabs.length} tabs`);
      await s.dom('active-view', '.bases-view.is-active');
      s.check('exactly one tab is selected', initial.tabs.filter((tab) => tab.selected === 'true').length === 1, 'selection count');
      s.check('only the selected tab is in the tab order', initial.tabs.filter((tab) => tab.tabIndex === 0).length === 1, 'tabindex count');
      s.check('one view is active', initial.views.filter((view) => view.active).length === 1, 'active views');

      await s.page.locator('[role=tab][data-view-index="1"]').click();
      await s.page.waitForTimeout(500);
      const switched = await s.facts(() => ({
        selected: window.__norm(document.querySelector('[role=tab][aria-selected="true"]')?.innerText ?? '', 40),
        active: [...document.querySelectorAll('.bases-view.is-active')].map((view) => ({
          type: view.dataset.viewType,
          rows: view.querySelectorAll('tbody tr').length,
          display: getComputedStyle(view).display,
        })),
      }));
      s.observe('switched', switched);
      s.check('clicking a tab activates it', switched.selected.length > 0, switched.selected);
      s.check('switching tabs swaps the visible view', switched.active.length === 1 && switched.active[0].display !== 'none', JSON.stringify(switched.active));

      await s.page.keyboard.press('ArrowRight');
      await s.page.waitForTimeout(450);
      const keyed = await s.facts(() => ({
        selected: window.__norm(document.querySelector('[role=tab][aria-selected="true"]')?.innerText ?? '', 40),
        focused: document.activeElement?.id ?? '',
      }));
      s.observe('keyboard', keyed);
      s.check('arrow keys move the active tab forward', keyed.selected !== switched.selected, `${switched.selected} -> ${keyed.selected}`);
      s.check('focus follows the active tab', keyed.focused.startsWith('bases-tab-'), keyed.focused);

      await s.page.locator('[role=tab][data-view-index="5"]').click();
      await s.page.waitForTimeout(500);
      const board = await s.facts(() => {
        const view = document.querySelector('.bases-view.is-active');
        return {
          type: view?.dataset.viewType ?? null,
          columns: view?.querySelectorAll('.bases-board-column').length ?? 0,
          cards: view?.querySelectorAll('.bases-board-card').length ?? 0,
        };
      });
      s.observe('board', board);
      s.check('board view renders columns', board.type === 'board' && board.columns > 0, `${board.type}/${board.columns}`);
      s.check('board view renders cards', board.cards > 0, `${board.cards} cards`);

      await s.page.locator('[role=tab][data-view-index="6"]').click();
      await s.page.waitForTimeout(500);
      const gallery = await s.facts(() => {
        const view = document.querySelector('.bases-view.is-active');
        return {
          type: view?.dataset.viewType ?? null,
          items: view?.querySelectorAll('.bases-gallery-item').length ?? 0,
          titles: view?.querySelectorAll('.bases-gallery-title').length ?? 0,
        };
      });
      s.observe('gallery', gallery);
      s.check('gallery view renders items', gallery.type === 'gallery' && gallery.items > 0 && gallery.titles > 0, `${gallery.type}/${gallery.items}`);
      await s.shot('board');
    },
  },

  {
    id: 'bases-sort',
    title: 'Bases table sorting toggles direction',
    priority: 'P2',
    viewport: 'desktop',
    theme: 'light',
    steps: ['Open /base.base', 'Click the first sortable column header twice'],
    async run(s) {
      await s.open('/base.base');
      await s.require('.bases-view.is-active th[data-sortable="true"]');
      const before = await s.facts(() => {
        const table = document.querySelector('.bases-view.is-active');
        const header = table?.querySelector('th[data-sortable="true"]');
        return {
          column: header?.dataset.column ?? null,
          direction: header?.dataset.sortDirection ?? null,
          firstRows: [...(table?.querySelectorAll('tbody tr') ?? [])].slice(0, 3).map((row) => window.__norm(row.innerText, 50)),
        };
      });
      const header = s.page.locator('.bases-view.is-active th[data-sortable="true"]').first();
      await header.click();
      await s.page.waitForTimeout(500);
      const once = await s.facts(() => {
        const table = document.querySelector('.bases-view.is-active');
        const header = table?.querySelector('th[data-sortable="true"]');
        return {
          direction: header?.dataset.sortDirection ?? null,
          sortedClass: header?.className ?? '',
          firstRows: [...(table?.querySelectorAll('tbody tr') ?? [])].slice(0, 3).map((row) => window.__norm(row.innerText, 50)),
        };
      });
      await header.click();
      await s.page.waitForTimeout(500);
      const twice = await s.facts(() => {
        const table = document.querySelector('.bases-view.is-active');
        const header = table?.querySelector('th[data-sortable="true"]');
        return {
          direction: header?.dataset.sortDirection ?? null,
          sortedClass: header?.className ?? '',
          firstRows: [...(table?.querySelectorAll('tbody tr') ?? [])].slice(0, 3).map((row) => window.__norm(row.innerText, 50)),
        };
      });
      s.observe('sorting', { before, once, twice });
      s.check('first click sorts the column', once.direction !== null && once.sortedClass.includes('is-sorted'), `${once.direction}/${once.sortedClass}`);
      s.check('sorting reorders the rows', once.firstRows.join('|') !== before.firstRows.join('|'), once.firstRows[0] ?? '');
      s.check('second click flips the direction', twice.direction !== once.direction, `${once.direction} -> ${twice.direction}`);
      await s.shot('sorted');
    },
  },

  {
    id: 'canvas-fragments',
    title: 'Embedded Canvas fragment targets on mobile',
    priority: 'P2',
    viewport: 'mobile',
    theme: 'light',
    steps: ['Open /features/canvas', 'Resolve SVG markers and heading links inside the embed'],
    async run(s) {
      await s.open('/features/canvas');
      await s.require('.canvas-container');
      await s.require('[data-quartz-plugin="canvas-page"][data-quartz-component="CanvasPage"] .canvas-container');
      const targets = await s.facts(() => {
        const canvas = document.querySelector('.canvas-container');
        const local = (id) => canvas.contains(document.getElementById(id)) &&
          document.querySelectorAll('#' + CSS.escape(id)).length === 1;
        const arrows = [...canvas.querySelectorAll('[marker-end]')];
        const links = [...canvas.querySelectorAll('a[href^="#"]')];
        return {
          markers: arrows.length,
          headings: links.length,
          arrowsResolve: arrows.every((a) => local(a.getAttribute('marker-end').slice(5, -1))),
          linksResolve: links.every((a) => local(a.getAttribute('href').slice(1))),
        };
      });
      s.observe('targets', targets);
      s.check('arrows reference unique local markers', targets.markers > 0 && targets.arrowsResolve, String(targets.markers));
      s.check('heading links resolve within the embed', targets.headings > 0 && targets.linksResolve, String(targets.headings));
    },
  },

  {
    id: 'canvas-interaction',
    title: 'Canvas rendering, pan, zoom and reset',
    priority: 'P1',
    viewport: 'desktop',
    theme: 'light',
    steps: ['Open /canvas.canvas', 'Wheel over the canvas to pan', 'Click the reset button', 'Ctrl+wheel to zoom', 'Drag the canvas'],
    async run(s) {
      await s.open('/canvas.canvas');
      await s.require('.canvas-container');
      await s.page.waitForTimeout(500);
      const initial = await s.facts(() => {
        const container = document.querySelector('.canvas-container');
        const viewport = container?.querySelector('.canvas-viewport');
        return {
          containers: document.querySelectorAll('.canvas-container').length,
          initialized: container?.dataset.initialized ?? null,
          interactive: container?.dataset.interactive ?? null,
          nodes: container?.querySelectorAll('.canvas-node').length ?? 0,
          transform: viewport?.style.transform ?? null,
          resetVisible: container?.querySelector('.canvas-reset-view') ? getComputedStyle(container.querySelector('.canvas-reset-view')).display !== 'none' : false,
        };
      });
      s.observe('initial', { ...initial, parsed: parseTransform(initial.transform) });
      s.check('canvas initializes', initial.containers > 0 && initial.initialized === 'true', String(initial.initialized));
      s.check('canvas renders nodes', initial.nodes > 0, `${initial.nodes} nodes`);
      s.check('canvas starts at the default view', initial.resetVisible === false, String(initial.resetVisible));
      const inkBefore = await s.shotElement('canvas', '.canvas-container');

      const box = await s.page.locator('.canvas-container').boundingBox();
      const cx = box.x + box.width / 2;
      const cy = box.y + box.height / 2;
      await s.page.mouse.move(cx, cy);
      await s.page.mouse.wheel(0, -300);
      await s.page.waitForTimeout(500);
      const zoomed = await s.facts(() => {
        const container = document.querySelector('.canvas-container');
        const viewport = container?.querySelector('.canvas-viewport');
        const reset = container?.querySelector('.canvas-reset-view');
        return {
          transform: viewport?.style.transform ?? null,
          resetVisible: reset ? getComputedStyle(reset).display !== 'none' : false,
        };
      });
      s.observe('zoomed', { transform: zoomed.transform, parsed: parseTransform(zoomed.transform), resetVisible: zoomed.resetVisible });
      s.check('wheel changes the canvas view', zoomed.transform !== initial.transform, zoomed.transform);
      s.check('reset control appears after a change', zoomed.resetVisible === true, String(zoomed.resetVisible));

      if (zoomed.resetVisible) await s.page.locator('.canvas-reset-view').click();
      await s.page.waitForTimeout(450);
      const reset = await s.facts(() => {
        const container = document.querySelector('.canvas-container');
        return {
          transform: container?.querySelector('.canvas-viewport')?.style.transform ?? null,
          resetVisible: container?.querySelector('.canvas-reset-view') ? getComputedStyle(container.querySelector('.canvas-reset-view')).display !== 'none' : false,
        };
      });
      s.observe('reset', { ...reset, parsed: parseTransform(reset.transform) });
      s.check('reset restores the default view', reset.transform === initial.transform, reset.transform);
      s.check('reset control hides at the default view', reset.resetVisible === false, String(reset.resetVisible));

      await s.page.mouse.move(cx, cy);
      await s.page.keyboard.down('Control');
      await s.page.mouse.wheel(0, -300);
      await s.page.keyboard.up('Control');
      await s.page.waitForTimeout(500);
      const zoomedIn = await s.facts(() => {
        const container = document.querySelector('.canvas-container');
        return { transform: container?.querySelector('.canvas-viewport')?.style.transform ?? null };
      });
      s.observe('ctrl-wheel-zoom', { transform: zoomedIn.transform, parsed: parseTransform(zoomedIn.transform) });
      s.check(
        'ctrl+wheel zooms the canvas',
        parseTransform(zoomedIn.transform)?.scale !== initial.parsed?.scale,
        `${initial.parsed?.scale} -> ${parseTransform(zoomedIn.transform)?.scale}`,
      );
      if (await s.page.locator('.canvas-reset-view').isVisible()) {
        await s.page.locator('.canvas-reset-view').click();
        await s.page.waitForTimeout(400);
      }

      await s.page.mouse.move(cx, cy);
      await s.page.mouse.down();
      await s.page.mouse.move(cx + 80, cy + 40, { steps: 5 });
      await s.page.mouse.up();
      await s.page.waitForTimeout(450);
      const panned = await s.facts(() => {
        const container = document.querySelector('.canvas-container');
        return {
          transform: container?.querySelector('.canvas-viewport')?.style.transform ?? null,
          resetVisible: container?.querySelector('.canvas-reset-view') ? getComputedStyle(container.querySelector('.canvas-reset-view')).display !== 'none' : false,
        };
      });
      s.observe('panned', { ...panned, parsed: parseTransform(panned.transform) });
      s.check('dragging pans the canvas', panned.transform !== initial.transform, panned.transform);
      await s.shot('panned');

      const inkAfter = await s.shotElement('canvas-panned', '.canvas-container');
      s.observe('ink', { before: inkBefore, after: inkAfter });
      s.check('canvas draws node content', inkBefore > 0.01, `ink ${inkBefore}`);
    },
  },

  {
    id: 'mobile-search',
    title: 'Search opens from the mobile search button',
    priority: 'P2',
    viewport: 'mobile',
    theme: 'light',
    steps: ['Open / on a 390x844 touch viewport', 'Tap the search button', 'Type "graph"'],
    async run(s) {
      await s.open('/');
      const button = s.page.locator('.search-button');
      if ((await button.count()) === 0) return s.missing('search button');
      await button.click();
      await s.page.waitForTimeout(500);
      const opened = await s.facts(() => ({
        active: document.querySelector('.search-container')?.classList.contains('active') ?? false,
        focus: document.activeElement?.className ?? '',
      }));
      await s.page.locator('.search-bar').fill('graph');
      await s.page.waitForTimeout(1200);
      const results = await s.facts(() => ({
        displayClass: document.querySelector('.search-layout')?.className ?? '',
        cards: document.querySelectorAll('.search-layout .result-card').length,
      }));
      s.observe('mobile-search', { opened, results });
      s.check('mobile tap opens search', opened.active, String(opened.active));
      s.check('mobile search input receives focus', opened.focus.includes('search-bar'), opened.focus);
      s.check('mobile search returns results', results.cards > 0, `${results.cards} cards`);
      await s.shot('mobile-search');
    },
  },
];

// ---------------------------------------------------------------------------
// Runner

class MissingElement extends Error {}

function createScenarioState({ page, actions, outDir, side, scenario, facts }) {
  const state = {
    page,
    side,
    scenario,
    checks: [],
    observations: {},
    shots: [],
    facts,
    async require(selector) {
      const count = await page.locator(selector).count();
      if (count === 0) {
        state.missing(`required element ${selector}`);
        throw new MissingElement(selector);
      }
      return count;
    },
    missing(what) {
      state.observations.missing = what;
      state.checks.push({ name: `required: ${what}`, ok: false, detail: 'element not found' });
    },
    observe(key, value) {
      state.observations[key] = value;
    },
    check(name, ok, detail = '') {
      state.checks.push({ name, ok: Boolean(ok), detail: String(detail).slice(0, 160) });
    },
    async shot(label) {
      const file = path.join(outDir, `${side}-${label}.png`);
      await page.screenshot({ path: file });
      state.shots.push({ label, file: path.basename(file) });
    },
    async shotElement(label, selector) {
      const file = path.join(outDir, `${side}-${label}.png`);
      try {
        const buffer = await page.locator(selector).first().screenshot({ path: file });
        state.shots.push({ label, file: path.basename(file) });
        return inkRatio(buffer);
      } catch {
        return 0;
      }
    },
    async dom(label, selector) {
      try {
        const html = await page.locator(selector).first().evaluate((element) => element.outerHTML);
        const file = path.join(outDir, `${side}-${label}.html`);
        fs.writeFileSync(file, html.slice(0, 200000));
        return path.basename(file);
      } catch {
        return null;
      }
    },
    async open(url, extra = 0) {
      await actions.open(url, extra);
    },
  };
  return state;
}

async function runScenarioSide({ browser, scenario, side, dir, outRoot, profile }) {
  const outDir = path.join(outRoot, 'scenarios', scenario.id);
  fs.mkdirSync(outDir, { recursive: true });
  const viewport = viewportInfo(scenario.viewport);
  const { server, port } = await startStaticServer(dir);
  const origin = `http://127.0.0.1:${port}`;
  const context = await browser.newContext({
    viewport: { width: viewport.width, height: viewport.height },
    isMobile: viewport.isMobile,
    hasTouch: viewport.hasTouch,
    deviceScaleFactor: 1,
    colorScheme: scenario.theme,
    locale: 'en-US',
    timezoneId: 'UTC',
    reducedMotion: 'reduce',
  });
  await context.addInitScript(initScript, { fixedNow: FIXED_NOW });
  const requests = routeContext(context, origin);
  await context.grantPermissions(['clipboard-read', 'clipboard-write'], { origin }).catch(() => {});
  const page = await context.newPage();
  const errors = attachPageRecorders(page, requests, origin);
  let styleInjected = false;

  const actions = {
    async open(url, extra = 0) {
      await page.goto(`${origin}${url}`, { waitUntil: 'load' });
      if (!styleInjected) {
        await page.addStyleTag({ content: ANIMATION_CSS });
        styleInjected = true;
      }
      await settle(page);
      if (extra) await page.waitForTimeout(extra);
    },
  };
  const facts = (fn, arg) => page.evaluate(fn, arg);
  const state = createScenarioState({ page, actions, outDir, side, scenario, facts });
  const started = Date.now();
  try {
    await scenario.run(state);
  } catch (error) {
    if (!(error instanceof MissingElement)) {
      state.observations.error = String(error?.message || error).slice(0, 300);
      state.checks.push({ name: 'scenario completed', ok: false, detail: state.observations.error });
      await page.screenshot({ path: path.join(outDir, `${side}-error.png`) }).catch(() => {});
    }
  }
  const durationMs = Date.now() - started;
  const anomaly = {
    consoleErrors: errors.consoleErrors,
    pageErrors: errors.pageErrors,
    failedLocalRequests: requests.failedLocalRequests,
    badLocalResponses: requests.badLocalResponses,
    blockedExternal: requests.blockedExternal,
    externalRequests: requests.externalRequests,
    analyticsBlocked: requests.analyticsBlocked,
  };
  await context.close();
  await new Promise((resolve) => server.close(resolve));
  return {
    scenario: scenario.id,
    side,
    profile,
    checks: state.checks,
    observations: state.observations,
    shots: state.shots,
    anomaly,
    durationMs,
  };
}

function canonical(value) {
  return JSON.stringify(value, (key, inner) => {
    if (inner && typeof inner === 'object' && !Array.isArray(inner)) {
      return Object.fromEntries(Object.entries(inner).sort(([a], [b]) => a.localeCompare(b)));
    }
    return inner;
  });
}

function diffValues(a, b, pathName = '', out = []) {
  if (out.length >= 25) return out;
  if (a === b) return out;
  const typeA = Array.isArray(a) ? 'array' : a === null ? 'null' : typeof a;
  const typeB = Array.isArray(b) ? 'array' : b === null ? 'null' : typeof b;
  if (typeA !== typeB || (typeA !== 'object' && typeA !== 'array')) {
    out.push({ path: pathName || '$', js: a, rs: b });
    return out;
  }
  if (typeA === 'array') {
    const length = Math.max(a.length, b.length);
    for (let i = 0; i < length; i += 1) diffValues(a[i], b[i], `${pathName}[${i}]`, out);
    return out;
  }
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
  for (const key of [...keys].sort()) {
    diffValues(a[key], b[key], pathName ? `${pathName}.${key}` : key, out);
  }
  return out;
}

function classify(scenarioRecord) {
  const js = scenarioRecord.runs.js;
  const rs = scenarioRecord.runs.rs;
  const jsOk = js && js.checks.every((check) => check.ok) && !js.observations.error;
  const rsOk = rs && rs.checks.every((check) => check.ok) && !rs.observations.error;
  const equal = js && rs ? canonical(js.observations) === canonical(rs.observations) : false;
  if (!js || !rs) return 'incomplete';
  if (jsOk && rsOk) return equal ? 'pass' : 'difference';
  if (jsOk && !rsOk) return 'rust-regression';
  if (!jsOk && rsOk) return 'rust-improvement';
  return 'source-bug';
}

function buildReport(data, assetPrefix = '../scenarios') {
  const scenarios = data.scenarios.map((record) => {
    const js = record.runs.js;
    const rs = record.runs.rs;
    const verdict = classify(record);
    const diffs = js && rs ? diffValues(js.observations, rs.observations) : [];
    return {
      id: record.id,
      title: record.title,
      priority: record.priority,
      viewport: record.viewport,
      theme: record.theme,
      steps: record.steps,
      analysis: record.analysis ?? SCENARIOS.find((entry) => entry.id === record.id)?.analysis ?? null,
      observations: { js: js ? js.observations : null, rs: rs ? rs.observations : null },
      verdict,
      parity: diffs.length === 0,
      checks: {
        js: js ? js.checks : [],
        rs: rs ? rs.checks : [],
      },
      diffs,
      anomalies: {
        js: js ? js.anomaly : null,
        rs: rs ? rs.anomaly : null,
      },
      shots: {
        js: js ? js.shots : [],
        rs: rs ? rs.shots : [],
      },
      durationsMs: { js: js ? js.durationMs : null, rs: rs ? rs.durationMs : null },
    };
  });
  const summary = {
    total: scenarios.length,
    pass: scenarios.filter((scenario) => scenario.verdict === 'pass').length,
    difference: scenarios.filter((scenario) => scenario.verdict === 'difference').length,
    rustRegression: scenarios.filter((scenario) => scenario.verdict === 'rust-regression').length,
    rustImprovement: scenarios.filter((scenario) => scenario.verdict === 'rust-improvement').length,
    sourceBug: scenarios.filter((scenario) => scenario.verdict === 'source-bug').length,
    incomplete: scenarios.filter((scenario) => scenario.verdict === 'incomplete').length,
    consoleErrors: {
      js: scenarios.reduce((sum, scenario) => sum + (scenario.anomalies.js?.consoleErrors.length ?? 0), 0),
      rs: scenarios.reduce((sum, scenario) => sum + (scenario.anomalies.rs?.consoleErrors.length ?? 0), 0),
    },
    pageErrors: {
      js: scenarios.reduce((sum, scenario) => sum + (scenario.anomalies.js?.pageErrors.length ?? 0), 0),
      rs: scenarios.reduce((sum, scenario) => sum + (scenario.anomalies.rs?.pageErrors.length ?? 0), 0),
    },
    failedLocalRequests: {
      js: scenarios.reduce((sum, scenario) => sum + (scenario.anomalies.js?.failedLocalRequests.length ?? 0), 0),
      rs: scenarios.reduce((sum, scenario) => sum + (scenario.anomalies.rs?.failedLocalRequests.length ?? 0), 0),
    },
    badLocalResponses: {
      js: scenarios.reduce((sum, scenario) => sum + (scenario.anomalies.js?.badLocalResponses.length ?? 0), 0),
      rs: scenarios.reduce((sum, scenario) => sum + (scenario.anomalies.rs?.badLocalResponses.length ?? 0), 0),
    },
    analyticsBlocked: {
      js: scenarios.reduce((sum, scenario) => sum + (scenario.anomalies.js?.analyticsBlocked ?? 0), 0),
      rs: scenarios.reduce((sum, scenario) => sum + (scenario.anomalies.rs?.analyticsBlocked ?? 0), 0),
    },
    checks: {
      js: scenarios.reduce((sum, scenario) => sum + scenario.checks.js.length, 0),
      rs: scenarios.reduce((sum, scenario) => sum + scenario.checks.rs.length, 0),
      jsPassed: scenarios.reduce((sum, scenario) => sum + scenario.checks.js.filter((check) => check.ok).length, 0),
      rsPassed: scenarios.reduce((sum, scenario) => sum + scenario.checks.rs.filter((check) => check.ok).length, 0),
    },
    screenshots: {
      js: scenarios.reduce((sum, scenario) => sum + scenario.shots.js.length, 0),
      rs: scenarios.reduce((sum, scenario) => sum + scenario.shots.rs.length, 0),
    },
    durationMs: data.durationMs ?? null,
  };
  return {
    generatedAt: data.generatedAt,
    profile: data.profile,
    environment: data.environment,
    builds: data.builds,
    assetPrefix,
    summary,
    scenarios,
  };
}

const VERDICT_LABEL = {
  pass: 'PASS',
  difference: 'DIFFERENCE',
  'rust-regression': 'RUST REGRESSION',
  'rust-improvement': 'RUST IMPROVEMENT',
  'source-bug': 'SOURCE BUG / CONTRACT',
  incomplete: 'INCOMPLETE',
};

function escapeHtml(value) {
  return String(value ?? '').replace(/[&<>"']/g, (char) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[char]);
}

function renderMarkdown(reports) {
  const lines = ["# Browser interaction parity", ""];
  for (const report of reports) {
    lines.push(`## ${report.profile}`, "");
    lines.push("| Scenario | Quartz checks | Rust checks | Verdict |");
    lines.push("| --- | ---: | ---: | --- |");
    for (const scenario of report.scenarios) {
      const count = (side) => scenario.checks[side].filter((check) => check.ok).length;
      lines.push(`| ${scenario.id} | ${count("js")}/${scenario.checks.js.length} | ${count("rs")}/${scenario.checks.rs.length} | ${VERDICT_LABEL[scenario.verdict]} |`);
    }
    lines.push("", "See the JSON report for observations, differences, and screenshots.", "");
  }
  return lines.join("\n");
}

function renderHtml(reports) {
  return `<!doctype html><html lang="en"><meta charset="utf-8"><title>Browser interaction parity</title><pre>${escapeHtml(renderMarkdown(reports))}</pre></html>`;
}

function writeReports(runData, outRoot) {
  const report = buildReport(runData);
  const dir = path.join(outRoot, 'report');
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
  fs.writeFileSync(path.join(dir, 'report.md'), renderMarkdown([report]));
  fs.writeFileSync(path.join(dir, 'report.html'), renderHtml([report]));
  return report;
}

async function runMode(args) {
  const { chromium } = await loadPlaywright();
  const executablePath = findBrowserExecutable();
  const browser = await chromium.launch({
    headless: args.headless,
    executablePath,
    args: ['--no-sandbox', '--disable-dev-shm-usage'],
  });
  const browserVersion = browser.version();
  fs.mkdirSync(args.out, { recursive: true });
  const env = {
    node: process.version,
    playwright: JSON.parse(fs.readFileSync(path.join(repoRoot, "node_modules/playwright/package.json"), "utf8")).version,
    browser: `${browserVersion} (${executablePath || 'playwright default'})`,
    fixedNow: FIXED_NOW,
    clock: 'TZ=UTC',
    profile: args.profile,
    platform: process.platform,
  };
  const sides = args.sides.split(',').map((side) => side.trim()).filter(Boolean);
  const sideDirs = { js: args.jsDir, rs: args.rsDir };
  const only = args.scenarios ? new Set(args.scenarios.split(',').map((id) => id.trim())) : null;
  const scenarios = SCENARIOS.filter((scenario) => !only || only.has(scenario.id));
  const started = Date.now();
  const runs = [];
  for (const scenario of scenarios) {
    const record = {
      id: scenario.id,
      title: scenario.title,
      priority: scenario.priority,
      viewport: scenario.viewport,
      theme: scenario.theme,
      steps: scenario.steps,
      analysis: scenario.analysis ?? null,
      runs: {},
    };
    for (const side of sides) {
      const dir = sideDirs[side];
      if (!dir) continue;
      process.stdout.write(`[interaction] ${scenario.id} (${scenario.viewport}/${scenario.theme}) ${side}\n`);
      try {
        record.runs[side] = await runScenarioSide({
          browser,
          scenario,
          side,
          dir,
          outRoot: args.out,
          profile: args.profile,
        });
      } catch (error) {
        record.runs[side] = {
          scenario: scenario.id,
          side,
          profile: args.profile,
          checks: [{ name: 'harness run', ok: false, detail: String(error?.message || error).slice(0, 300) }],
          observations: { error: String(error?.message || error).slice(0, 300) },
          shots: [],
          anomaly: { consoleErrors: [], pageErrors: [], failedLocalRequests: [], badLocalResponses: [], blockedExternal: [], externalRequests: [], analyticsBlocked: 0 },
          durationMs: 0,
        };
      }
    }
    runs.push(record);
  }
  await browser.close();
  const data = {
    generatedAt: new Date().toISOString(),
    profile: args.profile,
    environment: env,
    builds: { js: path.relative(repoRoot, path.resolve(args.jsDir)), rs: path.relative(repoRoot, path.resolve(args.rsDir)) },
    durationMs: Date.now() - started,
    scenarios: runs,
  };
  fs.writeFileSync(path.join(args.out, 'run.json'), `${JSON.stringify(data, null, 2)}\n`);
  const report = writeReports(data, args.out);
  console.log(`[interaction] report: ${path.join(args.out, 'report', 'report.html')}`);
  console.log(
    `[interaction] ${report.summary.pass} PASS, ${report.summary.difference} DIFFERENCE, ${report.summary.rustRegression} rust-regression, ${report.summary.sourceBug} source-bug`,
  );
  return report;
}

function mergeMode(args) {
  const reports = [];
  for (const mergeDir of args.merges) {
    const file = path.join(mergeDir, 'run.json');
    if (!fs.existsSync(file)) throw new Error(`missing run.json in ${mergeDir}`);
    const data = JSON.parse(fs.readFileSync(file, 'utf8'));
    reports.push(buildReport(data, `../${data.profile}/scenarios`));
  }
  const dir = path.join(args.out, 'report');
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, 'report.json'), `${JSON.stringify(reports, null, 2)}\n`);
  fs.writeFileSync(path.join(dir, 'report.md'), renderMarkdown(reports));
  fs.writeFileSync(path.join(dir, 'report.html'), renderHtml(reports));
  console.log(`[interaction] merged report: ${path.join(dir, 'report.html')}`);
}

const args = parseArgs(process.argv.slice(2));
if (args.merges.length > 0) mergeMode(args);
else await runMode(args);
