const explorerObserver = new MutationObserver(updateExplorerItems);

function updateExplorerItems() {
  markCurrentFolder();

  for (const page of document.querySelectorAll(".explorer-ul .nav-file-title[data-path]")) {
    if (page.querySelector(".explorer-page-type")) continue;
    const path = page.dataset.path.toLowerCase();
    let type;
    if (path.endsWith(".canvas")) type = "Canvas";
    else if (path.endsWith(".base")) type = "Bases";
    else if (/\.excalidraw(?:\.md)?$/.test(path)) type = "Excalidraw";
    else continue;

    const badge = document.createElement("span");
    badge.className = "explorer-page-type";
    badge.textContent = type;
    page.append(badge);
  }
}

function markCurrentFolder() {
  const isFolderPage = document.querySelector('.center > [data-glint-plugin="folder-page"]');
  const currentPath = isFolderPage ? document.body.dataset.slug : undefined;

  for (const folder of document.querySelectorAll(".explorer-ul .folder-container[data-folderpath]")) {
    const title = folder.querySelector(".folder-button");
    if (folder.dataset.folderpath === currentPath) {
      title?.setAttribute("aria-current", "page");
    } else {
      title?.removeAttribute("aria-current");
    }
  }
}

function followExplorerRender() {
  explorerObserver.disconnect();
  for (const list of document.querySelectorAll(".explorer-ul")) {
    explorerObserver.observe(list, { childList: true, subtree: true });
  }
  updateExplorerItems();
}

document.addEventListener("nav", followExplorerRender);
document.addEventListener("render", followExplorerRender);
followExplorerRender();
