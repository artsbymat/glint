const folderPageObserver = new MutationObserver(markCurrentFolder);

function markCurrentFolder() {
  const isFolderPage = document.querySelector('.center > [data-quartz-plugin="folder-page"]');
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
  folderPageObserver.disconnect();
  for (const list of document.querySelectorAll(".explorer-ul")) {
    folderPageObserver.observe(list, { childList: true, subtree: true });
  }
  markCurrentFolder();
}

document.addEventListener("nav", followExplorerRender);
document.addEventListener("render", followExplorerRender);
followExplorerRender();
