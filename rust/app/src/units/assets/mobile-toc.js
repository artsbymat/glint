
{
  const toggleSelector = ".mobile-toc-toggle";
  const panelId = "mobile-toc-panel";

  const setOpen = (toggle, panel, open) => {
    toggle.setAttribute("aria-expanded", String(open));
    toggle.classList.toggle("collapsed", !open);
    panel.toggleAttribute("data-open", open);
  };

  document.addEventListener("click", (event) => {
    if (!(event.target instanceof Element)) return;
    const toggle = document.querySelector(toggleSelector);
    const panel = document.getElementById(panelId);
    if (!toggle || !panel) return;

    if (event.target.closest(toggleSelector)) {
      setOpen(toggle, panel, !panel.hasAttribute("data-open"));
      return;
    }

    const link = event.target.closest("#mobile-toc-panel a[data-for]");
    if (!link || event.defaultPrevented || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
    const heading = document.getElementById(link.dataset.for);
    if (heading) {
      if (!heading.hasAttribute("tabindex")) {
        heading.setAttribute("tabindex", "-1");
        heading.addEventListener("blur", () => heading.removeAttribute("tabindex"), { once: true });
      }
      heading.focus({ preventScroll: true });
    }
  });

  document.addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || event.defaultPrevented) return;
    const toggle = document.querySelector(toggleSelector);
    const panel = document.getElementById(panelId);
    if (!toggle || !panel || !panel.hasAttribute("data-open") || !toggle.getClientRects().length) return;
    setOpen(toggle, panel, false);
    toggle.focus();
  });

  document.addEventListener("nav", () => {
    const toggle = document.querySelector(toggleSelector);
    const panel = document.getElementById(panelId);
    if (toggle && panel) setOpen(toggle, panel, false);
  });

  // The desktop outline is populated by the existing page unlock handler.
  document.addEventListener("render", () => {
    const panel = document.getElementById(panelId);
    const desktop = document.querySelector(".toc.mobile-toc-replaced .toc-content");
    const mobile = panel?.querySelector(".toc-content");
    if (!panel?.hidden || !desktop?.children.length || !mobile) return;
    mobile.replaceChildren(...Array.from(desktop.children, (item) => item.cloneNode(true)));
    panel.hidden = false;
  });
}
