// CleanNet Shield — page cleanup, per-site pause support and the manual
// "Block element" picker. Runs on every page in both Chrome and Firefox.
(() => {
  const api = typeof browser !== "undefined" && browser.storage ? browser : chrome;
  const HOST = location.hostname.toLowerCase();

  const SELECTORS = [
    "ins.adsbygoogle",
    "[id^='google_ads_iframe']",
    "iframe[src*='doubleclick.net']",
    "iframe[src*='googlesyndication.com']",
    "iframe[src*='amazon-adsystem.com']",
    ".ad-slot", ".ad-banner", ".advertisement",
    "[id^='div-gpt-ad']", "[id^='ad-slot']", "[data-ad-slot]",
    ".adsbygoogle", ".ad-container", ".ad-wrapper", ".sponsored-content",
    ".adbox", ".banner_ads", ".adsbox", ".textads", ".text-ad", ".text-ads",
    ".ad-box", ".ad-unit", ".ad-zone", ".ad-placement", ".ad-placeholder", ".sponsored-ad"
  ];

  let paused = false;
  let observer = null;
  let baseStyleEl = null;
  let styleEl = null;
  let picking = false;
  let highlighted = null;
  let previousOutline = "";
  let previousOffset = "";
  let hint = null;

  function isPaused(host, list) {
    if (!Array.isArray(list)) return false;
    return list.some((item) => host === item || host.endsWith("." + item));
  }

  function getPrefs(callback) {
    try {
      const result = api.storage.sync.get({ extensionEnabled: true, pausedHosts: [], userSelectors: {}, showAssistant: true }, callback);
      if (result && typeof result.then === "function") result.then(callback).catch(() => {});
    } catch (e) { /* storage unavailable */ }
  }

  function applyBaseCosmetics(active) {
    if (!baseStyleEl) {
      baseStyleEl = document.createElement("style");
      baseStyleEl.id = "cleannet-cosmetics";
      (document.head || document.documentElement).appendChild(baseStyleEl);
    }
    baseStyleEl.textContent = active ? `${SELECTORS.join(",")}{display:none!important;}` : "";
  }

  function applySelectors(selectors) {
    if (!styleEl) {
      styleEl = document.createElement("style");
      styleEl.id = "cleannet-user-cosmetics";
      (document.head || document.documentElement).appendChild(styleEl);
    }
    styleEl.textContent = (selectors || [])
      .filter((selector) => typeof selector === "string" && selector && !/[{}]/.test(selector))
      .map((selector) => `${selector}{display:none!important;}`)
      .join("");
  }

  // Elements are hidden with CSS, never removed: removing nodes the page's
  // own scripts still reference is a common cause of broken sites. The
  // full per-site rules come from the CleanNet app (desktop.js).
  function startCleanup() {
    applyBaseCosmetics(true);
  }

  // ---- CleanNet Assistant (shield button in the page corner) -------------
  const TOP = window.top === window && /^https?:$/.test(location.protocol);
  let assistant = null;
  const runtimeApi = typeof chrome !== "undefined" && chrome.runtime ? chrome.runtime : api.runtime;

  function ask(message) {
    return new Promise((resolve) => {
      try {
        runtimeApi.sendMessage(message, (res) => {
          void (runtimeApi.lastError);
          resolve(res || { ok: false, error: "CleanNet Shield did not answer. Reload the page and try again." });
        });
      } catch (e) {
        resolve({ ok: false, error: "CleanNet Shield was updated. Reload the page and try again." });
      }
    });
  }

  function assistantAct(name, value) {
    if (name === "filter") return ask({ type: "cleannet-site-filter", host: HOST, filter: !!value });
    if (name === "pause") return ask({ type: "cleannet-pause-site", host: HOST, seconds: Number(value) || 30 });
    if (name === "rule") {
      return new Promise((resolve) => saveSelector(String(value || ""), (saved) => {
        resolve({ ok: true, message: saved ? "Blocked. Saved to CleanNet's User rules too." : "Blocked. CleanNet Shield will hide it on this site." });
      }));
    }
    return Promise.resolve({ ok: false, error: "Unknown action" });
  }

  function updateAssistant(cfg) {
    if (!TOP || typeof cleannetAssistant !== "function") return;
    const show = cfg.extensionEnabled !== false && cfg.showAssistant !== false;
    if (!show) {
      if (assistant) { assistant.remove(); assistant = null; }
      if (document.documentElement) document.documentElement.removeAttribute("data-cleannet-shield");
      return;
    }
    if (assistant) {
      assistant.setFiltering(!paused);
      return;
    }
    assistant = cleannetAssistant({
      source: "extension",
      host: HOST,
      filtering: !paused,
      act: assistantAct,
      prefs: {
        get(cb) {
          try { api.storage.local.get({ assistantCorner: "" }, (v) => cb({ corner: v && v.assistantCorner })); } catch (e) { cb({}); }
        },
        set(values) {
          try { api.storage.local.set({ assistantCorner: values.corner || "" }); } catch (e) { /* ignore */ }
        }
      }
    });
  }
  // Claim the page at once so the app's own copy of the button steps aside.
  if (TOP && document.documentElement) document.documentElement.setAttribute("data-cleannet-shield", "1");

  function refresh() {
    applyBaseCosmetics(true);
    getPrefs((cfg) => {
      paused = cfg.extensionEnabled === false || isPaused(HOST, cfg.pausedHosts || []);
      updateAssistant(cfg);
      const map = cfg.userSelectors && typeof cfg.userSelectors === "object" ? cfg.userSelectors : {};
      applyBaseCosmetics(!paused);
      applySelectors(paused ? [] : (Array.isArray(map[HOST]) ? map[HOST] : []));
      if (paused) {
        if (observer) { observer.disconnect(); observer = null; }
      } else {
        startCleanup();
      }
    });
  }

  // ---- Element picker ---------------------------------------------------
  function showHint(text, hideAfter) {
    if (!hint) {
      hint = document.createElement("div");
      hint.id = "cleannet-pick-hint";
      hint.style.cssText = "position:fixed;z-index:2147483647;left:50%;top:16px;transform:translateX(-50%);background:#0c0f0d;color:#e9f5ee;border:1px solid #22e48a;border-radius:8px;padding:8px 12px;font:13px 'Segoe UI',sans-serif;box-shadow:0 6px 24px rgba(0,0,0,.45);pointer-events:none;max-width:80vw;";
      document.documentElement.appendChild(hint);
    }
    hint.textContent = text;
    hint.style.display = "block";
    if (hideAfter) setTimeout(() => { if (hint) hint.style.display = "none"; }, hideAfter);
  }

  function setHighlight(el) {
    if (highlighted === el) return;
    if (highlighted) {
      highlighted.style.outline = previousOutline;
      highlighted.style.outlineOffset = previousOffset;
    }
    highlighted = el;
    if (el) {
      previousOutline = el.style.outline;
      previousOffset = el.style.outlineOffset;
      el.style.outline = "2px solid #22e48a";
      el.style.outlineOffset = "-2px";
    }
  }

  function selectorFor(el) {
    const parts = [];
    let node = el;
    while (node && node.nodeType === 1 && parts.length < 7) {
      if (node.id) {
        const id = "#" + CSS.escape(node.id);
        if (document.querySelectorAll(id).length === 1) {
          parts.unshift(id);
          break;
        }
      }
      let part = node.tagName.toLowerCase();
      const classes = Array.from(node.classList)
        .filter((name) => /^[A-Za-z0-9_-]+$/.test(name))
        .slice(0, 2);
      if (classes.length) part += "." + classes.map((name) => CSS.escape(name)).join(".");
      const parent = node.parentElement;
      if (parent) {
        const same = Array.from(parent.children).filter((child) => child.tagName === node.tagName);
        if (same.length > 1) part += ":nth-of-type(" + (same.indexOf(node) + 1) + ")";
      }
      parts.unshift(part);
      if (!parent || parent === document.body || parent === document.documentElement) break;
      node = parent;
    }
    const selector = parts.join(" > ");
    try {
      if (selector && document.querySelector(selector) === el) return selector;
    } catch (e) { /* invalid selector */ }
    return null;
  }

  function stopPicker() {
    picking = false;
    document.removeEventListener("mousemove", onMove, true);
    document.removeEventListener("click", onClick, true);
    document.removeEventListener("keydown", onKey, true);
    setHighlight(null);
    if (hint) hint.style.display = "none";
  }

  function onMove(event) {
    if (!picking) return;
    const el = event.target;
    if (!el || el === document.documentElement || el === document.body || el === hint) return;
    setHighlight(el);
  }

  function onClick(event) {
    if (!picking) return;
    event.preventDefault();
    event.stopPropagation();
    event.stopImmediatePropagation();
    const el = event.target;
    const selector = selectorFor(el);
    stopPicker();
    if (!selector) {
      showHint("Could not identify that element", 1600);
      return;
    }
    showHint("Element blocked", 1400);
    saveSelector(selector, (saved) => {
      if (saved) showHint("Element blocked and saved to CleanNet user rules", 1800);
    });
  }

  // Store a picked selector for this site, and send it to the CleanNet app
  // as a user rule too, so it applies everywhere and shows up in the app's
  // User rules. `done(savedInApp)`.
  function saveSelector(selector, done) {
    if (!selector || /[{}]/.test(selector)) { done(false); return; }
    getPrefs((cfg) => {
      const map = cfg.userSelectors && typeof cfg.userSelectors === "object" ? cfg.userSelectors : {};
      const list = Array.isArray(map[HOST]) ? map[HOST].slice() : [];
      if (!list.includes(selector)) list.push(selector);
      map[HOST] = list;
      api.storage.sync.set({ userSelectors: map }, () => {
        applySelectors(paused ? [] : list);
        try {
          runtimeApi.sendMessage({ type: "cleannet-desktop-rule", rule: HOST + "##" + selector }, (res) => {
            void (runtimeApi.lastError);
            done(!!(res && res.ok));
          });
        } catch (e) { done(false); }
      });
    });
  }

  function onKey(event) {
    if (event.key === "Escape") {
      event.preventDefault();
      stopPicker();
    }
  }

  function startPicker() {
    if (picking) return;
    picking = true;
    showHint("Click an element to block it. Press Esc to cancel.");
    document.addEventListener("mousemove", onMove, true);
    document.addEventListener("click", onClick, true);
    document.addEventListener("keydown", onKey, true);
  }

  api.runtime.onMessage.addListener((message) => {
    if (message && message.type === "cleannet-pick") startPicker();
  });

  try {
    api.storage.onChanged.addListener((changes, area) => {
      if (area === "sync" && (changes.extensionEnabled || changes.pausedHosts || changes.userSelectors || changes.showAssistant)) refresh();
    });
  } catch (e) { /* storage events unavailable */ }

  refresh();
})();
