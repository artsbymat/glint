const itemSelector = "[data-base-item]";

function sortResults(panel, order) {
  const sequence = JSON.parse(panel.dataset.baseOrders)[order];
  const ranks = new Map(sequence.map((slug, index) => [slug, index]));
  const parents = new Set(
    Array.from(panel.querySelectorAll(itemSelector), (item) => item.parentElement),
  );
  for (const parent of parents) {
    const items = Array.from(parent.children).filter((item) => item.matches(itemSelector));
    items.sort((a, b) => ranks.get(a.dataset.baseItem) - ranks.get(b.dataset.baseItem));
    for (const [index, item] of items.entries()) {
      parent.append(item);
      const marker = item.querySelector(".list-number");
      if (marker) marker.textContent = `${index + 1}.`;
    }
  }
}

document.addEventListener("change", (event) => {
  const control = event.target;
  const base = control.closest(".glint-bases");
  if (!base) return;
  if (control.matches("[data-base-picker]")) {
    for (const panel of base.querySelectorAll(".bases-view")) {
      panel.classList.toggle("is-active", panel.dataset.viewIndex === control.value);
    }
    for (const tools of base.querySelectorAll("[data-base-tools]")) {
      tools.hidden = tools.dataset.baseTools !== control.value;
    }
  } else if (control.matches("[data-base-sort]")) {
    sortResults(base.querySelector(".bases-view.is-active"), Number(control.value));
  }
});

document.addEventListener("click", (event) => {
  const button = event.target.closest(".glint-bases [data-base-column]");
  if (!button) return;
  const header = button.closest("th");
  const panel = button.closest(".bases-view");
  const previous = header.getAttribute("aria-sort");
  const direction = previous === "ascending" ? "descending" : previous ? null : "ascending";
  const active = panel.querySelector("th[aria-sort]");
  if (active) {
    active.removeAttribute("aria-sort");
    active.querySelector("button span").textContent = "⇅";
  }
  if (direction) {
    header.setAttribute("aria-sort", direction);
    button.querySelector("span").textContent = direction === "ascending" ? "↑" : "↓";
  }
  sortResults(panel, direction ? Number(button.dataset.baseColumn) * 2 + (direction === "ascending" ? 1 : 2) : 0);
});
