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
var s = window.matchMedia("(prefers-color-scheme: light)").matches
    ? "light"
    : "dark",
  r = localStorage.getItem("theme") ?? s;
document.documentElement.setAttribute("saved-theme", r);
var n = (e) => {
    (document.body?.classList.remove("theme-dark", "theme-light"),
      document.body?.classList.add(`theme-${e}`));
  },
  a = (e) => {
    let t = new CustomEvent("themechange", { detail: { theme: e } });
    document.dispatchEvent(t);
  },
  m = () => {
    let e =
      document.documentElement.getAttribute("saved-theme") === "dark"
        ? "light"
        : "dark";
    (document.documentElement.setAttribute("saved-theme", e),
      localStorage.setItem("theme", e),
      n(e),
      a(e));
  },
  o = (e) => {
    let t = e.matches ? "dark" : "light";
    (document.documentElement.setAttribute("saved-theme", t),
      localStorage.setItem("theme", t),
      n(t),
      a(t));
  },
  c = () => {
    let e = document.documentElement.getAttribute("saved-theme") ?? "light";
    n(e);
    for (let d of document.getElementsByClassName("darkmode"))
      (d.addEventListener("click", m),
        window.addCleanup(() => d.removeEventListener("click", m)));
    let t = window.matchMedia("(prefers-color-scheme: dark)");
    (t.addEventListener("change", o),
      window.addCleanup(() => t.removeEventListener("change", o)));
  };
document.addEventListener("nav", c);
document.addEventListener("render", c);
