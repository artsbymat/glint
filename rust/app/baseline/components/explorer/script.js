/*!
MIT License

Copyright (c) 2021 jackyzha0

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

Copyright (c) 2015, Dan Flettre <fletd01@yahoo.com>

Permission to use, copy, modify, and/or distribute this software for any purpose with or without fee is hereby granted, provided that the above copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
*/
var ge = Object.defineProperty;
var Ce = (e, u, t) =>
  u in e
    ? ge(e, u, { enumerable: !0, configurable: !0, writable: !0, value: t })
    : (e[u] = t);
var B = (e, u, t) => Ce(e, typeof u != "symbol" ? u + "" : u, t);
var _e = Object.hasOwnProperty;
function C(e) {
  let u = _(Ae(e, "index"), !0);
  return u.length === 0 ? "/" : u;
}
function x(e, u) {
  e = _(e);
  let t = he(e),
    n = e.replace(new RegExp(t + "$"), ""),
    r = u || [".md", ".html", void 0].includes(t) ? "" : t,
    o = be(n);
  M(o, "_index") && (o = o.replace(/_index$/, "index"));
  let i = o.split("/");
  return (
    i.length >= 2 &&
      i[i.length - 1] === i[i.length - 2] &&
      ((i[i.length - 1] = "index"), (o = i.join("/"))),
    o + (r ?? "")
  );
}
function pe() {
  return typeof document > "u" ? "" : (document.body?.dataset?.basepath ?? "");
}
function N(e, u) {
  let t = u ?? pe(),
    n = e.startsWith("/") ? e : "/" + e;
  return t + n;
}
function M(e, u) {
  return e === u || e.endsWith("/" + u);
}
function Ae(e, u) {
  return (M(e, u) && (e = e.slice(0, -u.length)), e);
}
function _(e, u) {
  return (
    e.startsWith("/") && (e = e.substring(1)),
    !u && e.endsWith("/") && (e = e.slice(0, -1)),
    e
  );
}
function he(e) {
  return e.match(/\.[A-Za-z0-9]+$/)?.[0];
}
var me = Symbol.for("@quartz-community/utils/slugOptions");
function Be() {
  return globalThis[me] ?? {};
}
var $ = {
    ł: "l",
    Ł: "L",
    ø: "o",
    Ø: "O",
    đ: "d",
    Đ: "D",
    ð: "d",
    Ð: "D",
    ħ: "h",
    Ħ: "H",
    ŧ: "t",
    Ŧ: "T",
    ŀ: "l",
    Ŀ: "L",
    ı: "i",
    ƚ: "l",
    ƀ: "b",
    ɨ: "i",
    ʉ: "u",
    ß: "ss",
    "\u1E9E": "SS",
    æ: "ae",
    Æ: "AE",
    œ: "oe",
    Œ: "OE",
    þ: "th",
    Þ: "Th",
  },
  Se = new RegExp(`[${Object.keys($).join("")}]`, "gu"),
  ye = /(\p{Script=Latin})\p{M}+/gu;
function xe(e) {
  return e
    .normalize("NFD")
    .replace(ye, "$1")
    .replace(Se, (u) => $[u] ?? u)
    .normalize("NFC");
}
function ve(e) {
  let u = e.normalize("NFC");
  return (Be().stripDiacritics ? xe(u) : u)
    .split("/")
    .map((t) =>
      t
        .replace(/\s/g, "-")
        .replace(/&/g, "-and-")
        .replace(/%/g, "-percent")
        .replace(/\?/g, "")
        .replace(/#/g, "")
        .replace(/[<>:"|*]/g, "")
        .toLowerCase(),
    )
    .join("/")
    .replace(/\/$/, "");
}
function be(e) {
  return ve(e);
}
var w = ["filter", "map", "sort"];
function Te(e) {
  if (!Array.isArray(e) || e.length === 0) return w;
  let u = e.filter((t) => {
    let n = t === "filter" || t === "map" || t === "sort";
    return (
      n ||
        console.warn(
          `[Explorer] unknown step in "order": ${JSON.stringify(t)}`,
        ),
      n
    );
  });
  return u.length > 0 ? u : w;
}
function K(e, u, t = w) {
  for (let n of Te(t))
    n === "filter" && u.filterFn
      ? e.filter(u.filterFn)
      : n === "map" && u.mapFn
        ? e.map(u.mapFn)
        : n === "sort" && u.sortFn && e.sort(u.sortFn);
  return e;
}
var U = [{ by: "folder" }, { by: "title" }],
  G = ["folder", "title", "name", "date", "tag"];
function Ne(e) {
  if (e == null) return U;
  let u = Array.isArray(e) ? e : [e],
    t = [];
  for (let n of u) {
    let r =
        typeof n == "string" ? { by: n } : n && typeof n == "object" ? n : {},
      o = r.by ?? r.property,
      i =
        typeof r.direction == "string"
          ? r.direction.toLowerCase()
          : (r.direction ?? "asc");
    if (!G.includes(o) || (i !== "asc" && i !== "desc")) {
      console.warn(
        `[Explorer] ignoring sort rule ${JSON.stringify(n)}: "by" is one of ${G.join(", ")}; "direction" is asc or desc`,
      );
      continue;
    }
    let l = { by: o, direction: i };
    (o === "tag" && r.firstTagOnly === !0 && (l.firstTagOnly = !0), t.push(l));
  }
  return t.length > 0 ? t : U;
}
var L = new Intl.Collator(void 0, { numeric: !0, sensitivity: "base" });
function z(e) {
  return e.isFolder
    ? e.fileSegmentHint || e.slugSegment
    : (
        (typeof e.data?.filePath == "string" ? e.data.filePath : "")
          .split("/")
          .pop() ?? ""
      ).replace(/\.[^.]+$/, "") || e.slugSegment;
}
function J(e) {
  if (typeof e == "number") return Number.isFinite(e) ? e : void 0;
  if (typeof e == "string" || e instanceof Date) {
    let u = new Date(e).getTime();
    return Number.isNaN(u) ? void 0 : u;
  }
}
function we(e) {
  let u = e.data?.tags;
  if (!Array.isArray(u)) return;
  let t = u.filter((n) => typeof n == "string");
  return t.length > 0 ? t : void 0;
}
function Le(e, u) {
  for (let t = 0; t < Math.min(e.length, u.length); t++) {
    let n = L.compare(e[t], u[t]);
    if (n !== 0) return n;
  }
  return e.length - u.length;
}
function V(e, u, t, n) {
  if (e === void 0 || u === void 0)
    return e === void 0 && u === void 0 ? 0 : e === void 0 ? 1 : -1;
  let r = n(e, u);
  return t === "desc" ? -r : r;
}
function k(e) {
  let u = Ne(e),
    t = new WeakMap(),
    n = (r) => {
      if (!r.isFolder) return J(r.data?.date);
      if (r.data?.dateFromFrontmatter === !0) {
        let i = J(r.data.date);
        if (i !== void 0) return i;
      }
      if (t.has(r)) return t.get(r);
      let o;
      for (let i of r.children) {
        let l = n(i);
        l !== void 0 && (o === void 0 || l > o) && (o = l);
      }
      return (t.set(r, o), o);
    };
  return (r, o) => {
    for (let { by: i, direction: l = "asc", firstTagOnly: D } of u) {
      let s = 0;
      if (i === "folder")
        ((s = r.isFolder === o.isFolder ? 0 : r.isFolder ? -1 : 1),
          l === "desc" && (s = -s));
      else if (i === "title")
        ((s = L.compare(r.displayName || "", o.displayName || "")),
          l === "desc" && (s = -s));
      else if (i === "name")
        ((s = L.compare(z(r), z(o))), l === "desc" && (s = -s));
      else if (i === "date") s = V(n(r), n(o), l, (f, c) => f - c);
      else if (i === "tag") {
        let f = (c) => {
          let F = we(c);
          return F && D ? F.slice(0, 1) : F;
        };
        s = V(f(r), f(o), l, Le);
      }
      if (s !== 0) return s;
    }
    return 0;
  };
}
function ke(e) {
  if (typeof e != "string") return [];
  let u = e.trim().replace(/^\/+|\/+$/g, "");
  return u
    ? x(`${u}/index.md`)
        .replace(/(^|\/)index$/, "")
        .split("/")
        .filter(Boolean)
    : [];
}
function Y(e, u) {
  let t = e;
  for (let n of ke(u)) {
    let r = t.children.filter((i) => i.isFolder),
      o =
        r.find((i) => i.slugSegment === n) ??
        r.find((i) => i.slugSegment.toLowerCase() === n.toLowerCase());
    if (!o) return null;
    t = o;
  }
  return t;
}
function Z(e, u) {
  return (typeof e == "string" && e ? e : (u ?? "")).replace(/^\/+/, "");
}
function Pe(e) {
  return !!e.slug && e.filePath === `${e.slug}.md`;
}
function P(e) {
  let u = (e?.filePath ?? "").split("/").filter(Boolean);
  if (!u.length) return;
  let t = (e?.slug ?? "").split("/").filter(Boolean).length;
  return u.slice(Math.max(0, u.length - t)).join("/");
}
function Q(e) {
  let u = [e];
  for (let index = 0; index < u.length; index++) {
    let t = u[index],
      n = t.data && !Pe(t.data) ? P(t.data) : void 0;
    if (n) return n.split("/").slice(0, e.slugSegments.length).join("/");
    for (const child of t.children) u.push(child);
  }
}
var v = class e {
  constructor(u, t) {
    B(this, "children");
    B(this, "slugSegments");
    B(this, "data");
    B(this, "isFolder");
    B(this, "fileSegmentHint");
    B(this, "displayNameOverride");
    ((this.children = []),
      (this.slugSegments = u),
      (this.data = t || null),
      (this.isFolder = !1),
      (this.fileSegmentHint = null),
      (this.displayNameOverride = void 0));
  }
  get displayName() {
    return this.displayNameOverride !== void 0
      ? this.displayNameOverride
      : (this.data?.title === "index" ? void 0 : this.data?.title) ||
          this.fileSegmentHint ||
          this.slugSegment ||
          "";
  }
  set displayName(u) {
    this.displayNameOverride = u;
  }
  get slug() {
    let u = this.slugSegments.join("/");
    return this.isFolder ? u + "/index" : u;
  }
  get slugSegment() {
    return this.slugSegments[this.slugSegments.length - 1] || "";
  }
  makeChild(u, t) {
    let n = [...this.slugSegments, u[0]],
      r = new e(n, t);
    return (this.children.push(r), r);
  }
  insert(u, t) {
    if (u.length === 0) return;
    this.isFolder = !0;
    let n = u[0];
    if (u.length === 1)
      n === "index" ? this.data || (this.data = t) : this.makeChild(u, t);
    else {
      let r = this.children.find((i) => i.isFolder && i.slugSegment === n);
      r || (r = this.makeChild(u, void 0));
      let o = (t.filePath || t.slug || "").split("/");
      ((r.fileSegmentHint = o[o.length - u.length]), r.insert(u.slice(1), t));
    }
  }
  add(u) {
    let t = u.filePath ? x(u.filePath) : u.slug;
    this.insert(t.split("/"), u);
  }
  sort(u) {
    (this.children.sort(u), this.children.forEach((t) => t.sort(u)));
  }
  filter(u) {
    ((this.children = this.children.filter(u)),
      this.children.forEach((t) => t.filter(u)));
  }
  map(u) {
    (u(this), this.children.forEach((t) => t.map(u)));
  }
  static fromEntries(u) {
    let t = new e([], void 0);
    return (u.forEach(([, n]) => t.add(n)), t);
  }
};
function X(e, u, t) {
  return e ? (e === u ? !0 : C(e) === t) : !1;
}
function ue(e, u) {
  if (!u) return u;
  let t = C(u);
  for (let [, n] of e)
    if (X(n.slug, u, t)) return n.filePath ? x(n.filePath) : n.slug;
  return u;
}
function te(e, u, t = u) {
  let n = new Set();
  if (!u) return n;
  let r = C(u),
    o = (D) => {
      let s = X(D.data?.slug, u, r);
      if (!D.isFolder) return s;
      for (let f of D.children) o(f) && (s = !0);
      return (s && D.slugSegments.length > 0 && n.add(D), s);
    };
  if (o(e) || !t) return n;
  let i = C(t),
    l = (D) => {
      if (D.isFolder) {
        if (D.slugSegments.length > 0) {
          let s = C(D.slug);
          s && s !== "/" && i.startsWith(s) && n.add(D);
        }
        for (let s of D.children) l(s);
      }
    };
  return (l(e), n);
}
var b = "fileTree";
function O(e) {
  return {
    folderDefaultState: e.collapsed === "open" ? "open" : "collapsed",
    useSavedState: e.savestate !== "false",
  };
}
function R(e, u) {
  let t = new Map();
  if (!u || !e) return t;
  let n;
  try {
    n = JSON.parse(e);
  } catch {
    return t;
  }
  if (!Array.isArray(n)) return t;
  for (let r of n)
    r &&
      typeof r.path == "string" &&
      typeof r.collapsed == "boolean" &&
      t.set(r.path, r.collapsed);
  return t;
}
function ne(e, u, t) {
  return e.get(u) ?? t === "collapsed";
}
function re(e, u, t, n) {
  if (!u) return null;
  let r = R(e, !0);
  r.set(t, n);
  let o = Array.from(r, ([i, l]) => ({ path: i, collapsed: l }));
  return JSON.stringify(o);
}
var H = "explorerScrollTop";
function Oe(e) {
  let u = getComputedStyle(e).overflowY;
  return (
    (u === "auto" || u === "scroll" || u === "overlay") &&
    e.scrollHeight > e.clientHeight + 1
  );
}
function oe(e) {
  for (let u = e; u && u !== document.body && u !== document.documentElement;) {
    if (Oe(u)) return u;
    u = u.parentElement;
  }
  return null;
}
function W(list) {
  let end = list.querySelector(":scope > .overflow-end");
  if (!end) {
    end = document.createElement("li");
    end.className = "overflow-end";
  }
  list.replaceChildren(end);
  return end;
}
function q(e) {
  return e.map((u) => (u ? (oe(u)?.scrollTop ?? null) : null));
}
function Re(e) {
  if (e === null) return [];
  try {
    let u = JSON.parse(e);
    if (typeof u == "number") return [u];
    if (Array.isArray(u))
      return u.map((t) => (typeof t == "number" ? t : null));
  } catch {}
  return [];
}
function ie(e) {
  try {
    sessionStorage.setItem(H, JSON.stringify(q(e)));
  } catch {}
}
function le() {
  try {
    let e = sessionStorage.getItem(H);
    return (sessionStorage.removeItem(H), Re(e));
  } catch {
    return [];
  }
}
function se(e, u) {
  let t = oe(e);
  if (!t) return;
  if (typeof u == "number") {
    t.scrollTop = u;
    return;
  }
  let n = e.querySelector(".active");
  if (!n) return;
  let r = t.getBoundingClientRect(),
    o = n.getBoundingClientRect();
  (o.top >= r.top && o.bottom <= r.bottom) ||
    (t.scrollTop += o.top - r.top - t.clientHeight / 3);
}
function He(e) {
  return typeof Element > "u" || typeof getComputedStyle != "function"
    ? ""
    : e instanceof Element
      ? getComputedStyle(e).display
      : "";
}
function I(e, u) {
  for (let t of Array.from(e.querySelectorAll(".explorer-toggle")))
    t.setAttribute("aria-expanded", u ? "true" : "false");
}
function De(e, u, t = He) {
  let n = e.querySelector(".mobile-explorer");
  if (!n) return;
  let r = e.querySelector(".explorer-content"),
    o =
      r?.style && r.style.display !== "none" && t(r) === "none"
        ? r.style
        : null,
    i = o ? o.display : "";
  o && (o.display = "none");
  try {
    (n.classList.remove("hide-until-loaded"),
      n.checkVisibility &&
        n.checkVisibility() &&
        (e.classList.add("collapsed"),
        I(e, !1),
        u.classList.remove("mobile-no-scroll")));
  } finally {
    o && (o.display = i);
  }
}
var We = (e) => e.slugSegment !== "tags";
async function prepareTree(e, u) {
  try {
    let n = await fetchData;
    if (!n) return (console.error("[Explorer] No data received"), null);
    let r = n.content || n,
      o = Object.entries(r);
    if (o.length === 0)
      return (console.warn("[Explorer] No content entries found"), null);
    let l = Y(v.fromEntries(o), u);
    if (!l)
      return (
        console.warn(`[Explorer] rootFolder "${u}": no such folder`),
        null
      );
    let D = k(void 0),
      s = We,
      f = null,
      c;
    if (e)
      try {
        let F = JSON.parse(e);
        ((c = F.order),
          (D = k(F.sort)),
          F.sortFn &&
            (D = new Function("a", "b", "return (" + F.sortFn + ")(a, b)")),
          F.filterFn &&
            (s = new Function("node", "return (" + F.filterFn + ")(node)")),
          F.mapFn && (f = new Function("node", "(" + F.mapFn + ")(node)")));
      } catch (F) {
        console.error("Error parsing data functions:", F);
      }
    return {
      trie: K(l, { sortFn: D, filterFn: s, mapFn: f }, c),
      entries: o,
    };
  } catch (n) {
    return (console.error("Error building file trie:", n), null);
  }
}
const trees = new Map();
const folderContents = new WeakMap();
const boundExplorers = new WeakSet();
const explorerViews = new WeakMap();
const preservedExplorers = new WeakSet();

function explorerTree(options, root) {
  const key = JSON.stringify([options, root]);
  if (!trees.has(key)) trees.set(key, prepareTree(options, root));
  return trees.get(key);
}

document.addEventListener("content-index-updated", () => trees.clear());

// Give input and paint a chance to run while listing large open folders.
async function renderRows(rows, isCurrent) {
  let deadline = performance.now() + 8;
  for (const row of rows) {
    if (!isCurrent()) return;
    row();
    if (performance.now() >= deadline) {
      await (globalThis.scheduler?.yield?.() ?? new Promise(resolve => setTimeout(resolve, 0)));
      deadline = performance.now() + 8;
    }
  }
}

function ce(e) {
  let u = e?.nextElementSibling,
    t = e?.parentElement;
  if (!u || !t) return;
  let n = !u.classList.contains("open");
  (t.classList.toggle("is-collapsed", n),
    e.querySelector(".folder-icon")?.classList.toggle("is-collapsed", n));
}
function j(e) {
  let u = e?.nextElementSibling;
  if (!u) return;
  (u.classList.toggle("open"), ce(e));
  if (u.classList.contains("open")) folderContents.get(e)?.();
  let t = !u.classList.contains("open"),
    n = e.dataset.folderpath,
    { useSavedState: r } = O(e.closest(".explorer")?.dataset ?? {});
  try {
    let o = re(localStorage.getItem(b), r, n, t);
    o !== null && localStorage.setItem(b, o);
  } catch (o) {
    console.error("[Explorer] Error saving folder state:", o);
  }
}
function Ie(e) {
  let u = e.querySelector(".folder-icon");
  if (!u || u.getClientRects().length === 0) return !0;
  let t = u.querySelector("svg");
  if (getComputedStyle(u).visibility === "hidden") return !0;
  let r =
      t &&
      t.getClientRects().length > 0 &&
      getComputedStyle(t).visibility !== "hidden",
    o = getComputedStyle(u, "::before"),
    i =
      o.content !== "none" &&
      o.content !== "normal" &&
      o.content !== '"\u200B"';
  if (!r && !i) return !0;
  let l = u.getBoundingClientRect(),
    D = document.elementFromPoint(l.x + l.width / 2, l.y + l.height / 2);
  return !!D && !u.contains(D) && e.contains(D);
}
var Fe = 0;
function* explorerRows(nodes, append, context, parentPath = "") {
  const { behavior, state, templates, folders, links, isCurrent } = context;
  if (!templates.folder || !templates.file) return;
  for (const node of nodes) {
    let openChildren;
    yield () => {
      const path = parentPath ? parentPath + "/" + node.slugSegment : node.slugSegment;
      if (node.isFolder) {
        const row = templates.folder.content.cloneNode(true);
        const folder = row.querySelector(".folder-container");
        const button = row.querySelector(".folder-button");
        const title = row.querySelector(".folder-title");
        const outer = row.querySelector(".folder-outer");
        const content = row.querySelector(".content");
        if (title) title.textContent = node.displayName || node.slugSegment;
        if (folder) {
          folder.dataset.folderpath = node.slug;
          folder.dataset.path = Q(node) ?? path;
          folders.set(node, folder);
        }
        if (behavior === "link" && button) {
          const link = document.createElement("a");
          link.className = button.className;
          link.href = N(C(node.slug) || "");
          if (title) link.appendChild(title);
          else link.textContent = node.displayName || node.slugSegment;
          button.replaceWith(link);
        }
        const open = !ne(state.states, node.slug, state.folderDefaultState) || context.activeFolders.has(node);
        if (open) outer?.classList.add("open");
        ce(folder);
        append(row);
        if (content && node.children.length) {
          const children = () => explorerRows(node.children, row => content.appendChild(row), context, path);
          if (open) openChildren = children;
          else if (folder) {
            folderContents.set(folder, () => {
              folderContents.delete(folder);
              void renderRows(children(), () => isCurrent() && folder.isConnected);
            });
          }
        }
      } else if (node.data) {
        const row = templates.file.content.cloneNode(true);
        const link = row.querySelector("a");
        if (link) {
          link.href = N(node.data.slug);
          const originalPath = P(node.data);
          if (originalPath) link.dataset.path = originalPath;
          const title = link.querySelector(".nav-file-title-content") ?? link;
          title.textContent = node.displayName || node.slugSegment;
          const slug = C(node.data.slug);
          if (!links.has(slug)) links.set(slug, []);
          links.get(slug).push(link);
          if (slug === C(context.slug)) link.classList.add("active", "is-active");
        }
        append(row);
      }
    };
    if (openChildren) yield* openChildren();
  }
}

function bindExplorer(explorer) {
  if (boundExplorers.has(explorer)) return;
  boundExplorers.add(explorer);
  // The SPA morph can retain this panel when the destination renders the same explorer.
  explorer.glintPreserve = incoming => {
    const compatible =
      incoming.matches("div.explorer") &&
      incoming.querySelector(".explorer-ul")?.id === explorer.querySelector(".explorer-ul")?.id &&
      Object.keys(incoming.dataset).length === Object.keys(explorer.dataset).length &&
      Object.entries(incoming.dataset).every(([key, value]) => explorer.dataset[key] === value) &&
      [".template-folder", ".template-file"].every(selector =>
        incoming.querySelector(selector)?.innerHTML === explorer.querySelector(selector)?.innerHTML
      );
    if (compatible) preservedExplorers.add(explorer);
    return compatible;
  };
  explorer.addEventListener("click", event => {
    const target = event.target;
    if (!(target instanceof Element)) return;
    if (target.closest(".explorer-toggle")) {
      const collapsed = explorer.classList.toggle("collapsed");
      I(explorer, !collapsed);
      document.documentElement.classList.toggle("mobile-no-scroll", !collapsed);
      return;
    }
    const folder = target.closest(".folder-container");
    if (!folder) return;
    const icon = target.closest(".folder-icon");
    const button = target.closest(".folder-button");
    if (icon) event.preventDefault();
    else if (!(button && (explorer.dataset.behavior || "collapse") !== "link")) {
      if ((target.closest("a.folder-button") && !Ie(folder)) ||
          event.ctrlKey || event.metaKey || event.shiftKey) return;
      event.preventDefault();
    }
    event.stopPropagation();
    j(folder);
  });
}

function updateExplorer(view, slug) {
  if (slug === view.slug) return;
  for (const link of view.links.get(C(view.slug)) ?? []) link.classList.remove("active", "is-active");
  view.slug = slug;
  view.activeFolders = te(view.tree.trie, slug, ue(view.tree.entries, slug));
  for (const folder of view.activeFolders) {
    const row = view.folders.get(folder);
    if (!row) continue;
    row.nextElementSibling?.classList.add("open");
    ce(row);
    folderContents.get(row)?.();
  }
  for (const link of view.links.get(C(slug)) ?? []) link.classList.add("active", "is-active");
}

async function de(e) {
  let u = ++Fe;
  try {
    let t = Z(e.detail?.url, document.body?.dataset?.slug),
      n = document.querySelectorAll("div.explorer"),
      r =
        e.type === "render"
          ? q(Array.from(n, (i) => i.querySelector(".explorer-ul")))
          : le(),
      o = null;
    try {
      o = localStorage.getItem(b);
    } catch (i) {
      console.error("[Explorer] Error loading saved state:", i);
    }
    for (let [i, l] of Array.from(n).entries()) {
      let D = l.querySelector(".explorer-ul");
      if (!D) {
        console.warn("[Explorer] No explorer-ul found");
        continue;
      }
      bindExplorer(l);
      const existing = explorerViews.get(D);
      const preserved = preservedExplorers.delete(l);
      if (e.type === "nav" && preserved && existing) {
        updateExplorer(existing, t);
        continue;
      }
      explorerViews.delete(D);
      const end = W(D);
      if (e.type === "nav") De(l, document.documentElement);
      const { folderDefaultState, useSavedState } = O(l.dataset);
      const tree = await explorerTree(l.dataset.dataFns, l.dataset.rootFolder);
      if (u !== Fe || !D.isConnected) return;
      if (tree?.trie.children.length) {
        const context = {
          slug: t,
          behavior: l.dataset.behavior || "collapse",
          state: { states: R(o, useSavedState), folderDefaultState },
          templates: {
            folder: l.querySelector("template.template-folder"),
            file: l.querySelector("template.template-file"),
          },
          tree,
          folders: new Map(),
          links: new Map(),
          activeFolders: te(tree.trie, t, ue(tree.entries, t)),
          isCurrent: () => explorerViews.get(D) === context && D.isConnected,
        };
        explorerViews.set(D, context);
        await renderRows(explorerRows(tree.trie.children, row => end.before(row), context), context.isCurrent);
        if (context.isCurrent() && u === Fe) se(D, r[i]);
      } else console.warn("[Explorer] No trie or empty children");
    }
  } catch (t) {
    console.error("[Explorer] Fatal error in nav handler:", t);
  }
}
document.addEventListener("nav", de);
document.addEventListener("render", de);
document.addEventListener("prenav", () => {
  Fe++;
  const lists = Array.from(document.querySelectorAll("div.explorer .explorer-ul"));
  ie(lists);
});

document.addEventListener("nav", (e) => {
  const ul = document.getElementById("explorer-list-0");
  if (!ul) return;

  const end = ul.querySelector(".overflow-end");
  if (!end) return;

  const scrollContainer = ul.parentElement;
  const observer = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        const parentUl = entry.target.parentElement;
        if (!parentUl) return;
        if (entry.isIntersecting) {
          parentUl.classList.remove("gradient-active");
        } else {
          parentUl.classList.add("gradient-active");
        }
      }
    },
    scrollContainer ? { root: scrollContainer } : undefined,
  );

  observer.observe(end);
  window.addCleanup(() => observer.disconnect());
});
