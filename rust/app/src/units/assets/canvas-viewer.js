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
function mount(board) {
  const viewport = board.querySelector(":scope > .canvas-viewport")
  if (!viewport || board.dataset.initialized === "true") return
  const preview = board.closest(".preview-inner")
  const page = board.matches(".canvas-stage > .canvas-page > .canvas-container")
  const alias = board
    .closest(".transclude")
    ?.dataset.embedAlias?.toLowerCase()
    .split(/[|\s]+/)
  const interactive =
    page ||
    preview !== null ||
    alias?.includes("interactive") ||
    (!alias?.includes("static") && board.dataset.enableInteraction !== "false")
  board.dataset.initialized = "true"
  board.dataset.interactive = String(interactive)
  board.toggleAttribute("data-viewer-embed", !page && !preview)
  const key = "glint:canvas:" + location.pathname
  const min = Number(board.dataset.minZoom) || 0.1
  const max = Number(board.dataset.maxZoom) || 5
  const width = parseFloat(viewport.style.width)
  const height = parseFloat(viewport.style.height)
  const fitScale = () => 0.9 * Math.min(board.clientWidth / width, board.clientHeight / height, 1)
  const clamp = (value) => {
    const lower = preview ? Math.min(min, fitScale() || min) : min
    return Math.min(max, Math.max(lower, value))
  }
  const home = () => {
    const scale = clamp(fitScale() * (preview ? 1 : Number(board.dataset.initialZoom) || 1))
    return [(board.clientWidth - width * scale) / 2, (board.clientHeight - height * scale) / 2, scale]
  }
  const events = new AbortController()
  const { signal } = events
  let tools, view, fitted
  const write = (_, next) => {
    const [x, y, scale] = next
    view = next
    viewport.style.transform = `translate(${x}px, ${y}px) scale(${scale})`
    tools?.update()
    fitted = home().every((v, i) => Math.abs(v - view[i]) < 0.001)
    if (page)
      try {
        if (fitted) sessionStorage.removeItem(key)
        else sessionStorage.setItem(key, JSON.stringify(view))
      } catch {}
  }
  let start = home()
  if (page)
    try {
      const saved = JSON.parse(sessionStorage.getItem(key))
      if (
        Array.isArray(saved) &&
        saved.length === 3 &&
        saved.every(Number.isFinite) &&
        saved[2] === clamp(saved[2])
      )
        start = saved
    } catch {}
  write(board, start)
  const observer = new ResizeObserver(() => {
    if (fitted) write(board, home())
  })
  observer.observe(board)
  if (interactive) {
    board.tabIndex = 0
    const bar =
      board.querySelector(":scope > .canvas-controls") ?? board.appendChild(document.createElement("div"))
    bar.classList.add("canvas-controls")
    tools = viewer(
      board,
      bar,
      {
        page: page || preview !== null,
        root: board,
        surface: () => board,
        read: () => view,
        write,
        home,
        scale: () => view[2],
        label: (s) => s,
        enlarge: board.requestFullscreen && (() => board.requestFullscreen()),
        transform(_, factor, anchor, dx, dy) {
          const [x, y, current] = view
          const scale = clamp(current * factor)
          const bounds = board.getBoundingClientRect()
          const a = anchor ? anchor.clientX - bounds.left : bounds.width / 2
          const b = anchor ? anchor.clientY - bounds.top : bounds.height / 2
          return [a + ((x - a) * scale) / current + dx, b + ((y - b) * scale) / current + dy, scale]
        },
      },
      signal,
    )
    bar.querySelector(".canvas-zoom-group:empty")?.remove()
    board.addEventListener(
      "click",
      (e) => {
        if (!e.target.closest("a,button,input,textarea,select") && !board.matches(":focus-within"))
          board.focus({ preventScroll: true })
      },
      { signal },
    )
  }
  if (page) {
    const frame = board.closest(".page")
    frame?.querySelector(".canvas-sidebar-toggle")?.addEventListener(
      "click",
      (e) => {
        e.currentTarget.setAttribute("aria-expanded", String(frame.classList.toggle("canvas-sidebar-open")))
      },
      { signal },
    )
  }
  for (const iframe of board.querySelectorAll(".canvas-iframe-wrapper iframe")) {
    iframe.addEventListener(
      "error",
      () => {
        const fallback = iframe.parentElement.querySelector(".canvas-iframe-fallback")
        if (fallback) {
          iframe.style.display = "none"
          fallback.style.display = "flex"
        }
      },
      { signal },
    )
  }
  const dispose = () => {
    events.abort()
    observer.disconnect()
    board.dataset.initialized = "false"
  }
  if (preview) {
    preview.addEventListener("canvas-preview-remove", dispose, { once: true, signal })
    document.addEventListener("nav", dispose, { once: true, signal, capture: true })
  } else window.addCleanup?.(dispose)
}
// Search replaces the preview without triggering page navigation.
const previews = new MutationObserver((records) => {
  for (const { addedNodes, removedNodes } of records) {
    for (const node of removedNodes) {
      if (node.matches?.(".preview-inner")) node.dispatchEvent(new Event("canvas-preview-remove"))
    }
    for (const node of addedNodes) {
      if (node.isConnected && node.matches?.(".preview-inner")) {
        node.querySelectorAll(".canvas-container").forEach(mount)
      }
    }
  }
})
for (const event of ["nav", "render"])
  document.addEventListener(event, () => {
    previews.disconnect()
    document.querySelectorAll(".search-space").forEach((panel) => {
      previews.observe(panel, { childList: true, subtree: true })
    })
    document.querySelectorAll(".canvas-container").forEach(mount)
  })
