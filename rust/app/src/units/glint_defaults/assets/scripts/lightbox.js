const ignored = "a, button, .canvas-container, glint-drawing, .bases-page, .popover";
const current = () => document.querySelector("dialog.glint-lightbox");
let address;
let leaving = false;

function leaveEntry() {
  if (!history.state?.glintLightbox) return;
  leaving = true;
  history.back();
}

function prepare() {
  for (const image of document.querySelectorAll("article img:not([data-glint-lightbox])")) {
    if (image.closest(ignored)) continue;
    image.dataset.glintLightbox = "";
    image.tabIndex = 0;
    image.setAttribute("role", "button");
    image.setAttribute("aria-haspopup", "dialog");
  }
}

function open(image) {
  const dialog = document.createElement("dialog");
  dialog.className = "glint-lightbox";
  if (image.alt) dialog.setAttribute("aria-label", image.alt);
  const close = document.createElement("button");
  close.type = "button";
  close.setAttribute("aria-label", "Close");
  close.innerHTML =
    '<svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M18 6 6 18M6 6l12 12"/></svg>';
  const large = document.createElement("img");
  large.src = image.currentSrc || image.src;
  large.alt = image.alt;
  dialog.append(close, large);
  dialog.addEventListener("click", (event) => {
    if (event.target !== large) dialog.close();
  });
  dialog.addEventListener("keydown", (event) => event.stopPropagation());
  dialog.addEventListener("close", () => {
    dialog.remove();
    leaveEntry();
  });
  document.body.append(dialog);
  dialog.showModal();
  address = location.href;
  history.pushState({ ...history.state, glintLightbox: true }, "");
}

document.addEventListener("click", (event) => {
  const image = event.target.closest?.("[data-glint-lightbox]");
  if (image) open(image);
});
document.addEventListener("keydown", (event) => {
  if ((event.key !== "Enter" && event.key !== " ") || !event.target.matches?.("[data-glint-lightbox]")) return;
  event.preventDefault();
  open(event.target);
});
window.addEventListener("popstate", (event) => {
  const dialog = current();
  if (!leaving && (!dialog || location.href !== address)) return;
  leaving = false;
  event.stopImmediatePropagation();
  dialog?.close();
}, true);
document.addEventListener("prenav", () => current()?.remove());
document.addEventListener("nav", prepare);
document.addEventListener("render", prepare);
prepare();
leaveEntry();
