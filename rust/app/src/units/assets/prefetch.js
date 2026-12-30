const viewport = __VIEWPORT__
const spa = __SPA__
const cache = new Map()
const pending = new Map()
const queue = new Set()
let observer, timer

function key(url) {
  const target = new URL(url, location.href)
  target.hash = ""
  return target.href
}

function saving() {
  const connection = navigator.connection
  return connection?.saveData || /(^|-)2g$/.test(connection?.effectiveType)
}

function candidate(link) {
  if (!link || saving() || link.matches("[download],[data-router-ignore],[data-no-prefetch]") ||
      (link.target && link.target !== "_self")) return
  let url
  try { url = new URL(link.href) } catch { return }
  const root = window.glintStaticUrl ? new URL("..", window.glintStaticUrl).pathname : "/"
  if (url.origin !== location.origin || !/^https?:$/.test(url.protocol) ||
      !url.pathname.startsWith(root) || key(url) === key(location.href) ||
      (/\.\w+$/.test(url.pathname) && !/\.html?$/i.test(url.pathname))) return
  return key(url)
}

async function read(url, signal) {
  try {
    const response = await fetch(url, { signal, priority: "low", redirect: "error", mode: "same-origin" })
    const contentType = response.headers.get("content-type")
    if (!response.ok || !contentType?.startsWith("text/html")) return
    const text = await response.text()
    // Leave alias redirects to the ordinary SPA resolver.
    if (/<link rel="canonical" href="[^"]*">/.test(text)) return
    return { url: response.url, contentType, text }
  } catch { return }
}

function drain() {
  while (!saving() && pending.size < 2 && queue.size) {
    const [url] = queue
    queue.delete(url)
    const controller = new AbortController()
    const job = { controller }
    pending.set(url, job)
    job.page = read(url, controller.signal).then(page => {
      if (page && spa && !controller.signal.aborted) {
        cache.set(url, { page, expires: Date.now() + 300000 })
        if (cache.size > 40) cache.delete(cache.keys().next().value)
      }
      return page
    }).finally(() => {
      pending.delete(url)
      drain()
    })
  }
}

function schedule(link, urgent = true) {
  const url = candidate(link)
  if (!url || pending.has(url) || cache.get(url)?.expires > Date.now()) return
  if (urgent) queue.clear()
  if (queue.size < 30) queue.add(url)
  drain()
}

window.glintPrefetch = {
  preview(link, url) {
    if (candidate(link) === key(url)) schedule(link)
    return this.load(url, false)
  },
  load(url, navigation = true) {
    const id = key(url)
    queue.delete(id)
    const job = pending.get(id)
    if (job) {
      if (navigation) job.claimed = true
      return job.page
    }
    const hit = cache.get(id)
    if (hit?.expires > Date.now()) return hit.page
  }
}

const anchor = event => event.target.closest?.("a[href]")
document.addEventListener("pointerover", event => {
  clearTimeout(timer)
  const link = anchor(event)
  if (link) timer = setTimeout(() => schedule(link), 65)
})
document.addEventListener("pointerout", () => clearTimeout(timer))
document.addEventListener("focusin", event => schedule(anchor(event)))
document.addEventListener("prenav", () => {
  clearTimeout(timer)
  observer?.disconnect()
  queue.clear()
  for (const job of pending.values()) if (!job.claimed) job.controller.abort()
})
if (viewport && "IntersectionObserver" in window) {
  observer = new IntersectionObserver(entries => {
    for (const entry of entries) if (entry.isIntersecting) {
      observer.unobserve(entry.target)
      schedule(entry.target, false)
    }
  })
  for (const event of ["nav", "render"]) document.addEventListener(event, () => {
    if (!saving()) document.querySelectorAll("a[href]").forEach(link => observer.observe(link))
  })
}
