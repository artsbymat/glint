let activeTocCleanup = null;

const setupToc = () => {
  if (activeTocCleanup) {
    activeTocCleanup();
    activeTocCleanup = null;
  }

  const cleanups = [];

  for (const toc of document.getElementsByClassName("toc")) {
    const button = toc.querySelector(".toc-header");
    const content = toc.querySelector(".toc-content");
    if (!button || !content) continue;

    const toggleToc = () => {
      button.classList.toggle("collapsed");
      const expanded = button.getAttribute("aria-expanded") === "true";
      button.setAttribute("aria-expanded", expanded ? "false" : "true");
      content.classList.toggle("collapsed");
    };

    button.addEventListener("click", toggleToc);
    cleanups.push(() => button.removeEventListener("click", toggleToc));
  }

  const ul = document.getElementById("toc-list-0");
  if (ul) {
    const end = ul.querySelector(".overflow-end");
    if (end) {
      const endObserver = new IntersectionObserver((entries) => {
        for (const entry of entries) {
          const parentUl = entry.target.parentElement;
          if (!parentUl) continue;
          if (entry.isIntersecting) {
            parentUl.classList.remove("gradient-active");
          } else {
            parentUl.classList.add("gradient-active");
          }
        }
      });
      endObserver.observe(end);
      cleanups.push(() => endObserver.disconnect());
    }

    const links = Array.from(ul.querySelectorAll("a[data-for]"));
    const headings = links
      .map((link) => {
        const id = link.getAttribute("data-for");
        const el = id ? document.getElementById(id) : null;
        return el ? { link, el } : null;
      })
      .filter(Boolean);

    const setActive = () => {
      if (headings.length === 0) return;
      const threshold = 110;
      let current = headings[0];
      for (const item of headings) {
        if (item.el.getBoundingClientRect().top <= threshold) {
          current = item;
        } else {
          break;
        }
      }
      for (const item of headings) {
        item.link.classList.toggle("in-view", item === current);
      }
    };

    let ticking = false;
    const onScroll = () => {
      if (ticking) return;
      ticking = true;
      requestAnimationFrame(() => {
        setActive();
        ticking = false;
      });
    };

    setActive();
    window.addEventListener("scroll", onScroll, { passive: true });
    window.addEventListener("resize", onScroll, { passive: true });
    cleanups.push(() => {
      window.removeEventListener("scroll", onScroll);
      window.removeEventListener("resize", onScroll);
    });
  }

  const cleanupAll = () => {
    for (const fn of cleanups) fn();
    if (activeTocCleanup === cleanupAll) {
      activeTocCleanup = null;
    }
  };
  activeTocCleanup = cleanupAll;

  if (window.addCleanup) {
    window.addCleanup(cleanupAll);
  }
};

document.addEventListener("nav", setupToc);
document.addEventListener("render", setupToc);
