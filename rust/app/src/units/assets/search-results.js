
;(() => {
  function decorate(card, index) {
    const entry = index[card.id];
    const title = card.querySelector(".card-title");
    if (!title || !entry || title.querySelector(".search-type")) return;
    const kind = entry.searchType || (card.id.endsWith(".canvas") ? "Canvas" :
      card.id.endsWith(".base") ? "Bases" : "");
    if (kind) {
      const badge = document.createElement("span");
      badge.className = "search-type";
      badge.textContent = kind;
      title.append(" ", badge);
    }
  }

  function preparePreview(preview) {
    const button = preview.querySelector(":scope > article > [data-glint-slides]");
    const body = button?.nextElementSibling;
    if (body?.matches(".markdown-preview-view")) {
      const divider = body.querySelector(":scope > hr[data-slide-break], :scope > .el-hr:has(> hr[data-slide-break])");
      while (divider && body.lastChild !== divider) body.lastChild.remove();
      divider?.remove();
      button.remove();
      preview.replaceChildren(body);
      preview.classList.add("search-slide");
    }
    const listing = preview.querySelector(':scope > [data-glint-plugin="folder-page"] .page-listing');
    if (listing) preview.replaceChildren(listing);
  }

  const observer = new MutationObserver(records => {
    for (const { addedNodes } of records) {
      for (const node of addedNodes) {
        if (!(node instanceof HTMLElement)) continue;
        if (node.matches(".preview-inner")) preparePreview(node);
        if (node.matches(".result-card:not(.no-match)")) {
          fetchData.then(index => decorate(node, index));
        }
      }
    }
  });

  function setup() {
    observer.disconnect();
    for (const space of document.querySelectorAll(".search-space")) {
      observer.observe(space, { childList: true, subtree: true });
      const layout = space.querySelector(".search-layout");
      if (!layout || layout.querySelector(".search-keys")) continue;
      const keys = document.createElement("div");
      keys.className = "search-keys";
      keys.innerHTML = "<span><kbd>↑ ↓</kbd> Navigate</span><span><kbd>↵</kbd> Open</span><span><kbd>Esc</kbd> Close</span>";
      layout.append(keys);
    }
  }
  document.addEventListener("nav", setup);
  setup();
})();
