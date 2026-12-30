if (!customElements.get("glint-drawing")) {
  // Client-side navigation morphs the page before it updates the address, and
  // may reuse an element for another drawing. Leave plain markup behind first.
  let moving = false
  const viewers = () => document.querySelectorAll("glint-drawing")
  // Standalone drawings use the Canvas frame without a Canvas viewport.
  document.addEventListener("click", event => {
    const toggle = event.target.closest?.(".canvas-sidebar-toggle")
    const frame = toggle?.closest('.page[data-frame="canvas"]')
    if (!frame?.querySelector(".canvas-stage > .canvas-page > glint-drawing")) return
    const expanded = frame.classList.toggle("canvas-sidebar-open")
    toggle.setAttribute("aria-expanded", String(expanded))
  })

  // The build puts the translations before this script. Other languages use English.
  const t = text => {
    const lang = document.documentElement.lang
    return (DRAWING_LABELS[lang] ?? DRAWING_LABELS[lang.split("-")[0]])?.[text] ?? text
  }
  // Zoom out, pan and zoom in as one motion: van Wijk and Nuij, "Smooth and
  // efficient zooming and panning" (2003), with their rho squared set to 2.
  const flight = (from, to, ratio) => {
    const pose = ([x,y,w,h]) => [x+w/2, y+h/2, Math.max(w,h*ratio)]
    const [x0,y0,w0] = pose(from), [x1,y1,w1] = pose(to)
    const distance = Math.hypot(x1-x0,y1-y0)
    const frame = (part,w) => [x0+(x1-x0)*part-w/2, y0+(y1-y0)*part-w/ratio/2, w, w/ratio]
    if (distance < w0*1e-3) return {
      length: Math.abs(Math.log(w1/w0)) / Math.SQRT2,
      at: t => frame(t,w0*(w1/w0)**t),
    }
    const bend = (w,sign) => -Math.asinh((w1*w1-w0*w0+sign*4*distance*distance) / (4*w*distance))
    const r0 = bend(w0,1), r1 = bend(w1,-1)
    return {length: (r1-r0) / Math.SQRT2, at: t => {
      const r = r0+(r1-r0)*t
      return frame(w0*(Math.cosh(r0)*Math.tanh(r)-Math.sinh(r0)) / (2*distance), w0*Math.cosh(r0)/Math.cosh(r))
    }}
  }
  document.addEventListener("prenav", () => {
    moving = true
    for (const viewer of viewers()) viewer.stop?.()
  })
  document.addEventListener("nav", () => {
    if (!moving) return
    moving = false
    for (const viewer of viewers()) viewer.start?.()
  })

  // Keep the server-rendered SVG available while distant embeds wait.
  const nearby = typeof IntersectionObserver === "function" && new IntersectionObserver(entries => {
    for (const {target, isIntersecting} of entries) {
      if (isIntersecting && target.pending && target.isConnected && !moving) {
        target.activate()
      }
    }
  }, {rootMargin: "1200px"})

  customElements.define("glint-drawing", class extends HTMLElement {
    disconnectedCallback() { this.stop() }
    connectedCallback() { if (!moving) this.start() }

    cancelPending() {
      if (!this.pending) return
      this.pending = false
      nearby.unobserve(this)
      this.removeEventListener("focusin", this.activate)
      this.removeEventListener("pointerdown", this.activate, true)
    }

    activate() {
      this.cancelPending()
      this.start(true)
    }

    stop() {
      this.cancelPending()
      this.events?.abort()
      this.events = null
      for (const player of this.querySelectorAll("video,audio")) player.pause()
      this.controls?.remove()
      this.restore?.()
      this.restore = null
    }

    start(immediate = false) {
      if (!immediate && nearby && this.dataset.mode === "inline" && !this.events) {
        this.pending = true
        nearby.observe(this)
        this.addEventListener("focusin", this.activate)
        this.addEventListener("pointerdown", this.activate, true)
        return
      }
      const svg = this.querySelector(":scope > svg")
      if (!svg || this.events) return
      // Measure in scene units after web fonts settle. Keep saved line breaks
      // and constrain substitutions that would spill past a label's box.
      // fonts.ready alone can resolve before the first layout requests a font.
      const lines = Array.from(svg.querySelectorAll("text[data-line-width]"))
      const ready = Promise.allSettled(lines.map(line =>
        document.fonts.load(getComputedStyle(line).font, line.textContent))).then(() => {
        if (!svg.isConnected) return
        for (const line of lines) {
          const width = Number(line.dataset.lineWidth)
          // Hinted advances vary by several percent with the display scale.
          line.style.textRendering = "geometricPrecision"
          const natural = line.getComputedTextLength()
          line.style.textRendering = ""
          if (natural > width * 1.02 + 1) {
            line.setAttribute("lengthAdjust", "spacingAndGlyphs")
            line.setAttribute("textLength", width)
          }
        }
      })
      // Popovers show the fitted SVG without a second live viewer.
      if (this.dataset.mode === "static" || this.closest(".popover")) return
      const page = this.dataset.mode === "page"
      const initial = svg.getAttribute("viewBox").split(" ").map(Number)
      const key = "glint:camera:" + location.pathname
      const styles = svg.style.cssText
      this.events = new AbortController()
      const on = (el, name, fn) => el.addEventListener(name, event => {
        // A drawing inside an embedded note handles its own input.
        const owner = event.target.closest?.("glint-drawing")
        if ((el === this || el === svg) && owner && owner !== this) return
        fn(event)
      }, {signal: this.events.signal, passive: false})
      const motion = matchMedia("(prefers-reduced-motion: reduce)")
      const previews = Array.from(svg.querySelectorAll("image[data-animation]"), image =>
        ({image, poster: image.getAttribute("href")}))
      const animate = enabled => {
        for (const {image, poster} of previews) {
          const source = enabled ? image.dataset.animation : poster
          if (image.getAttribute("href") !== source) image.setAttribute("href", source)
        }
      }
      if (previews.length) {
        let visible = false
        const update = () => animate(visible && !motion.matches && !document.hidden)
        const observer = new IntersectionObserver(([entry]) => {
          visible = entry.isIntersecting
          update()
        })
        observer.observe(this)
        on(motion, "change", update)
        on(document, "visibilitychange", update)
        this.events.signal.addEventListener("abort", () => {
          observer.disconnect()
          animate(false)
        })
      }

      // The player shares the element's transform and frame clip.
      const opened = new Set()
      const player = (card, link, box, close) => {
        const source = new URL(link.getAttribute("href"), location.href)
        const {embed} = card.dataset
        if (embed || "localPdf" in card.dataset) {
          const frame = document.createElement("iframe")
          if (embed) {
            const {origin, hostname} = new URL(embed)
            if (this.dataset.external !== "true" || !embed.startsWith("https://")) return
            // A page of this site could remove its own sandbox with both permissions.
            frame.setAttribute("sandbox", origin === location.origin ? "allow-scripts"
              : "allow-scripts allow-same-origin allow-presentation")
            frame.allow = "fullscreen; picture-in-picture; encrypted-media"
            // YouTube refuses to play without the address of the embedding site.
            frame.referrerPolicy = hostname === "www.youtube-nocookie.com" ? "strict-origin" : "no-referrer"
          } else if (source.origin !== location.origin || !navigator.pdfViewerEnabled) return
          frame.title = embed ? source.hostname : "PDF"
          frame.src = embed || source.href
          // Blocked frames cannot be detected, so the way out is always visible.
          const bar = document.createElement("div")
          const out = document.createElement("a")
          out.href = source.href
          out.target = "_blank"
          out.rel = "noopener noreferrer"
          out.textContent = t("Open in new tab")
          const end = document.createElement("button")
          end.type = "button"
          end.textContent = t("Close")
          end.addEventListener("click", close)
          bar.append(out, end)
          const panel = document.createElement("div")
          panel.className = "drawing-frame"
          panel.append(frame, bar)
          box.append(panel)
          return end
        }
        const kind = "localAudio" in card.dataset ? "audio" : "video"
        const type = kind === "audio" ? /\.(mp3|ogg|wav)$/i : /\.(mp4|webm)$/i
        if (source.origin !== location.origin || !type.test(source.pathname)) return
        const media = document.createElement(kind)
        media.controls = true
        media.playsInline = true
        media.style.cssText = "width:100%;height:100%;display:block" + (kind === "video" ? ";background:black" : "")
        media.src = source.href
        box.append(media)
        media.play().catch(() => {
          // Controls remain available when the browser disallows playback.
          if (!media.error || !media.isConnected) return
          const fallback = document.createElement("a")
          fallback.href = source.href
          fallback.textContent = `Open ${kind}`
          box.replaceChildren(fallback)
        })
        return media
      }
      const openPlayer = (link, card) => {
        const group = card.closest("g[data-element]")
        const before = [...group.childNodes]
        const vector = group.classList.contains("drawing-vector")
        const box = document.createElementNS(svg.namespaceURI, "foreignObject")
        const scale = Number(card.dataset.scale) || 1
        for (const side of ["width", "height"]) box.setAttribute(side, card.getAttribute(side) / scale)
        box.setAttribute("transform", `scale(${scale})`)
        if (card.dataset.embed) {
          const radius = Number(card.getAttribute("rx")) / scale
          box.style.setProperty("--drawing-embed-radius", `${radius}px`)
        }
        const close = () => {
          if (!opened.delete(close)) return
          group.classList.toggle("drawing-vector", vector)
          group.replaceChildren(...before)
          if (group.isConnected) group.replaceWith(link)
          link.append(group)
        }
        const focus = player(card, link, box, () => { close(); link.focus({preventScroll:true}) })
        if (!focus) return
        opened.add(close)
        // Keep the drawing's dark-mode filter off the live player.
        group.classList.remove("drawing-vector")
        const decorations = group.querySelectorAll(":scope > :is(.drawing-canvas-label, .drawing-canvas-card)")
        group.replaceChildren(...decorations, box)
        link.replaceWith(group)
        return focus
      }
      on(svg, "click", event => {
        if (event.button || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return
        const link = event.target.closest("a")
        if (!(link instanceof SVGElement)) return
        const card = link.querySelector(":is([data-local-video],[data-local-audio],[data-local-pdf],[data-embed])")
        if (!card) return
        const focus = openPlayer(link, card)
        if (!focus) return
        event.preventDefault()
        focus.focus({preventScroll:true})
      })
      // YouTube's player displays its own thumbnail before playback.
      if (this.dataset.external === "true") {
        for (const card of svg.querySelectorAll("a [data-embed]")) {
          const scene = card.closest("svg")
          if (card.closest("glint-drawing") === this &&
              (scene === svg || scene?.hasAttribute("data-drawing-canvas"))) {
            openPlayer(card.closest("a"), card)
          }
        }
      }
      this.controls = document.createElement("div")
      this.controls.className = "drawing-controls"
      this.controls.style.cssText = "position:absolute;bottom:8px;right:8px;display:flex;gap:4px;background:var(--color-background,white);color:var(--color-heading,black);padding:5px;border-radius:8px"
      this.append(this.controls)
      this.tabIndex = 0
      const activate = active => {
        svg.style.touchAction = active ? "none" : "pan-y"
        svg.style.cursor = active ? "grab" : "zoom-in"
        this.toggleAttribute("data-live", active)
      }
      const theme = document.createElement("select")
      theme.setAttribute("aria-label", t("Drawing theme"))
      for (const label of ["Auto", "Light", "Dark", "Original"])
        theme.add(new Option(t(label), label.toLowerCase()))
      theme.value = this.dataset.theme || "auto"
      on(theme, "change", () => {
        if (theme.value === "auto") delete this.dataset.theme
        else this.dataset.theme = theme.value
      })
      this.controls.append(theme)
      let scroll
      const resize = () => {
        const full = document.fullscreenElement === this
        theme.hidden = !full && !page
        svg.style.cssText = styles
        if (full || page) {
          svg.style.width = "100%"
          svg.style.height = "100vh"
          svg.style.maxHeight = "100vh"
        }
        activate(full || page || this.contains(document.activeElement))
        // Browsers and layout changes can move the page behind the viewer.
        if (!full && scroll) {
          const [x, y] = scroll
          scroll = null
          requestAnimationFrame(() => window.scrollTo({left:x, top:y, behavior:"instant"}))
        }
      }
      const enlarge = () => {
        scroll = [window.scrollX, window.scrollY]
        return this.requestFullscreen()
      }
      resize()
      on(this, "focusin", () => activate(true))
      on(this, "focusout", e => {
        if (!page && document.fullscreenElement !== this && !this.contains(e.relatedTarget)) activate(false)
      })
      const icons = {
        minus:"M5 12h14",
        plus:"M5 12h14M12 5v14",
        expand:"M8 3H5a2 2 0 0 0-2 2v3M21 8V5a2 2 0 0 0-2-2h-3M3 16v3a2 2 0 0 0 2 2h3M16 21h3a2 2 0 0 0 2-2v-3",
        play:"M6 3l14 9-14 9z",
        left:"M19 12H5M12 19l-7-7 7-7",
        right:"M5 12h14M12 5l7 7-7 7",
        close:"M18 6 6 18M6 6l12 12",
      }
      const button = (title, text, fn) => {
        const b = document.createElement("button")
        b.type = "button"
        b.title = title
        b.setAttribute("aria-label", t(title))
        if (icons[text]) b.innerHTML = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="display:block;pointer-events:none"><path d="${icons[text]}"/></svg>`
        else b.textContent = text
        b.style.cssText = "cursor:pointer;color:inherit;padding:4px"
        on(b, "click", fn)
        this.controls.append(b)
        return b
      }
      const status = document.createElement("span")
      status.setAttribute("role", "status")
      status.className = "drawing-status"
      this.controls.append(status)
      let view = initial
      let slide = null
      const setView = next => {
        if (next.length !== 4 || !next.every(Number.isFinite) || next[2] <= 0 || next[3] <= 0) return
        view = next
        svg.setAttribute("viewBox", view.join(" "))
        reset.textContent = Math.round(100 * initial[2] / view[2]) + "%"
        if (page && slide === null) try { sessionStorage.setItem(key, JSON.stringify(view)) } catch {}
      }
      let frame
      const move = next => {
        cancelAnimationFrame(frame)
        setView(next)
      }
      const aspect = () => svg.clientWidth / svg.clientHeight || 1
      const glide = target => {
        cancelAnimationFrame(frame)
        if (motion.matches) return setView(target)
        const ratio = aspect()
        const {length, at} = flight(view, target, ratio)
        const duration = Math.min(1600, 300 + 220 * length)
        let start
        const step = now => {
          if (aspect() !== ratio) return glide(target)
          start ??= now
          const t = (now - start) / duration
          if (t >= 1) return setView(target)
          setView(at((1 - Math.cos(Math.PI * t)) / 2))
          frame = requestAnimationFrame(step)
        }
        frame = requestAnimationFrame(step)
      }
      this.restore = () => {
        cancelAnimationFrame(frame)
        delete this.dataset.slide
        this.removeAttribute("tabindex")
        this.removeAttribute("data-live")
        svg.setAttribute("viewBox", initial.join(" "))
        svg.style.cssText = styles
        for (const close of [...opened]) close()
        for (const [part, home] of parts) {
          if (home) part.setAttribute("viewBox", home.join(" "))
          part.removeAttribute("data-active")
          part.removeAttribute("tabindex")
        }
        for (const mark of svg.querySelectorAll(":scope > .drawing-target")) mark.remove()
      }
      // Embedded notes and drawings take the wheel and keys only after a click or Enter.
      // Nested drawings keep a camera in their own viewBox.
      const box = part => part.getAttribute("viewBox").split(" ").map(Number)
      const parts = new Map(Array.from(svg.querySelectorAll("svg[data-nested], .drawing-note:not([inert])"))
        .filter(part => part.closest("glint-drawing") === this)
        .map(part => [part, part.matches("svg") ? box(part) : null]))
      for (const part of parts.keys()) {
        part.setAttribute("tabindex", "0")
        part.setAttribute("role", "group")
        part.setAttribute("aria-label", t(part.matches("svg") ? "Embedded drawing" : "Embedded note"))
      }
      let inner = null
      const enter = part => {
        inner?.removeAttribute("data-active")
        inner = part
        part?.setAttribute("data-active", "")
        ;(part ?? this).focus({preventScroll:true})
      }
      const within = node => {
        if (node.matches("[data-hit]")) node = node.nextElementSibling
        for (let part = node; part && part !== svg; part = part.parentElement) if (parts.has(part)) return part
        return null
      }
      const surface = () => inner && parts.get(inner) ? inner : svg
      const place = (el, next) => el === svg ? move(next) : el.setAttribute("viewBox", next.join(" "))
      const zoom = (factor, focus, el = surface()) => {
        const home = parts.get(el) ?? initial
        const [x,y,w,h] = el === svg ? view : box(el)
        const ratio = Math.min(home[2]*10/w, Math.max(home[2]/100/w,factor))
        const center = focus || {x:x+w/2,y:y+h/2}
        place(el,[x+(center.x-x)*(1-ratio),y+(center.y-y)*(1-ratio),w*ratio,h*ratio])
      }
      button("Zoom out","minus",()=>zoom(1.25,null,svg))
      const reset = button("Fit drawing","100%",()=>move(initial))
      button("Zoom in","plus",()=>zoom(.8,null,svg))
      const canEnlarge = this.dataset.full === "true" && Boolean(this.requestFullscreen)
      const toggle = () => document.fullscreenElement ? document.exitFullscreen() : enlarge()
      if (canEnlarge) button("Fullscreen","expand",toggle)

      const items = Array.from(svg.querySelectorAll("g[data-element]")).filter(item => item.ownerSVGElement === svg)
      // Bounds in scene units, including rotation and frame transforms.
      const bounds = nodes => {
        const inverse = svg.getScreenCTM().inverse()
        const points = nodes.flatMap(node => {
          const {x,y,width,height} = node.getBBox()
          const matrix = inverse.multiply(node.getScreenCTM())
          return [[x,y],[x+width,y],[x,y+height],[x+width,y+height]]
            .map(p => new DOMPoint(...p).matrixTransform(matrix))
        })
        const [xs,ys] = [points.map(p=>p.x),points.map(p=>p.y)]
        const [x,y] = [Math.min(...xs),Math.min(...ys)]
        return [x,y,Math.max(...xs)-x,Math.max(...ys)-y]
      }
      const show = nodes => {
        const [x,y,w,h] = bounds(nodes)
        glide([x-24,y-24,w+48,h+48])
        const mark = document.createElementNS(svg.namespaceURI,"rect")
        mark.setAttribute("class","drawing-target")
        for (const [name,value] of Object.entries({x:x-6,y:y-6,width:w+12,height:h+12,rx:6}))
          mark.setAttribute(name,value)
        for (const old of svg.querySelectorAll(":scope > .drawing-target")) old.remove()
        svg.append(mark)
        on(mark,"animationend",()=>mark.remove())
      }
      // Markdown links arrive in lower case and may lose punctuation.
      const plain = value => value.toLowerCase().replace(/[^\p{L}\p{N}]/gu,"")
      const find = value => {
        const named = item => [item.dataset.element, item.dataset.frame,
          /^#+\s*(.+)/.exec(item.querySelector("text")?.textContent ?? "")?.[1]].filter(Boolean)
        const exact = items.filter(item => named(item).includes(value))
        const found = exact.length ? exact : items.filter(item => named(item).some(name => plain(name) === plain(value)))
        return found.length === 1 ? found[0] : null
      }
      const target = hash => {
        let name
        try { name = decodeURIComponent(hash).replace(/^#\^?/,"") } catch { return null }
        name = name.replace(/,padding=\d+$/,"")
        const [, kind, value] = /^(?:(clippedframe|frame|group|area)=?)?(.*)$/i.exec(name)
        if (!name) return null
        const item = find(name) ?? (kind && value ? find(value) : null)
        if (!item) return null
        const group = kind?.toLowerCase() === "group" && item.dataset.group
        return group ? items.filter(other => other.dataset.group === group) : [item]
      }
      if (page) {
        const follow = () => {
          const nodes = target(location.hash)
          if (nodes) show(nodes)
          return Boolean(nodes)
        }
        const settle = fn => ready.then(() => { if (svg.isConnected && this.events) fn() })
        if (location.hash) settle(follow)
        else try { const saved=JSON.parse(sessionStorage.getItem(key)); if (Array.isArray(saved)) setView(saved) } catch {}
        // Each history entry keeps the camera it was left with. Site navigation
        // adds entries without an event, so compare the address after a click.
        const {pathname} = location
        on(document,"click",e => {
          const link = e.target.closest?.("a")
          if (!link || e.button || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return
          const url = new URL(link.getAttribute("href") ?? "",location.href)
          if (url.origin !== location.origin || url.pathname !== pathname || !url.hash) return
          history.replaceState({...history.state,camera:view},"")
          const before = location.href
          setTimeout(() => {
            // Native links fire popstate themselves unless the address is unchanged.
            if (this.events && location.pathname === pathname && (link instanceof HTMLElement || before === url.href)) follow()
          })
        })
        on(window,"popstate",e => {
          if (location.pathname !== pathname) return
          const camera = e.state?.camera
          if (Array.isArray(camera)) glide(camera)
          else if (!follow() && !location.hash) glide(initial)
        })
      }

      const slides = this.dataset.present === "true" ? JSON.parse(svg.dataset.slides ?? "[]") : []
      let present, finish, go
      if (slides.length) {
        const bar = document.createElement("div")
        bar.className = "drawing-slides"
        const counter = document.createElement("span")
        let back, windowed
        go = next => {
          slide = Math.min(slides.length-1,Math.max(0,next))
          this.dataset.slide = slide+1
          counter.textContent = `${slide+1} / ${slides.length}`
          status.textContent = [slide+1,slides.length,slides[slide].title].reduce((text,part) => text.replace("{}",() => part),t("Slide {} of {}: {}"))
          previous.setAttribute("aria-disabled",slide===0)
          following.setAttribute("aria-disabled",slide===slides.length-1)
          glide(slides[slide].box)
        }
        finish = () => {
          if (slide === null) return
          slide = null
          delete this.dataset.slide
          status.textContent = ""
          move(back)
          if (document.fullscreenElement === this) document.exitFullscreen()
          start.focus({preventScroll:true})
        }
        present = () => {
          back = view
          windowed = !canEnlarge
          if (canEnlarge && document.fullscreenElement !== this)
            enlarge().catch(() => { windowed = true })
          go(0)
          this.focus({preventScroll:true})
        }
        const start = button("Present","play",present)
        const previous = button("Previous slide","left",()=>go(slide-1))
        const following = button("Next slide","right",()=>go(slide+1))
        bar.append(previous,counter,following,button("End presentation","close",finish))
        this.controls.append(bar)
        this.window = () => {
          windowed = document.fullscreenElement === this
          toggle()
        }
        on(this,"fullscreenchange",() => {
          if (document.fullscreenElement !== this && !windowed) finish()
        })
      }
      on(this, "fullscreenchange", resize)

      // Shift keeps the browser menu, as does an existing text selection.
      let menu
      on(this,"contextmenu",e => {
        if (e.shiftKey || slide !== null || e.target.closest("video,audio,.drawing-frame,[data-active].drawing-note,.drawing-controls,.drawing-menu") || !this.showPopover) return
        const selection = getSelection()
        if (!selection.isCollapsed && this.contains(selection.anchorNode)) return
        const item = items.findLast(node => node.contains(e.target))
        const link = e.target.closest("a")
        const label = item && Array.from(item.querySelectorAll("text"),t=>t.textContent).join("\n").trim()
        const home = page ? location.href : this.nextElementSibling?.matches("a.internal") && this.nextElementSibling.href
        const copy = text => navigator.clipboard.writeText(text).then(
          () => { status.textContent = t("Copied") }, () => { status.textContent = t("Copy failed") })
        menu = document.createElement("div")
        menu.className = "drawing-menu"
        menu.setAttribute("role","menu")
        menu.popover = "auto"
        const add = (name,fn) => {
          const entry = document.createElement("button")
          entry.type = "button"
          entry.setAttribute("role","menuitem")
          entry.textContent = t(name)
          on(entry,"click",() => { menu.hidePopover(); fn() })
          menu.append(entry)
        }
        if (navigator.clipboard && label) add("Copy text",() => copy(label))
        if (navigator.clipboard && home && item?.dataset.element) add("Copy element link",() => {
          const url = new URL(home)
          url.hash = "^" + item.dataset.element
          copy(url.href)
        })
        const address = link?.hasAttribute("href") && new URL(link.getAttribute("href"),location.href)
        if (address && /^https?:$/.test(address.protocol)) add("Open link in new tab",() => window.open(address,"_blank","noopener"))
        if (item) add("Zoom to element",() => show([item]))
        add("Fit drawing",() => move(initial))
        if (canEnlarge) add("Fullscreen",toggle)
        e.preventDefault()
        this.append(menu)
        const current = menu
        on(current,"toggle",event => {
          if (event.newState !== "closed") return
          current.remove()
          if (menu === current) menu = null
        })
        on(current,"keydown",event => {
          const entries = [...current.children]
          const at = entries.indexOf(document.activeElement)
          const next = {ArrowDown:at+1,ArrowUp:at-1,Home:0,End:-1}[event.key]
          event.stopPropagation()
          if (next === undefined) return
          event.preventDefault()
          entries.at(next % entries.length).focus()
        })
        this.focus({preventScroll:true})
        current.showPopover()
        const box = current.getBoundingClientRect()
        current.style.left = Math.max(0,Math.min(e.clientX,innerWidth-box.width))+"px"
        current.style.top = Math.max(0,Math.min(e.clientY,innerHeight-box.height))+"px"
        current.firstChild.focus()
      })
      const point = (e, el = surface()) => new DOMPoint(e.clientX,e.clientY).matrixTransform(el.getScreenCTM().inverse())
      on(svg,"wheel",e=>{
        if (e.target.closest("video,audio,.drawing-frame") || (!page && !this.matches(":focus-within"))) return
        const over = inner && within(e.target) === inner
        if (over && !parts.get(inner)) return
        e.preventDefault()
        const el = over ? inner : svg
        zoom(e.deltaY>0 ? 1.15 : 1/1.15,point(e,el),el)
      })
      const pointers = new Map()
      let press = null
      on(svg,"pointerdown",e=>{
        if (e.button || e.target.closest("video,audio,.drawing-frame")) return
        // The captured pointer sends its click to the drawing, so remember the part.
        press = {part: within(e.target), x: e.clientX, y: e.clientY}
        // A swipe scrolls the page until a tap activates the viewer.
        if (e.pointerType === "touch" && !this.hasAttribute("data-live")) return
        if (inner && press.part !== inner) enter(null)
        if (e.target.closest("a,text") || (inner && !parts.get(inner))) return
        if (!inner) this.focus({preventScroll:true})
        svg.setPointerCapture(e.pointerId)
        pointers.set(e.pointerId,e)
      })
      on(svg,"click",e=>{
        const part = press?.part
        if (part && part !== inner && !e.defaultPrevented && !e.target.closest("a")
          && Math.hypot(e.clientX-press.x,e.clientY-press.y) < 5) enter(part)
        else if (!e.target.closest("a") && !this.hasAttribute("data-live")) this.focus({preventScroll:true})
        press = null
      })
      on(svg,"pointermove",e=>{
        const last = pointers.get(e.pointerId)
        if (!last) return
        pointers.set(e.pointerId,e)
        if (pointers.size===2) {
          const other = [...pointers.values()].find(p=>p!==e)
          const distance = p=>Math.hypot(other.clientX-p.clientX,other.clientY-p.clientY)
          zoom(distance(last)/Math.max(1,distance(e)),point(other))
        } else {
          const el=surface(), a=point(last), b=point(e)
          const [x,y,w,h]=el===svg ? view : box(el)
          place(el,[x+a.x-b.x,y+a.y-b.y,w,h])
        }
      })
      on(svg,"lostpointercapture",e=>pointers.delete(e.pointerId))
      on(this,"keydown",e=>{
        if (e.ctrlKey || e.metaKey || e.altKey || e.target.closest("video,audio,select")) return
        if (inner && e.key === "Escape") {
          e.preventDefault()
          return enter(null)
        }
        if (e.key === "Enter" && parts.has(e.target)) {
          e.preventDefault()
          return enter(e.target)
        }
        // Keys inside an active note belong to its own controls and scrolling.
        if (e.target.closest(".drawing-frame,.drawing-note[data-active]")) return
        if (slide !== null) {
          const pressed = e.key === " " && e.target.closest("button")
          const act = {
            ArrowRight:()=>go(slide+1), ArrowDown:()=>go(slide+1), PageDown:()=>go(slide+1), " ":()=>go(slide+1),
            ArrowLeft:()=>go(slide-1), ArrowUp:()=>go(slide-1), PageUp:()=>go(slide-1),
            Home:()=>go(slide), End:()=>go(slides.length-1),
            Escape:finish, Backspace:finish, f:canEnlarge ? this.window : undefined,
          }[e.key]
          if (act && !pressed) {
            e.preventDefault()
            act()
          }
          return
        }
        if (e.key==="Escape") {
          const outer = this.parentElement.closest("glint-drawing")
          if (outer) outer.focus({preventScroll:true})
          else document.activeElement.blur()
        }
        if (e.key==="0") place(surface(),parts.get(surface()) ?? initial)
        if (e.key==="+" || e.key==="=") zoom(.8)
        if (e.key==="-") zoom(1.25)
      })
    }
  })
}
