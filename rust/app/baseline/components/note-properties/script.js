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
function f(e, i) {
  let n = [];
  for (let t of [...e].sort((r, o) => r.top - o.top)) {
    let r = n[n.length - 1],
      o = r ? Math.max(...r.map((l) => l.bottom)) : -1 / 0;
    r && t.top < o - 1 ? r.push(t) : n.push([t]);
  }
  if (n.length <= i) return;
  let s = Math.min(...n[i].map((t) => t.top));
  return Math.max(
    ...n[i - 1].map((t) =>
      t.pillBottom !== void 0 && t.pillBottom <= s + 1
        ? t.pillBottom
        : t.bottom,
    ),
  );
}
function g(e, i) {
  let n =
      e.getBoundingClientRect().top +
      (parseFloat(i.borderTopWidth) || 0) +
      (parseFloat(i.paddingTop) || 0) -
      e.scrollTop,
    s = [],
    t = document.createRange(),
    r = document.createTreeWalker(e, NodeFilter.SHOW_TEXT);
  for (let o = r.nextNode(); o; o = r.nextNode()) {
    if (!o.textContent?.trim()) continue;
    let l = o.parentElement?.closest(".multi-select-pill"),
      u = l ? l.getBoundingClientRect().bottom - n : void 0;
    t.selectNodeContents(o);
    for (let c of Array.from(t.getClientRects()))
      c.height !== 0 &&
        s.push({ top: c.top - n, bottom: c.bottom - n, pillBottom: u });
  }
  return s;
}
function h(e, i) {
  let n = getComputedStyle(e),
    s =
      n.boxSizing === "border-box"
        ? ["paddingTop", "paddingBottom", "borderTopWidth", "borderBottomWidth"]
            .map((t) => parseFloat(n[t]) || 0)
            .reduce((t, r) => t + r, 0)
        : 0;
  for (let t = 0; t < 2; t++) {
    let r = e.clientWidth,
      o = f(g(e, n), i);
    if (
      ((e.style.maxHeight = o === void 0 ? "none" : `${Math.ceil(o + s)}px`),
      e.clientWidth === r)
    )
      break;
  }
}
function d(e) {
  (e.classList.toggle("has-more-above", e.scrollTop > 1),
    e.classList.toggle(
      "has-more-below",
      e.scrollHeight - e.clientHeight - e.scrollTop > 1,
    ));
}
function a(e) {
  if (!e.classList.contains("has-max-value-height")) return () => {};
  let i = Array.from(e.querySelectorAll(".note-properties-value")),
    n = Number(e.dataset.maxValueLines) || void 0,
    s = () => {
      if (e.open) for (let o of i) (n && h(o, n), d(o));
    },
    t = (o) => d(o.currentTarget);
  for (let o of i) o.addEventListener("scroll", t, { passive: !0 });
  e.addEventListener("toggle", s);
  let r = typeof ResizeObserver > "u" ? void 0 : new ResizeObserver(s);
  return (
    r?.observe(e),
    s(),
    document.fonts?.ready.then(s),
    () => {
      for (let o of i) o.removeEventListener("scroll", t);
      (e.removeEventListener("toggle", s), r?.disconnect());
    }
  );
}
var p = "note-properties-collapsed";
function m() {
  let e = document.querySelector("details.note-properties");
  if (!e) return;
  let i = () => e.classList.toggle("is-collapsed", !e.open),
    n = localStorage.getItem(p);
  if (n !== null) {
    let r = n === "true";
    e.open = !r;
  }
  i();
  let s = () => {
    (i(), localStorage.setItem(p, String(!e.open)));
  };
  e.addEventListener("toggle", s);
  let t = a(e);
  typeof window < "u" &&
    window.addCleanup &&
    window.addCleanup(() => {
      (e.removeEventListener("toggle", s), t());
    });
}
document.addEventListener("nav", () => {
  m();
});
document.addEventListener("render", () => {
  m();
});
