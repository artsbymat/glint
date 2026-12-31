document.addEventListener("nav", () => {
  const isMac =
    typeof navigator !== "undefined" &&
    /Mac|iPod|iPhone|iPad/i.test(navigator.platform || navigator.userAgent || "");
  const label = isMac ? "⌘K" : "Ctrl K";

  for (const button of document.querySelectorAll(".search > .search-button")) {
    if (button.querySelector(".search-shortcut")) continue;
    const kbd = document.createElement("kbd");
    kbd.className = "search-shortcut";
    kbd.textContent = label;
    kbd.setAttribute("aria-hidden", "true");
    button.appendChild(kbd);
  }
});

const previewObserver = new MutationObserver((records) => {
  for (const { target: panel, addedNodes, removedNodes } of records) {
    for (const node of removedNodes) {
      if (node instanceof HTMLElement && node.matches(".preview-inner")) {
        node.dispatchEvent(new Event("glint:preview-remove"));
      }
    }
    for (const preview of addedNodes) {
      if (!(preview instanceof HTMLElement) || !preview.matches(".preview-inner")) continue;
      if (preview.querySelector(".glint-bases")) {
        // A standalone map normally fills its canvas. Use its inline dimensions here.
        preview.querySelector(".bases-page[data-glint-base-map]")?.removeAttribute("data-glint-base-map");
        preview.dispatchEvent(new Event("glint:preview-add", { bubbles: true }));
      }
      const originalScroll = panel.scrollTop;
      // Search queues its own scroll in the same frame before the observer runs.
      requestAnimationFrame(() => {
        if (!panel.isConnected || preview.parentElement !== panel || !panel.clientHeight) return;
        const first = preview.querySelector(".highlight")?.getClientRects()[0];
        if (!first) return;

        const top = panel.getBoundingClientRect().top + panel.clientTop;
        const firstTop = first.top + panel.scrollTop - top;
        const firstBottom = firstTop + first.height;
        panel.scrollTop =
          firstTop < originalScroll || firstBottom > originalScroll + panel.clientHeight
            ? Math.max(0, firstTop - 12)
            : originalScroll;
      });
    }
  }
});

function followSearchPreviews() {
  previewObserver.disconnect();
  for (const panel of document.querySelectorAll(".search-preview")) {
    previewObserver.observe(panel, { childList: true, subtree: true });
  }
}

document.addEventListener("nav", followSearchPreviews);
followSearchPreviews();

let previousMove;
let pendingResult;
let hoverTimer;

function cancelPendingHover() {
  clearTimeout(hoverTimer);
  pendingResult = undefined;
}

document.addEventListener("mousemove", (event) => {
  if (pendingResult && !pendingResult.contains(event.target)) cancelPendingHover();
  previousMove = event;
});

for (const eventName of ["keydown", "pointerdown", "input", "nav"]) {
  document.addEventListener(eventName, cancelPendingHover, true);
}

document.addEventListener("mouseover", (event) => {
  if (!event.isTrusted || event.sourceCapabilities?.firesTouchEvents) return;
  const result = event.target.closest(".result-card:not(.no-match)");
  const results = result?.closest(".search .results-container");
  if (!results) {
    cancelPendingHover();
    return;
  }
  if (result === pendingResult) {
    event.stopPropagation();
    return;
  }
  cancelPendingHover();
  if (result.classList.contains("is-selected") || !results.contains(previousMove?.target)) return;

  const preview = results.closest(".search-space")?.querySelector(".search-preview");
  const bounds = preview?.getBoundingClientRect();
  const dx = event.clientX - previousMove.clientX;
  if (!bounds?.width || !bounds.height || dx <= 0 || event.clientX >= bounds.left) return;

  const edgeY = event.clientY +
    (event.clientY - previousMove.clientY) * (bounds.left - event.clientX) / dx;
  if (edgeY < bounds.top || edgeY > bounds.bottom) return;

  event.stopPropagation();
  pendingResult = result;
  // Search already waits 150 ms before loading the selected preview.
  hoverTimer = setTimeout(() => {
    pendingResult = undefined;
    if (result.matches(".search-container.active .result-card:hover")) {
      result.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
    }
  }, 100);
}, true);
