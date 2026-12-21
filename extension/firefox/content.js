// CleanNet Shield — YouTube content script (Firefox MV2).
// Injects page-hook.js synchronously at document_start so player hooks run
// before YouTube's inline scripts, then syncs popup settings via postMessage.
(() => {
  const storage = (typeof browser !== "undefined" && browser.storage)
    ? browser.storage
    : ((typeof chrome !== "undefined" && chrome.storage) ? chrome.storage : null);
  const runtime = (typeof browser !== "undefined" && browser.runtime)
    ? browser.runtime
    : chrome.runtime;
  const DEFAULTS = { extensionEnabled: true, blockYoutube: true, sponsorblock: true };

  const script = document.createElement("script");
  script.src = runtime.getURL("page-hook.js");
  script.onload = () => script.remove();
  (document.head || document.documentElement).appendChild(script);

  const loadConfig = () => new Promise((resolve) => {
    if (!storage || !storage.sync) {
      resolve(DEFAULTS);
      return;
    }
    try {
      const result = storage.sync.get(DEFAULTS);
      if (result && typeof result.then === "function") {
        result
          .then((cfg) => resolve({ ...DEFAULTS, ...(cfg || {}) }))
          .catch(() => resolve(DEFAULTS));
      } else {
        storage.sync.get(DEFAULTS, (cfg) => resolve({ ...DEFAULTS, ...(cfg || {}) }));
      }
    } catch (e) {
      resolve(DEFAULTS);
    }
  });

  const TOAST_BLOCK_RE = /experiencing interruptions|ad blockers?|find out why/i;

  const isBlockedToastNode = (el) => {
    const parts = [
      el.textContent,
      typeof el.text === "string" ? el.text : "",
      el.shadowRoot && el.shadowRoot.textContent
    ];
    if (TOAST_BLOCK_RE.test(parts.filter(Boolean).join(" "))) return true;
    try {
      if (el.querySelector && el.querySelector('a[href*="3037019"], a[href*="interruptions"]')) return true;
      if (el.shadowRoot && el.shadowRoot.querySelector('a[href*="3037019"], a[href*="interruptions"]')) return true;
    } catch (e) { /* ignore */ }
    return false;
  };

  const hideSingletonToast = (toast) => {
    if (!toast) return;
    if (!toast.classList.contains("cleannet-blocked-toast")) {
      toast.classList.add("cleannet-blocked-toast");
    }
    if (toast.style.getPropertyValue("display") !== "none") {
      toast.style.setProperty("display", "none", "important");
    }
    if (toast.hasAttribute("opened")) {
      toast.removeAttribute("opened");
    }
    try {
      if ("opened" in toast && toast.opened) toast.opened = false;
      if (typeof toast.close === "function") toast.close();
      else if (typeof toast.hide === "function") toast.hide();
    } catch (e) { /* ignore */ }
  };

  const kill = () => {
    document.querySelectorAll(
      ".video-ads, ad-slot-renderer, ytd-display-ad-renderer, ytd-ad-slot-renderer, ytd-in-feed-ad-layout-renderer, ytd-promoted-sparkles-web-renderer, ytd-promoted-video-renderer, ytd-banner-promo-renderer, ytd-statement-banner-renderer, ytd-brand-video-singleton-renderer, ytd-brand-video-shelf-renderer, ytd-companion-slot-renderer, ytd-action-companion-ad-renderer, #masthead-ad, #player-ads"
    ).forEach((el) => {
      const container = el.closest(
        "ytd-rich-item-renderer, ytd-rich-section-renderer, ytd-reel-video-renderer"
      );
      (container || el).remove();
    });
    document.querySelectorAll("ytd-enforcement-message-view-model").forEach((el) => {
      const dialog = el.closest("tp-yt-paper-dialog");
      (dialog || el).remove();
    });
    document.querySelectorAll(
      "tp-yt-paper-toast, yt-toast, ytd-notification-action-renderer, yt-notification-action-renderer, ytd-notification-multi-action-renderer, yt-mealbar-promo-renderer, ytd-mealbar-promo-renderer, [role='alert']"
    ).forEach((el) => {
      const tag = el.tagName ? el.tagName.toLowerCase() : "";
      const isToastHost = tag === "tp-yt-paper-toast" || tag === "yt-toast";
      if (isBlockedToastNode(el)) {
        const toastHost = isToastHost ? el : el.closest("tp-yt-paper-toast, yt-toast");
        hideSingletonToast(toastHost || el);
        if (!isToastHost) el.remove();
      } else if (isToastHost && el.classList.contains("cleannet-blocked-toast")) {
        const text = ((el.textContent || "") + " " + (typeof el.text === "string" ? el.text : "")).trim();
        if (text.length > 0) {
          el.classList.remove("cleannet-blocked-toast");
          el.style.removeProperty("display");
        }
      }
    });
  };

  let observer = null;

  const applyConfig = (cfg) => {
    const enabled = cfg.extensionEnabled !== false;
    const yt = enabled && cfg.blockYoutube !== false;
    const sb = enabled && cfg.sponsorblock !== false;
    window.postMessage({ type: "cleannet-yt-config", yt, sb }, "*");
    if (yt) {
      document.documentElement.classList.add("cleannet-yt-ads");
      kill();
      if (!observer) {
        observer = new MutationObserver(kill);
        observer.observe(document.documentElement, {
          childList: true,
          subtree: true,
          attributes: true,
          characterData: true,
          attributeFilter: ["opened", "hidden", "aria-hidden", "style", "class"]
        });
      }
    } else {
      document.documentElement.classList.remove("cleannet-yt-ads");
      if (observer) {
        observer.disconnect();
        observer = null;
      }
    }
  };

  loadConfig().then(applyConfig);

  try {
    if (storage && storage.onChanged) {
      storage.onChanged.addListener((changes, area) => {
        if (area === "sync" && (changes.extensionEnabled || changes.blockYoutube || changes.sponsorblock)) {
          loadConfig().then(applyConfig);
        }
      });
    }
  } catch (e) { /* storage listener unavailable */ }
})();
