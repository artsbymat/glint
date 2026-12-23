if (!customElements.get("glint-drawing")) {
  customElements.define("glint-drawing", class extends HTMLElement {
    disconnectedCallback() {
      this.events?.abort()
      for (const player of this.querySelectorAll("video")) player.pause()
      this.controls?.remove()
    }

    connectedCallback() {
      const svg = this.querySelector(":scope > svg")
      if (!svg) return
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
      if (this.dataset.mode === "static") return
      const page = this.dataset.mode === "page"
      const initial = svg.getAttribute("viewBox").split(" ").map(Number)
      const key = "glint:camera:" + location.pathname
      this.events = new AbortController()
      const on = (el, name, fn) => el.addEventListener(name, fn, {signal: this.events.signal, passive: false})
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

      // Keep the native link until activation, including modified clicks.
      // The player shares the element's transform and frame clip.
      on(svg, "click", event => {
        if (event.button || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return
        const link = event.target.closest("a")
        const card = link?.querySelector(":scope > g > g > rect[data-local-video]")
        if (!card) return
        const source = new URL(link.getAttribute("href"), location.href)
        if (source.origin !== location.origin || !/\.(mp4|webm)$/i.test(source.pathname)) return
        event.preventDefault()
        const group = card.closest("g[data-element]")
        const box = document.createElementNS(svg.namespaceURI, "foreignObject")
        box.setAttribute("width", card.getAttribute("width"))
        box.setAttribute("height", card.getAttribute("height"))
        const player = document.createElement("video")
        player.controls = true
        player.playsInline = true
        player.style.cssText = "width:100%;height:100%;display:block;background:black"
        player.src = source.href
        box.append(player)
        group.replaceChildren(box)
        link.replaceWith(group)
        player.focus({preventScroll:true})
        player.play().catch(() => {
          // Controls remain available when the browser disallows playback.
          if (!player.error || !player.isConnected) return
          const fallback = document.createElement("a")
          fallback.href = source.href
          fallback.textContent = "Open video"
          box.replaceChildren(fallback)
        })
      })
      this.controls = document.createElement("div")
      this.controls.style.cssText = "position:absolute;bottom:8px;right:8px;display:flex;gap:4px;background:var(--light,white);color:var(--dark,black);padding:5px;border-radius:8px"
      this.append(this.controls)
      this.tabIndex = 0
      const activate = active => {
        svg.style.touchAction = active ? "none" : "pan-y"
        svg.style.cursor = active ? "grab" : "zoom-in"
      }
      const theme = document.createElement("select")
      theme.setAttribute("aria-label", "Drawing theme")
      for (const label of ["Auto", "Light", "Dark", "Original"])
        theme.add(new Option(label, label.toLowerCase()))
      theme.value = this.dataset.theme || "auto"
      on(theme, "change", () => {
        if (theme.value === "auto") delete this.dataset.theme
        else this.dataset.theme = theme.value
      })
      this.controls.append(theme)
      const resize = () => {
        const full = document.fullscreenElement === this
        theme.hidden = !full && !page
        svg.style.height = full ? "100vh" : page ? "90vh" : "auto"
        svg.style.maxHeight = full || page ? "100vh" : "70vh"
      }
      resize()
      on(this, "fullscreenchange", resize)
      activate(page)
      on(this, "focusin", () => activate(true))
      on(this, "focusout", e => { if (!page && !this.contains(e.relatedTarget)) activate(false) })
      const button = (title, text, fn) => {
        const b = document.createElement("button")
        b.type = "button"
        b.title = title
        b.setAttribute("aria-label", title)
        b.textContent = text
        b.style.cssText = "cursor:pointer;color:inherit;padding:4px"
        on(b, "click", fn)
        this.controls.append(b)
        return b
      }
      let view = initial
      const setView = next => {
        if (next.length !== 4 || !next.every(Number.isFinite) || next[2] <= 0 || next[3] <= 0) return
        view = next
        svg.setAttribute("viewBox", view.join(" "))
        reset.textContent = Math.round(100 * initial[2] / view[2]) + "%"
        if (page) try { sessionStorage.setItem(key, JSON.stringify(view)) } catch {}
      }
      const zoom = (factor, focus) => {
        const [x,y,w,h] = view
        const ratio = Math.min(initial[2]*10/w, Math.max(initial[2]/100/w,factor))
        const center = focus || {x:x+w/2,y:y+h/2}
        setView([x+(center.x-x)*(1-ratio),y+(center.y-y)*(1-ratio),w*ratio,h*ratio])
      }
      button("Zoom out","−",()=>zoom(1.25))
      const reset = button("Fit drawing","100%",()=>setView(initial))
      button("Zoom in","+",()=>zoom(.8))
      if (this.dataset.full === "true" && this.requestFullscreen)
        button("Fullscreen","⛶",()=>document.fullscreenElement ? document.exitFullscreen() : this.requestFullscreen())
      if (page) {
        const focus = () => {
          const id = location.hash.replace(/^#\^?/,"")
          const item = id && Array.from(svg.querySelectorAll("g[data-element]")).find(g=>g.dataset.element===id)
          if (!item) return
          const box = item.getBBox()
          const matrix = item.getScreenCTM()
          const p = new DOMPoint(box.x+box.width/2,box.y+box.height/2).matrixTransform(matrix).matrixTransform(svg.getScreenCTM().inverse())
          const r = Math.hypot(box.width,box.height)/2 + 24
          setView([p.x-r,p.y-r,2*r,2*r])
        }
        if (location.hash) ready.then(() => { if (svg.isConnected) focus() })
        else try { const saved=JSON.parse(sessionStorage.getItem(key)); if (Array.isArray(saved)) setView(saved) } catch {}
        on(window,"hashchange",focus)
      }
      const point = e => new DOMPoint(e.clientX,e.clientY).matrixTransform(svg.getScreenCTM().inverse())
      on(svg,"wheel",e=>{
        if (e.target.closest("video") || (!page && !this.matches(":focus-within"))) return
        e.preventDefault()
        zoom(e.deltaY>0 ? 1.15 : 1/1.15,point(e))
      })
      const pointers = new Map()
      on(svg,"pointerdown",e=>{
        if (e.button || e.target.closest("a,text,video")) return
        this.focus({preventScroll:true})
        svg.setPointerCapture(e.pointerId)
        pointers.set(e.pointerId,e)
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
          const a=point(last), b=point(e)
          setView([view[0]+a.x-b.x,view[1]+a.y-b.y,view[2],view[3]])
        }
      })
      on(svg,"lostpointercapture",e=>pointers.delete(e.pointerId))
      on(this,"keydown",e=>{
        if (e.ctrlKey || e.metaKey || e.target.closest("video,select")) return
        if (e.key==="Escape") this.blur()
        if (e.key==="0") setView(initial)
        if (e.key==="+" || e.key==="=") zoom(.8)
        if (e.key==="-") zoom(1.25)
      })
    }
  })
}
