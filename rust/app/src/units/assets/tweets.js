
{
  let widgets;
  function loadWidgets() {
    if (window.twttr?.widgets?.createTweet) return Promise.resolve(window.twttr.widgets);
    return widgets ??= new Promise((resolve, reject) => {
      const script = document.createElement("script");
      script.src = "https://platform.twitter.com/widgets.js";
      script.async = true;
      script.onload = () => {
        if (window.twttr?.widgets?.createTweet) resolve(window.twttr.widgets);
        else if (window.twttr?.ready) window.twttr.ready(api => resolve(api.widgets));
        else reject();
      };
      script.onerror = reject;
      document.head.append(script);
    });
  }

  const root = document.documentElement;
  const currentTheme = () => root.getAttribute("saved-theme") === "dark" ? "dark" : "light";

  const observer = new IntersectionObserver(entries => {
    for (const {target, isIntersecting} of entries) {
      if (isIntersecting) {
        observer.unobserve(target);
        target.renderTweet();
      }
    }
  }, {rootMargin: "200px"});

  function watch(tweet) {
    tweet.style.display = "block";
    observer.unobserve(tweet);
    observer.observe(tweet);
  }

  // SPA navigation can reuse the element while replacing its fallback link.
  const watchTweets = () => document.querySelectorAll("glint-tweet").forEach(watch);
  document.addEventListener("nav", watchTweets);
  new MutationObserver(watchTweets).observe(root, {attributeFilter: ["saved-theme"]});
  customElements.define("glint-tweet", class extends HTMLElement {
    connectedCallback() {
      watch(this);
    }

    disconnectedCallback() {
      observer.unobserve(this);
    }

    async renderTweet() {
      const link = this.querySelector(":scope > a");
      if (!link || !this.isConnected || link.dataset.loading) return;
      const id = this.dataset.id;
      const theme = currentTheme();
      const previous = this.querySelector(":scope > [data-widget-theme]");
      if (previous?.dataset.widgetTheme === theme) return;
      link.dataset.loading = "true";
      const container = document.createElement("div");
      try {
        const api = await loadWidgets();
        if (!link.isConnected || this.dataset.id !== id) return;
        container.dataset.widgetTheme = theme;
        this.append(container);
        const tweet = await api.createTweet(id, container, {dnt: true, theme});
        if (tweet && container.isConnected && this.dataset.id === id && theme === currentTheme()) {
          // Clip the iframe itself so the widget keeps its own layout and margins.
          for (const frame of container.querySelectorAll("iframe")) {
            frame.style.borderRadius = "12px";
            frame.style.clipPath = "inset(0 round 12px)";
          }
          previous?.remove();
          link.hidden = true;
        } else {
          container.remove();
        }
      } catch {
        // Keep the original link if the widget is unavailable or blocked.
        container.remove();
      } finally {
        delete link.dataset.loading;
        if (this.isConnected && theme !== currentTheme()) watch(this);
      }
    }
  });
}
