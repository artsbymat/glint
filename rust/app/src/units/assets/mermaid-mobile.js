document.addEventListener("click", (event) => {
  if (!(event.target instanceof Element)) return;

  const opener = event.target.closest("button.expand-button");
  const dialog = opener?.parentElement?.querySelector(":scope > #mermaid-container.active");
  const controls = dialog?.querySelector(".mermaid-controls");
  if (!controls) return;

  // The diagram viewer creates a new toolbar each time it opens.
  controls.setAttribute("role", "group");
  controls.setAttribute("aria-label", "Diagram controls");
  const stopPan = (event) => event.stopPropagation();
  controls.addEventListener("mousedown", stopPan);
  controls.addEventListener("touchstart", stopPan);

  const labels = { "-": "Zoom out", Reset: "Reset zoom", "+": "Zoom in" };
  for (const button of controls.querySelectorAll("button")) {
    button.type = "button";
    const label = labels[button.textContent.trim()];
    if (label) button.setAttribute("aria-label", label);
  }
});
