
;(() => {
  const selector = '#glint-body article[data-glint-plugin="content-page"] > button[data-glint-slides]';
  let started;
  function initialize() {
    const button = document.querySelector(selector);
    if (button?.dataset.glintSlides === "true" && button !== started) present(button);
  }

  // SPA navigation can reuse the button while replacing its article content.
  document.addEventListener("prenav", () => { started = undefined; });
  document.addEventListener("click", (event) => {
    const button = event.target.closest(selector);
    if (button) present(button);
  });

  function present(button) {
    const body = button.nextElementSibling;
    if (!body?.matches(".markdown-preview-view") || document.querySelector(".glint-slides[open]")) return;
    started = button;
    const dialog = document.createElement("dialog");
    dialog.className = "glint-slides";
    dialog.setAttribute("aria-label", "Presentation");
    dialog.innerHTML = `
      <button type="button" aria-label="Close presentation"><svg aria-hidden="true" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18M6 6l12 12"/></svg></button>
      <div class="markdown-preview-view markdown-rendered" tabindex="-1"></div>
      <div class="slide-controls">
        <button type="button" aria-label="Previous slide"><svg aria-hidden="true" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m15 18-6-6 6-6"/></svg></button>
        <output></output>
        <button type="button" aria-label="Next slide"><svg aria-hidden="true" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m9 18 6-6-6-6"/></svg></button>
      </div>
      <progress class="slide-progress" aria-label="Slide progress"></progress>`;
    const [close, previous, next] = dialog.querySelectorAll("button");
    const viewport = dialog.querySelector(".markdown-preview-view");
    const counter = dialog.querySelector("output");
    const progress = dialog.querySelector("progress");
    const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");
    const original = Array.from(body.childNodes);
    const slides = [[]];
    for (const node of original) {
      if (node.nodeType === Node.ELEMENT_NODE && node.matches("hr[data-slide-break], .el-hr:has(> hr[data-slide-break])")) {
        slides.push([]);
      } else {
        slides.at(-1).push(node);
      }
    }
    progress.max = Math.max(1, slides.length - 1);
    let index = 0;
    let transition;
    function show(target) {
      if (target < 0 || target >= slides.length) return;
      const direction = Math.sign(target - index);
      transition?.cancel();
      index = target;
      viewport.replaceChildren(...slides[index]);
      viewport.scrollTop = 0;
      previous.disabled = index === 0;
      next.disabled = index === slides.length - 1;
      counter.textContent = `${index + 1} / ${slides.length}`;
      progress.value = slides.length === 1 ? 1 : index;
      if (direction && !reducedMotion.matches) {
        transition = viewport.animate(
          [{ transform: `translateX(${direction * 8}vw)`, opacity: 0 },
           { transform: "translateX(0)", opacity: 1 }],
          { duration: 240, easing: "ease-out" },
        );
      }
      viewport.focus({ preventScroll: true });
    }
    function exit() {
      transition?.cancel();
      document.removeEventListener("prenav", exit);
      body.replaceChildren(...original);
      dialog.close();
      dialog.remove();
      button.focus({ preventScroll: true });
    }
    close.onclick = exit;
    previous.onclick = () => show(index - 1);
    next.onclick = () => show(index + 1);
    dialog.addEventListener("cancel", exit);
    document.addEventListener("prenav", exit);
    dialog.addEventListener("keydown", (event) => {
      event.stopPropagation();
      if (event.altKey || event.ctrlKey || event.metaKey ||
          event.target.closest("input, textarea, select, video, audio, [contenteditable]")) return;
      if (event.key === " " && event.target.closest("button")) return;
      if (!["ArrowLeft", "ArrowRight", " "].includes(event.key)) return;
      event.preventDefault();
      show(index + (event.key === "ArrowLeft" ? -1 : 1));
    });
    body.replaceChildren();
    body.after(dialog);
    dialog.showModal();
    show(0);
  }
  document.addEventListener("nav", initialize);
  document.addEventListener("render", initialize);
  initialize();
})();
