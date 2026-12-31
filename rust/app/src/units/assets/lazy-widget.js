{
  const search = __SEARCH__
  const selector = search ? ".search-button" : ".global-graph-icon"
  const listeners = new AbortController()
  const options = { capture: true, signal: listeners.signal }
  let loading, observer
  function load() {
    return loading ??= import("__MODULE__").then(() => {
      listeners.abort()
      observer?.disconnect()
    }).catch(error => {
      loading = undefined
      throw error
    })
  }
  function activate(event) {
    const button = event.target.closest?.(selector)
    if (event.type === "click") {
      if (!button) return
    } else {
      const slash = search && event.key === "/" && !event.ctrlKey && !event.metaKey &&
        !event.altKey && !event.target.isContentEditable &&
        !event.target.closest?.("input, textarea, select")
      const shortcut = (event.ctrlKey || event.metaKey) &&
        (search ? event.key.toLowerCase() === "k" : event.key === "g" && !event.shiftKey)
      if (!(slash || shortcut) || !document.querySelector(selector)) return
    }
    event.preventDefault()
    event.stopImmediatePropagation()
    const page = document.body.dataset.slug
    load().then(() => {
      if (page !== document.body.dataset.slug) return
      if (event.type === "click") {
        if (button.isConnected) button.click()
      } else {
        document.dispatchEvent(new KeyboardEvent("keydown", event))
      }
    })
  }
  document.addEventListener("click", activate, options)
  document.addEventListener("keydown", activate, options)
  if (search) {
    if (sessionStorage.getItem("search-term")) load()
  } else if ("IntersectionObserver" in window) {
    observer = new IntersectionObserver(entries => {
      if (entries.some(entry => entry.isIntersecting)) load()
    })
    const observe = () => {
      observer.disconnect()
      document.querySelectorAll(".graph-container").forEach(node => observer.observe(node))
    }
    document.addEventListener("nav", observe, options)
    document.addEventListener("render", observe, options)
    observe()
  } else load()
}
