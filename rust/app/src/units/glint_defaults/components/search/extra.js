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
  // Quartz already waits 150 ms before loading the selected preview.
  hoverTimer = setTimeout(() => {
    pendingResult = undefined;
    if (result.matches(".search-container.active .result-card:hover")) {
      result.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
    }
  }, 100);
}, true);
