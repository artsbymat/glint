{
  const observer = new MutationObserver(records => {
    for (const record of records) for (const node of record.addedNodes) {
      if (node.matches?.("glint-drawing") || node.querySelector?.("glint-drawing")) {
        observer.disconnect()
        import("__MODULE__")
        return
      }
    }
  })
  if (document.querySelector("glint-drawing")) import("__MODULE__")
  else observer.observe(document.documentElement, { childList: true, subtree: true })
}
