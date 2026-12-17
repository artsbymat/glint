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
