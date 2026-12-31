// Both viewers supply a camera in their native coordinates. Input distances are CSS pixels.
export function viewer(host, bar, camera, signal) {
  const listen = (node, type, fn) => node.addEventListener(type, fn, { signal, passive: false })
  const owner = ".canvas-container,glint-drawing"
  const owns = (e) => e.target.closest(owner) === host
  const active = () => camera.page || document.fullscreenElement === host || host.matches(":focus-within")
  const focus = () => host.focus({ preventScroll: true })
  if (!camera.page)
    listen(document, "pointerdown", (e) => {
      if (host.matches(":focus-within") && !host.contains(e.target)) document.activeElement.blur()
    })
  const reduced = matchMedia("(prefers-reduced-motion: reduce)")
  let frame
  function cancel() {
    cancelAnimationFrame(frame)
  }
  signal.addEventListener("abort", cancel)
  function change(el, next, duration = 0) {
    cancel()
    if (!duration || reduced.matches) return camera.write(el, next)
    const from = camera.read(el)
    const start = performance.now()
    function step(now) {
      const t = Math.max(0, (now - start) / duration)
      if (t >= 1) return camera.write(el, next)
      const progress = 1 - (1 - t) ** 3
      camera.write(
        el,
        from.map((v, i) => v + (next[i] - v) * progress),
      )
      frame = requestAnimationFrame(step)
    }
    frame = requestAnimationFrame(step)
  }
  function adjust(el, factor, anchor, dx = 0, dy = 0, duration = 0) {
    change(el, camera.transform(el, factor, anchor, dx, dy), duration)
  }
  const fit = (el) => change(el, camera.home(el), 250)
  const zoom = (el, factor) => adjust(el, factor, null, 0, 0, 150)
  const fullscreen = () => {
    const result = document.fullscreenElement === host ? document.exitFullscreen() : camera.enlarge()
    result?.catch(() => focus())
  }
  const paths = {
    plus: "M5 12h14M12 5v14",
    minus: "M5 12h14",
    fit: "M8 3H3v5m13-5h5v5M3 16v5h5m8 0h5v-5M8 8h8v8H8z",
    expand: "M15 3h6v6m0-6-7 7M9 21H3v-6m0 6 7-7",
    shrink: "M21 3l-7 7m0-6v6h6M3 21l7-7m0 6v-6H4",
  }
  const icon = (button, name) => {
    button.innerHTML = `<svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="${paths[name]}"/></svg>`
  }
  bar.classList.add("viewer-tools")
  function control(cls, label, symbol, action) {
    let button = bar.querySelector("." + cls)
    if (!button) {
      button = document.createElement("button")
      button.type = "button"
      button.className = cls
      button.setAttribute("aria-label", camera.label(label))
    }
    button.title = button.getAttribute("aria-label")
    button.style.removeProperty("display")
    if (symbol) icon(button, symbol)
    bar.append(button)
    listen(button, "click", action)
    return button
  }
  const root = camera.root
  control("canvas-zoom-in", "Zoom in", "plus", () => zoom(root, 1.25))
  const percent = control("viewer-percent", "Reset zoom to 100%", null, () =>
    adjust(root, 1 / camera.scale(), null, 0, 0, 200),
  )
  control("canvas-zoom-out", "Zoom out", "minus", () => zoom(root, 0.8))
  control("canvas-reset-view", "Fit drawing", "fit", () => fit(root))
  if (camera.enlarge) {
    const toggle = control("canvas-fullscreen-toggle", "Fullscreen", "expand", fullscreen)
    listen(host, "fullscreenchange", () =>
      icon(toggle, document.fullscreenElement === host ? "shrink" : "expand"),
    )
  } else bar.querySelector(".canvas-fullscreen-toggle")?.remove()
  const update = () => {
    const value = Math.round(camera.scale() * 100) + "%"
    if (percent.textContent !== value) percent.textContent = value
  }
  update()
  const pointers = new Map()
  const blocked =
    "button,input,select,textarea,video,audio,iframe,[contenteditable=true],.drawing-frame,.drawing-note[data-active],.drawing-menu"
  // Safari trackpads send gesture events instead of Ctrl+wheel.
  let gestureScale = 1
  for (const type of ["gesturestart", "gesturechange"])
    listen(host, type, (e) => {
      if (!owns(e) || !active() || e.target.closest(blocked) || !(e.scale > 0)) return
      e.preventDefault()
      if (type === "gesturechange" && pointers.size < 2) {
        adjust(camera.surface(e.target), e.scale / gestureScale, Number.isFinite(e.clientX) ? e : null)
      }
      gestureScale = e.scale
    })
  const blank = (e) =>
    !e.target.closest("a,text,.canvas-node,.canvas-edge-label,[data-element],[data-hit]," + blocked)
  listen(host, "wheel", (e) => {
    if (!owns(e) || !active() || e.target.closest(blocked)) return
    const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? host.clientHeight : 1
    let x = e.deltaX * unit,
      y = e.deltaY * unit
    if (e.shiftKey && !x) {
      x = y
      y = 0
    }
    const magnify = e.ctrlKey || e.metaKey
    const node = e.target.closest(".canvas-node-content")
    if (
      !magnify &&
      y &&
      node &&
      (y < 0 ? node.scrollTop > 0 : node.scrollTop + node.clientHeight < node.scrollHeight - 1)
    )
      return
    e.preventDefault()
    e.stopPropagation()
    const el = camera.surface(e.target)
    if (magnify) adjust(el, Math.exp(-Math.max(-10, Math.min(10, y || x)) / 100), e)
    else adjust(el, 1, null, -x, -y)
  })
  // Pointer capture retargets dblclick to the root even over a link or a drawing element.
  let doubleClickAllowed = false
  listen(host, "dblclick", (e) => {
    if (!doubleClickAllowed || !owns(e) || !active() || !blank(e)) return
    e.preventDefault()
    adjust(root, 2, e, 0, 0, 200)
  })
  let tap
  listen(host, "pointerdown", (e) => {
    doubleClickAllowed = e.pointerType !== "touch" && blank(e)
    if (!owns(e) || e.button || e.target.closest(blocked + ",a")) return
    if (!active() && e.pointerType === "touch") return
    if (!host.contains(document.activeElement)) focus()
    if (e.target.closest("text") && e.pointerType !== "touch") return
    if (pointers.size >= 2) return
    cancel()
    if (pointers.size) tap = null
    pointers.set(e.pointerId, { start: e, last: e, el: camera.surface(e.target), single: !pointers.size })
    if (pointers.size === 2) for (const p of pointers.values()) p.single = false
    root.setPointerCapture(e.pointerId)
  })
  listen(root, "pointermove", (e) => {
    const p = pointers.get(e.pointerId)
    if (!p) return
    const last = p.last
    p.last = e
    const dx = e.clientX - last.clientX,
      dy = e.clientY - last.clientY
    if (pointers.size === 1) return adjust(p.el, 1, null, dx, dy)
    const other = [...pointers.values()].find((q) => q !== p).last
    const distance = (q) => Math.max(1, Math.hypot(q.clientX - other.clientX, q.clientY - other.clientY))
    const anchor = {
      clientX: (last.clientX + other.clientX) / 2,
      clientY: (last.clientY + other.clientY) / 2,
    }
    adjust(p.el, distance(e) / distance(last), anchor, dx / 2, dy / 2)
  })
  for (const type of ["lostpointercapture", "pointercancel", "pointerup"])
    listen(root, type, (e) => {
      const p = pointers.get(e.pointerId)
      pointers.delete(e.pointerId)
      if (
        type !== "pointerup" ||
        !p?.single ||
        e.pointerType !== "touch" ||
        !blank(p.start) ||
        Math.hypot(p.start.clientX - e.clientX, p.start.clientY - e.clientY) > 8
      )
        return
      if (
        tap &&
        e.timeStamp - tap.timeStamp < 350 &&
        Math.hypot(tap.clientX - e.clientX, tap.clientY - e.clientY) < 30
      ) {
        adjust(root, 2, e, 0, 0, 200)
        tap = null
      } else tap = e
    })
  listen(host, "keydown", (e) => {
    if (
      !owns(e) ||
      e.defaultPrevented ||
      e.ctrlKey ||
      e.metaKey ||
      e.altKey ||
      host.hasAttribute("data-slide") ||
      e.target.closest(
        "input,select,textarea,[contenteditable=true],video,audio,.drawing-frame,.drawing-note[data-active],.drawing-menu",
      )
    )
      return
    const el = camera.surface()
    const key = e.key.toLowerCase()
    const direction = { arrowleft: [48, 0], arrowright: [-48, 0], arrowup: [0, 48], arrowdown: [0, -48] }[key]
    if (direction) adjust(el, 1, null, ...direction)
    else if (key === "+" || key === "=") zoom(el, 1.25)
    else if (key === "-") zoom(el, 0.8)
    else if (key === "0") fit(el)
    else if (key === "f" && camera.enlarge) fullscreen()
    else if (key === "escape") {
      if (document.fullscreenElement === host) fullscreen()
      else if (camera.escape) camera.escape()
      else document.activeElement.blur()
    } else return
    e.preventDefault()
    e.stopPropagation()
  })
  return { update, cancel, fit }
}
