const itemSelector = "[data-base-item]";
const MAPLIBRE_VERSION = "4.7.1";
const MAPLIBRE_JS_URL = `https://cdn.jsdelivr.net/npm/maplibre-gl@${MAPLIBRE_VERSION}/dist/maplibre-gl.js`;
const MAPLIBRE_CSS_URL = `https://cdn.jsdelivr.net/npm/maplibre-gl@${MAPLIBRE_VERSION}/dist/maplibre-gl.css`;
const LUCIDE_ICON_BASE = "https://cdn.jsdelivr.net/npm/lucide-static@0.469.0/icons";
const OPENFREEMAP_LIGHT = "https://tiles.openfreemap.org/styles/liberty";
const OPENFREEMAP_DARK = "https://tiles.openfreemap.org/styles/dark";
const DEFAULT_PIN_SVG =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="bases-map-pin-icon" aria-hidden="true"><path d="M20 10c0 4.993-5.539 10.193-7.399 11.799a1 1 0 0 1-1.202 0C9.539 20.193 4 14.993 4 10a8 8 0 0 1 16 0"/><circle cx="12" cy="10" r="3"/></svg>';
const FIT_ICON_SVG =
  '<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 3h6v6"/><path d="M9 21H3v-6"/><path d="M21 3l-7 7"/><path d="M3 21l7-7"/></svg>';

const iconCache = new Map();

function sortResults(panel, order) {
  const sequence = JSON.parse(panel.dataset.baseOrders)[order];
  const ranks = new Map(sequence.map((slug, index) => [slug, index]));
  const parents = new Set(
    Array.from(panel.querySelectorAll(itemSelector), (item) => item.parentElement),
  );
  for (const parent of parents) {
    const items = Array.from(parent.children).filter((item) => item.matches(itemSelector));
    items.sort((a, b) => ranks.get(a.dataset.baseItem) - ranks.get(b.dataset.baseItem));
    for (const [index, item] of items.entries()) {
      parent.append(item);
      const marker = item.querySelector(".list-number");
      if (marker) marker.textContent = `${index + 1}.`;
    }
  }
}

function currentTheme() {
  return document.documentElement.getAttribute("saved-theme") === "dark" ? "dark" : "light";
}

function closeActivePopovers() {
  for (const pop of document.querySelectorAll(".popover.active-popover")) {
    pop.classList.remove("active-popover");
  }
}

function ensureMaplibreStylesheet() {
  if (document.querySelector("style[data-glint-maplibre-css]")) return Promise.resolve();
  return new Promise((resolve, reject) => {
    // Keep late-loaded MapLibre defaults below the site's theme and overrides.
    const style = document.createElement("style");
    style.dataset.persist = "true";
    style.dataset.glintMaplibreCss = "true";
    style.onload = () => resolve();
    style.onerror = () => reject(new Error("Failed to load MapLibre CSS"));
    style.textContent = `@import url("${MAPLIBRE_CSS_URL}") layer(components.maplibre);`;
    document.head.appendChild(style);
  });
}

function loadMaplibre() {
  if (window.maplibregl) return Promise.resolve(window.maplibregl);
  if (window.__glintMaplibrePromise) return window.__glintMaplibrePromise;
  const promise = Promise.all([
    ensureMaplibreStylesheet(),
    new Promise((resolve, reject) => {
      const script = document.createElement("script");
      script.src = MAPLIBRE_JS_URL;
      script.async = true;
      script.dataset.persist = "true";
      script.onload = () => {
        if (window.maplibregl) resolve(window.maplibregl);
        else reject(new Error("MapLibre loaded without global"));
      };
      script.onerror = () => reject(new Error("Failed to load MapLibre JS"));
      document.head.appendChild(script);
    }),
  ])
    .then(([, lib]) => lib)
    .catch((err) => {
      window.__glintMaplibrePromise = null;
      throw err;
    });
  window.__glintMaplibrePromise = promise;
  return promise;
}

function sanitizeSvgElement(rawSvg) {
  const doc = new DOMParser().parseFromString(rawSvg, "image/svg+xml");
  const svg = doc.documentElement;
  if (!svg || svg.nodeName.toLowerCase() !== "svg" || doc.querySelector("parsererror")) {
    return null;
  }
  const clean = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  clean.setAttribute("viewBox", svg.getAttribute("viewBox") || "0 0 24 24");
  clean.setAttribute("fill", "none");
  clean.setAttribute("stroke", "currentColor");
  clean.setAttribute("stroke-width", "2");
  clean.setAttribute("stroke-linecap", "round");
  clean.setAttribute("stroke-linejoin", "round");
  clean.setAttribute("aria-hidden", "true");
  clean.classList.add("bases-map-pin-icon");
  const allowedTags = new Set([
    "path",
    "circle",
    "rect",
    "line",
    "polyline",
    "polygon",
    "ellipse",
    "g",
  ]);
  for (const child of svg.children) {
    const tag = child.nodeName.toLowerCase();
    if (!allowedTags.has(tag)) continue;
    const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
    for (const attr of child.attributes) {
      if (!attr.name.toLowerCase().startsWith("on")) {
        node.setAttribute(attr.name, attr.value);
      }
    }
    clean.appendChild(node);
  }
  return clean.childNodes.length > 0 ? clean : null;
}

function loadLucideIcon(name) {
  if (!name || !/^[a-z0-9-]+$/.test(name)) return Promise.resolve(null);
  if (iconCache.has(name)) return iconCache.get(name);
  const promise = fetch(`${LUCIDE_ICON_BASE}/${name}.svg`)
    .then((res) => (res.ok ? res.text() : null))
    .then((text) => (text ? sanitizeSvgElement(text) : null))
    .catch(() => null);
  iconCache.set(name, promise);
  return promise;
}

function buildRasterStyle(tiles) {
  return {
    version: 8,
    sources: {
      "bases-tiles": {
        type: "raster",
        tiles,
        tileSize: 256,
      },
    },
    layers: [
      {
        id: "bases-tiles",
        type: "raster",
        source: "bases-tiles",
      },
    ],
  };
}

function readColor(name) {
  const context = document.createElement("canvas").getContext("2d");
  context.fillStyle = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  context.fillRect(0, 0, 1, 1);
  return Array.from(context.getImageData(0, 0, 1, 1).data.slice(0, 3));
}

function tintDarkStyle(style) {
  const [paper, accent, gray, ink] = ["--color-background", "--color-accent", "--color-text-muted", "--color-text"].map(readColor);
  const blend = (color, amount) =>
    `rgb(${paper.map((value, i) => Math.round(value + (color[i] - value) * amount)).join(",")})`;
  const fills = { water: blend(accent, 0.16), landcover: blend(gray, 0.08), landuse: blend(gray, 0.05), building: blend(gray, 0.1) };
  const lines = { water: fills.water, waterway: fills.water, boundary: blend(gray, 0.55) };
  const layers = style.layers.map((layer) => {
    const source = layer["source-layer"];
    const paint = { ...layer.paint };
    if (layer.type === "background") paint["background-color"] = blend(paper, 0);
    if (layer.type === "fill") {
      paint["fill-color"] = fills[source] ?? blend(paper, 0);
      if (paint["fill-outline-color"]) paint["fill-outline-color"] = blend(gray, 0.2);
    }
    if (layer.type === "line") {
      const road = /motorway|major/.test(layer.id) ? 0.42 : 0.24;
      paint["line-color"] = lines[source] ?? blend(gray, /dashline|pier/.test(layer.id) ? 0 : road);
    }
    if (layer.type === "symbol") {
      paint["text-color"] = blend(ink, source === "place" ? 0.85 : 0.6);
      paint["text-halo-color"] = blend(paper, 0);
    }
    return { ...layer, paint };
  });
  return { ...style, layers };
}

let darkStyle;
function loadDarkStyle() {
  darkStyle ??= fetch(OPENFREEMAP_DARK).then((response) => {
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    return response.json();
  });
  return darkStyle.then(tintDarkStyle).catch(() => {
    darkStyle = undefined;
    return OPENFREEMAP_DARK;
  });
}

async function resolveMapStyle(cfg, theme) {
  const custom = theme === "dark" ? cfg.mapTilesDark || cfg.mapTiles : cfg.mapTiles;
  if (Array.isArray(custom) && custom.length > 0) {
    if (custom.some((url) => url.includes("{z}") && url.includes("{x}") && url.includes("{y}"))) {
      return buildRasterStyle(custom);
    }
    return custom[0];
  }
  return theme === "dark" ? loadDarkStyle() : OPENFREEMAP_LIGHT;
}

function computePinOffsets(pins) {
  const groups = new Map();
  for (const pin of pins) {
    const key = `${pin.lat.toFixed(6)},${pin.lng.toFixed(6)}`;
    let list = groups.get(key);
    if (!list) {
      list = [];
      groups.set(key, list);
    }
    list.push(pin);
  }
  const offsets = new Map();
  for (const list of groups.values()) {
    if (list.length === 1) {
      offsets.set(list[0], [0, 0]);
      continue;
    }
    const radius = 14;
    for (const [idx, pin] of list.entries()) {
      const angle = (2 * Math.PI * idx) / list.length;
      offsets.set(pin, [Math.round(Math.cos(angle) * radius), Math.round(Math.sin(angle) * radius)]);
    }
  }
  return offsets;
}

function upgradePinElement(linkEl, onOpen) {
  const text = linkEl.textContent || "";
  linkEl.textContent = "";
  const sr = document.createElement("span");
  sr.className = "bases-map-pin-sr";
  sr.textContent = text;
  const badge = document.createElement("span");
  badge.className = "bases-map-pin-badge";
  badge.setAttribute("aria-hidden", "true");
  badge.innerHTML = DEFAULT_PIN_SVG;
  linkEl.append(sr, badge);
  if (linkEl.dataset.color) {
    linkEl.style.setProperty("--bases-marker-color", linkEl.dataset.color);
  }
  linkEl.classList.add("is-marker");

  let downPos = null;
  let dragged = false;
  linkEl.addEventListener("pointerdown", (e) => {
    downPos = { x: e.clientX, y: e.clientY };
    dragged = false;
  });
  linkEl.addEventListener("pointermove", (e) => {
    if (!downPos) return;
    if (Math.hypot(e.clientX - downPos.x, e.clientY - downPos.y) > 6) {
      dragged = true;
    }
  });
  linkEl.addEventListener("click", (e) => {
    const newTab = e.ctrlKey || e.metaKey || e.shiftKey;
    if (dragged || !newTab) {
      e.preventDefault();
      e.stopPropagation();
    }
    if (!dragged && !newTab) onOpen();
    dragged = false;
    downPos = null;
  });

  const iconName = linkEl.dataset.icon;
  if (iconName) {
    loadLucideIcon(iconName).then((svgEl) => {
      if (!svgEl || !linkEl.isConnected) return;
      badge.textContent = "";
      badge.appendChild(svgEl.cloneNode(true));
    });
  }
}

function applyInitialCamera(map, maplibregl, cfg, pins, animate) {
  const duration = animate ? 300 : 0;
  if (Array.isArray(cfg.defaultCenter) && cfg.defaultCenter.length === 2) {
    map.jumpTo({
      center: [cfg.defaultCenter[1], cfg.defaultCenter[0]],
      zoom: typeof cfg.defaultZoom === "number" ? cfg.defaultZoom : 12,
    });
    return;
  }
  if (pins.length === 1) {
    map.easeTo({
      center: [pins[0].lng, pins[0].lat],
      zoom: typeof cfg.defaultZoom === "number" ? cfg.defaultZoom : 13,
      duration,
    });
    return;
  }
  if (pins.length > 1) {
    const bounds = new maplibregl.LngLatBounds();
    for (const pin of pins) bounds.extend([pin.lng, pin.lat]);
    if (typeof cfg.defaultZoom === "number") {
      const center = bounds.getCenter();
      map.easeTo({ center, zoom: cfg.defaultZoom, duration });
    } else {
      map.fitBounds(bounds, { padding: 48, maxZoom: 15, duration });
    }
    return;
  }
  map.jumpTo({
    center: [0, 20],
    zoom: typeof cfg.defaultZoom === "number" ? cfg.defaultZoom : 1.5,
  });
}

function fitPins(map, maplibregl, cfg, pins) {
  if (pins.length === 0) {
    applyInitialCamera(map, maplibregl, cfg, pins, true);
    return;
  }
  const bounds = new maplibregl.LngLatBounds();
  for (const pin of pins) bounds.extend([pin.lng, pin.lat]);
  map.fitBounds(bounds, { padding: 48, maxZoom: 15, duration: 600 });
}

function openPinCard(map, maplibregl, pin) {
  closeActivePopovers();
  map._glintCard?.remove();
  pin.card.hidden = false;
  const card = new maplibregl.Popup({ offset: 22, maxWidth: "280px", focusAfterOpen: false })
    .setLngLat([pin.lng, pin.lat])
    .setDOMContent(pin.card)
    .addTo(map);
  map._glintCard = card;
  card.getElement().addEventListener("keydown", (e) => {
    if (e.key !== "Escape") return;
    e.stopPropagation();
    card.remove();
    pin.el.focus({ preventScroll: true });
  });
  pin.card.querySelector("a").focus({ preventScroll: true });
}

function makeFitControl(onFit) {
  return {
    onAdd() {
      const wrap = document.createElement("div");
      wrap.className = "maplibregl-ctrl maplibregl-ctrl-group";
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "bases-map-fit-btn";
      btn.setAttribute("aria-label", "Fit all pins");
      btn.title = "Fit all pins";
      btn.innerHTML = FIT_ICON_SVG;
      btn.addEventListener("click", onFit);
      wrap.appendChild(btn);
      this._container = wrap;
      return wrap;
    },
    onRemove() {
      this._container?.remove();
      this._container = null;
    },
  };
}

function activateFallback(mapEl) {
  mapEl.dataset.mapState = "fallback";
  const canvas = mapEl.querySelector(".bases-map-canvas");
  const fallback = mapEl.querySelector(".bases-map-fallback");
  if (canvas) canvas.hidden = true;
  if (fallback) fallback.hidden = false;
}

async function initMapElement(mapEl) {
  if (mapEl.dataset.mapState === "loading" || mapEl.dataset.mapState === "ready") return;
  if (mapEl._glintMap) {
    mapEl._glintMap.resize();
    return;
  }
  mapEl.dataset.mapState = "loading";

  let cfg = {};
  try {
    cfg = JSON.parse(mapEl.dataset.mapConfig || "{}");
  } catch {
    cfg = {};
  }

  const canvasEl = mapEl.querySelector(".bases-map-canvas");
  const fallbackEl = mapEl.querySelector(".bases-map-fallback");
  if (!canvasEl) {
    activateFallback(mapEl);
    return;
  }

  const pins = Array.from(mapEl.querySelectorAll(".bases-map-pin-link"))
    .map((el) => ({
      el,
      card: el.nextElementSibling,
      lat: Number(el.dataset.lat),
      lng: Number(el.dataset.lng),
    }))
    .filter((p) => Number.isFinite(p.lat) && Number.isFinite(p.lng));

  let maplibregl;
  let style;
  try {
    [maplibregl, style] = await Promise.all([loadMaplibre(), resolveMapStyle(cfg, currentTheme())]);
  } catch {
    if (mapEl.isConnected) activateFallback(mapEl);
    return;
  }
  if (!mapEl.isConnected) return;

  let map;
  try {
    const options = {
      container: canvasEl,
      style,
      center: [0, 20],
      zoom: 1.5,
      attributionControl: true,
    };
    if (typeof cfg.minZoom === "number") options.minZoom = cfg.minZoom;
    if (typeof cfg.maxZoom === "number") options.maxZoom = cfg.maxZoom;
    map = new maplibregl.Map(options);
  } catch {
    activateFallback(mapEl);
    return;
  }

  mapEl._glintMap = map;
  mapEl.dataset.mapState = "ready";
  if (fallbackEl) fallbackEl.hidden = true;

  map.addControl(new maplibregl.NavigationControl({ showCompass: false }), "top-right");
  map.addControl(
    makeFitControl(() => fitPins(map, maplibregl, cfg, pins)),
    "top-right",
  );

  applyInitialCamera(map, maplibregl, cfg, pins, false);

  const offsets = computePinOffsets(pins);
  for (const pin of pins) {
    const label = pin.el.getAttribute("aria-label");
    upgradePinElement(pin.el, () => openPinCard(map, maplibregl, pin));
    new maplibregl.Marker({
      element: pin.el,
      anchor: "center",
      offset: offsets.get(pin) || [0, 0],
    })
      .setLngLat([pin.lng, pin.lat])
      .addTo(map);
    // MapLibre replaces the label with a generic "Map marker".
    pin.el.setAttribute("aria-label", label);
  }

  map.on("movestart", closeActivePopovers);
  map.on("zoomstart", closeActivePopovers);

  const onThemeChange = async () => {
    const theme = currentTheme();
    const nextStyle = await resolveMapStyle(cfg, theme);
    if (mapEl._glintMap !== map || theme !== currentTheme()) return;
    try {
      map.setStyle(nextStyle);
    } catch {
      // Ignore style swap errors on detached maps.
    }
  };
  document.addEventListener("themechange", onThemeChange);
  const observer = typeof ResizeObserver === "function" && mapEl.closest("[data-glint-base-map]")
    ? new ResizeObserver(() => {
        if (mapEl.clientWidth && mapEl.clientHeight) map.resize();
      })
    : null;
  observer?.observe(mapEl);
  const dispose = () => {
    observer?.disconnect();
    document.removeEventListener("themechange", onThemeChange);
    closeActivePopovers();
    try {
      map.remove();
    } catch {
      // Ignore teardown errors.
    }
    mapEl._glintMap = null;
    delete mapEl.dataset.mapState;
  };
  const preview = mapEl.closest(".preview-inner");
  if (preview) preview.addEventListener("glint:preview-remove", dispose, { once: true });
  else window.addCleanup?.(dispose);
}

function initActiveMaps(root = document) {
  for (const mapEl of root.querySelectorAll(".glint-bases .bases-view.is-active .bases-map")) {
    if (mapEl._glintMap) {
      mapEl._glintMap.resize();
    } else {
      initMapElement(mapEl);
    }
  }
}

// The link covers its whole card, so a preview on plain hover would hide the content.
let hoveredCard;
document.addEventListener("mouseenter", (event) => {
  if (!(event.target instanceof Element) || !event.target.matches(".glint-bases a.bases-card-link")) return;
  hoveredCard = { link: event.target, clientX: event.clientX, clientY: event.clientY };
  event.target.dataset.noPopover = String(!event.ctrlKey && !event.metaKey);
}, true);
document.addEventListener("keydown", (event) => {
  if (event.repeat || !["Control", "Meta"].includes(event.key) || !hoveredCard?.link.matches(":hover")) return;
  const { link, clientX, clientY } = hoveredCard;
  link.dispatchEvent(new MouseEvent("mouseenter", { clientX, clientY, ctrlKey: true }));
});

const scrollAreas = ".glint-bases-table-scroll, .bases-board-wrapper";

function markOverflow(area) {
  const left = Math.abs(area.scrollLeft);
  const right = area.scrollWidth - area.clientWidth - left;
  const [before, after] = getComputedStyle(area).direction === "rtl" ? ["right", "left"] : ["left", "right"];
  const sides = [left > 1 && before, right > 1 && after].filter(Boolean).join(" ");
  if (sides) area.dataset.overflow = sides;
  else delete area.dataset.overflow;
}

const overflowObserver = new ResizeObserver((entries) => {
  for (const { target } of entries) markOverflow(target.matches(scrollAreas) ? target : target.parentElement);
});

function watchOverflow() {
  overflowObserver.disconnect();
  for (const area of document.querySelectorAll(scrollAreas)) {
    overflowObserver.observe(area);
    if (area.firstElementChild) overflowObserver.observe(area.firstElementChild);
  }
}

document.addEventListener("scroll", (event) => {
  if (event.target instanceof Element && event.target.matches(scrollAreas)) markOverflow(event.target);
}, true);
document.addEventListener("glint:preview-add", ({ target }) => {
  initActiveMaps(target);
  watchOverflow();
});
document.addEventListener("nav", watchOverflow);
document.addEventListener("render", watchOverflow);
watchOverflow();

document.addEventListener("change", (event) => {
  const control = event.target;
  const base = control.closest(".glint-bases");
  if (!base) return;
  if (control.matches("[data-base-picker]")) {
    for (const panel of base.querySelectorAll(".bases-view")) {
      panel.classList.toggle("is-active", panel.dataset.viewIndex === control.value);
    }
    for (const tools of base.querySelectorAll("[data-base-tools]")) {
      tools.hidden = tools.dataset.baseTools !== control.value;
    }
    initActiveMaps(base);
  } else if (control.matches("[data-base-sort]")) {
    sortResults(base.querySelector(".bases-view.is-active"), Number(control.value));
  }
});

const SORT_ICONS = {
  none: "M21 16l-4 4-4-4M17 20V4M3 8l4-4 4 4M7 4v16",
  ascending: "M5 12l7-7 7 7M12 19V5",
  descending: "M19 12l-7 7-7-7M12 5v14",
};

document.addEventListener("click", (event) => {
  const button = event.target.closest(".glint-bases [data-base-column]");
  if (!button) return;
  const header = button.closest("th");
  const panel = button.closest(".bases-view");
  const previous = header.getAttribute("aria-sort");
  const direction = previous === "ascending" ? "descending" : previous ? null : "ascending";
  const active = panel.querySelector("th[aria-sort]");
  if (active) {
    active.removeAttribute("aria-sort");
    active.querySelector("button path").setAttribute("d", SORT_ICONS.none);
  }
  if (direction) {
    header.setAttribute("aria-sort", direction);
    button.querySelector("path").setAttribute("d", SORT_ICONS[direction]);
  }
  sortResults(panel, direction ? Number(button.dataset.baseColumn) * 2 + (direction === "ascending" ? 1 : 2) : 0);
});

document.addEventListener("nav", () => initActiveMaps(document));
document.addEventListener("render", () => initActiveMaps(document));
if (document.readyState !== "loading") {
  initActiveMaps(document);
}

// Canvas registers its own sidebar handler. A standalone Bases map uses the same frame.
document.addEventListener("click", (event) => {
  if (!(event.target instanceof Element)) return;
  const toggle = event.target.closest(".canvas-sidebar-toggle");
  const frame = toggle?.closest('.page[data-frame="canvas"]');
  if (!frame?.querySelector(".canvas-stage > [data-glint-base-map]")) return;
  toggle.setAttribute("aria-expanded", String(frame.classList.toggle("canvas-sidebar-open")));
});
