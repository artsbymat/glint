
{
  const toggleSelector = ".mobile-toc-toggle";
  const panelId = "mobile-toc-panel";

  const setOpen = (toggle, panel, open) => {
    toggle.setAttribute("aria-expanded", String(open));
    panel.toggleAttribute("data-open", open);
  };

  document.addEventListener("click", (event) => {
    if (!(event.target instanceof Element)) return;
    const toggle = document.querySelector(toggleSelector);
    const panel = document.getElementById(panelId);
    if (!toggle || !panel) return;

    if (event.target.closest(toggleSelector)) {
      const open = !panel.hasAttribute("data-open");
      setOpen(toggle, panel, open);
      if (open) {
        panel.scrollIntoView({ block: "nearest" });
      } else {
        toggle.focus();
      }
      return;
    }

    const link = event.target.closest("#mobile-toc-panel a[data-for]");
    if (!link || event.defaultPrevented || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
    const heading = document.getElementById(link.dataset.for);
    setOpen(toggle, panel, false);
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
    const toggle = document.querySelector(toggleSelector);
    const desktop = document.querySelector(".toc.mobile-toc-replaced .toc-content");
    const mobile = document.querySelector("#mobile-toc-panel ul");
    if (!toggle?.hidden || !desktop?.children.length || !mobile) return;
    mobile.replaceChildren(...Array.from(desktop.children, (item) => item.cloneNode(true)));
    mobile.closest(".mobile-toc-panel").hidden = false;
    toggle.hidden = false;
  });
}
