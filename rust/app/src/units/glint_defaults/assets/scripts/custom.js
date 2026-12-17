// Global ES module. Use document.addEventListener('nav', ...) for page changes.

const ensureProgressBar = () => {
  let bar = document.getElementById("glint-reading-progress");
  if (!bar) {
    bar = document.createElement("div");
    bar.id = "glint-reading-progress";
    bar.setAttribute("aria-hidden", "true");
    document.body.appendChild(bar);
  }
  return bar;
};

document.addEventListener("nav", () => {
  const bar = ensureProgressBar();

  const update = () => {
    const doc = document.documentElement;
    const maxScroll = doc.scrollHeight - window.innerHeight;
    if (maxScroll <= 120) {
      bar.classList.remove("is-visible");
      bar.style.transform = "scaleX(0)";
      return;
    }
    const progress = Math.min(1, Math.max(0, window.scrollY / maxScroll));
    bar.style.transform = `scaleX(${progress.toFixed(4)})`;
    bar.classList.toggle("is-visible", window.scrollY > 12);
  };

  let ticking = false;
  const onScroll = () => {
    if (ticking) return;
    ticking = true;
    requestAnimationFrame(() => {
      update();
      ticking = false;
    });
  };

  update();
  window.addEventListener("scroll", onScroll, { passive: true });
  window.addEventListener("resize", onScroll, { passive: true });

  if (window.addCleanup) {
    window.addCleanup(() => {
      window.removeEventListener("scroll", onScroll);
      window.removeEventListener("resize", onScroll);
    });
  }
});
