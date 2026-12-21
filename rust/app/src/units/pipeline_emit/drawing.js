if (!customElements.get("glint-drawing")) {
  customElements.define("glint-drawing", class extends HTMLElement {
    disconnectedCallback() {
      this.events?.abort()
      this.controls?.remove()
    }

    connectedCallback() {
      const svg = this.querySelector(":scope > svg")
      if (!svg || this.dataset.mode === "static") return
      const page = this.dataset.mode === "page"
      const initial = svg.getAttribute("viewBox").split(" ").map(Number)
      const key = "glint:camera:" + location.pathname
      this.events = new AbortController()
      const on = (el, name, fn) => el.addEventListener(name, fn, {signal: this.events.signal, passive: false})
      this.controls = document.createElement("div")
      this.controls.style.cssText = "position:absolute;bottom:8px;right:8px;display:flex;gap:4px;background:var(--light,white);color:var(--dark,black);padding:5px;border-radius:8px"
      this.append(this.controls)
      this.tabIndex = 0
      const activate = active => {
        svg.style.touchAction = active ? "none" : "pan-y"
        svg.style.cursor = active ? "grab" : "zoom-in"
      }
      const resize = () => {
        const full = document.fullscreenElement === this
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
          const matrix = item.getCTM()
          const p = new DOMPoint(box.x+box.width/2,box.y+box.height/2).matrixTransform(matrix).matrixTransform(svg.getCTM().inverse())
          const r = Math.hypot(box.width,box.height)/2 + 24
          setView([p.x-r,p.y-r,2*r,2*r])
        }
        if (location.hash) focus()
        else try { const saved=JSON.parse(sessionStorage.getItem(key)); if (Array.isArray(saved)) setView(saved) } catch {}
        on(window,"hashchange",focus)
      }
      const point = e => new DOMPoint(e.clientX,e.clientY).matrixTransform(svg.getScreenCTM().inverse())
      on(svg,"wheel",e=>{
        if (!page && !this.matches(":focus-within")) return
        e.preventDefault()
        zoom(e.deltaY>0 ? 1.15 : 1/1.15,point(e))
      })
      const pointers = new Map()
      on(svg,"pointerdown",e=>{
        if (e.button || e.target.closest("a,text")) return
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
        if (e.ctrlKey || e.metaKey) return
        if (e.key==="Escape") this.blur()
        if (e.key==="0") setView(initial)
        if (e.key==="+" || e.key==="=") zoom(.8)
        if (e.key==="-") zoom(1.25)
      })
    }
  })
}
