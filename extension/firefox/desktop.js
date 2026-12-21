// CleanNet Shield <-> CleanNet desktop bridge (Chrome MV3 and Firefox MV2).
//
// When the CleanNet desktop app is running, the extension uses its filter
// engine instead of its own small built-in list, the way AdGuard's browser
// assistant works with the AdGuard desktop client:
//   * before each page commits, it fetches that site's page rules (hiding
//     CSS, extended CSS, scriptlets) from http://127.0.0.1:<port>/cleannet/
//     and injects them: CSS as a user stylesheet the page cannot override,
//     scriptlets + popup guard (runtime.js) in the page's own JS world;
//   * it closes pop-up tabs opened to known pop-up ad domains;
//   * "Block element" and "Pause on site" are sent back to the app, so the
//     rule / allowlist entry applies in every browser and app on the PC.
// This works with or without the app's HTTPS decryption. Without the app the
// extension falls back to its built-in list.
/* global cleannetRuntime */
(function () {
  "use strict";
  // `chrome.*` takes callbacks in both Chrome and Firefox (and returns
  // promises when no callback is given), so it is preferred over `browser.*`.
  const api = typeof chrome !== "undefined" && chrome.runtime ? chrome : browser;
  const isChrome = typeof chrome !== "undefined" && !!chrome.scripting;
  const DEFAULT_PORTS = [49037, 49038, 49039, 49040];
  const PAGE_TTL_MS = 60 * 1000;
  const HELLO_TTL_MS = 15 * 1000;

  const desktop = {
    port: null,
    info: null,
    checkedAt: 0,
    rulesVersion: 0,
    generic: { version: -1, css: "" },
    popupDomains: new Set(),
    popupVersion: -1,
    pages: new Map(), // host -> { at, version, data, promise }
    pending: null
  };
  let prefs = { extensionEnabled: true, pausedHosts: [], desktopPort: 0 };

  function loadPrefs() {
    try {
      api.storage.sync.get({ extensionEnabled: true, pausedHosts: [] }, (cfg) => {
        prefs.extensionEnabled = cfg.extensionEnabled !== false;
        prefs.pausedHosts = Array.isArray(cfg.pausedHosts) ? cfg.pausedHosts : [];
      });
      api.storage.local.get({ desktopPort: 0 }, (cfg) => { prefs.desktopPort = Number(cfg.desktopPort) || 0; });
    } catch (e) { /* storage unavailable */ }
  }
  loadPrefs();
  try {
    api.storage.onChanged.addListener((changes, area) => {
      if (area === "sync" && (changes.extensionEnabled || changes.pausedHosts)) loadPrefs();
    });
  } catch (e) { /* ignore */ }

  function hostOf(url) {
    try {
      const u = new URL(url);
      return /^https?:$/.test(u.protocol) ? u.hostname.toLowerCase() : "";
    } catch (e) { return ""; }
  }
  function pausedHost(host) {
    return prefs.pausedHosts.some((h) => host === h || host.endsWith("." + h));
  }
  function site(host) { return host.split(".").slice(-2).join("."); }

  async function call(port, path, init) {
    const ctrl = typeof AbortController !== "undefined" ? new AbortController() : null;
    const timer = ctrl ? setTimeout(() => ctrl.abort(), 2500) : null;
    try {
      const res = await fetch(`http://127.0.0.1:${port}${path}`, Object.assign({
        cache: "no-store",
        credentials: "omit",
        headers: { "X-CleanNet-Client": "shield", "Content-Type": "application/json" },
        signal: ctrl ? ctrl.signal : undefined
      }, init || {}));
      const body = await res.json().catch(() => ({}));
      if (!res.ok) { const err = new Error(body.error || res.statusText); err.status = res.status; throw err; }
      return body;
    } finally {
      if (timer) clearTimeout(timer);
    }
  }

  // Find the app (cached). Resolves to the hello payload or null.
  async function connect(force) {
    if (!force && desktop.checkedAt && Date.now() - desktop.checkedAt < HELLO_TTL_MS) {
      return desktop.port ? desktop.info : null;
    }
    if (desktop.pending) return desktop.pending;
    desktop.pending = (async () => {
      const ports = [];
      if (desktop.port) ports.push(desktop.port);
      if (prefs.desktopPort) ports.push(prefs.desktopPort);
      DEFAULT_PORTS.forEach((p) => { if (!ports.includes(p)) ports.push(p); });
      for (const port of ports) {
        try {
          const info = await call(port, "/cleannet/v1/hello");
          if (info && info.app === "CleanNet") {
            desktop.port = port;
            desktop.info = info;
            desktop.checkedAt = Date.now();
            if (info.rulesVersion !== desktop.rulesVersion) {
              desktop.rulesVersion = info.rulesVersion;
              desktop.pages.clear();
            }
            if (port !== prefs.desktopPort) api.storage.local.set({ desktopPort: port });
            return info;
          }
        } catch (e) { /* try next port */ }
      }
      desktop.port = null;
      desktop.info = null;
      desktop.checkedAt = Date.now();
      return null;
    })();
    try { return await desktop.pending; } finally { desktop.pending = null; }
  }

  async function ensureShared() {
    if (!desktop.port) return;
    const tasks = [];
    if (desktop.generic.version !== desktop.rulesVersion) {
      tasks.push(call(desktop.port, "/cleannet/v1/generic").then((g) => {
        desktop.generic = { version: desktop.rulesVersion, css: g.css || "" };
      }).catch(() => null));
    }
    if (desktop.popupVersion !== desktop.rulesVersion) {
      tasks.push(call(desktop.port, "/cleannet/v1/popups").then((p) => {
        desktop.popupDomains = new Set(Array.isArray(p.domains) ? p.domains : []);
        desktop.popupVersion = desktop.rulesVersion;
      }).catch(() => null));
    }
    await Promise.all(tasks);
  }

  function pageRules(host) {
    const cached = desktop.pages.get(host);
    if (cached && Date.now() - cached.at < PAGE_TTL_MS) return cached.promise;
    const promise = (async () => {
      const info = await connect(false);
      if (!info) return null;
      await ensureShared();
      try {
        return await call(desktop.port, "/cleannet/v1/page?host=" + encodeURIComponent(host));
      } catch (e) {
        desktop.checkedAt = 0; // app went away; recheck next time
        return null;
      }
    })();
    desktop.pages.set(host, { at: Date.now(), promise });
    if (desktop.pages.size > 300) desktop.pages.delete(desktop.pages.keys().next().value);
    return promise;
  }

  function runtimeConfig(data) {
    return {
      scriptlets: data.scriptlets || [],
      extended: data.extended || [],
      popup: { enabled: !!data.popup, domains: data.popup ? Array.from(desktop.popupDomains) : [] }
    };
  }

  function cssFor(data) {
    let css = data.css || "";
    if (data.generic === "shared") css += desktop.generic.css;
    else if (data.generic === "inline") css += data.genericCss || "";
    return css;
  }

  async function inject(tabId, frameId, data) {
    const css = cssFor(data);
    const cfg = runtimeConfig(data);
    const hasScript = cfg.scriptlets.length || cfg.extended.length || cfg.popup.enabled;
    if (isChrome) {
      const target = { tabId, frameIds: [frameId] };
      const jobs = [];
      if (css) jobs.push(chrome.scripting.insertCSS({ target, css, origin: "USER" }).catch(() => null));
      if (hasScript) {
        jobs.push(chrome.scripting.executeScript({
          target, world: "MAIN", injectImmediately: true, func: cleannetRuntime, args: [cfg]
        }).catch(() => null));
      }
      await Promise.all(jobs);
      return;
    }
    // Firefox: user-origin CSS, and the runtime as a page script.
    if (css) {
      try { await api.tabs.insertCSS(tabId, { code: css, frameId, cssOrigin: "user", runAt: "document_start" }); } catch (e) { /* ignore */ }
    }
    if (hasScript) {
      const source = "(" + cleannetRuntime.toString() + ")(" + JSON.stringify(cfg).replace(/</g, "\\u003c") + ");";
      const code = "(function(){var s=document.createElement('script');s.textContent=" + JSON.stringify(source) +
        ";(document.head||document.documentElement).appendChild(s);s.remove();})();";
      try { await api.tabs.executeScript(tabId, { code, frameId, runAt: "document_start" }); } catch (e) { /* ignore */ }
    }
  }

  function active(host) {
    return host && prefs.extensionEnabled && !pausedHost(host);
  }

  if (api.webNavigation) {
    // Start fetching as early as possible, inject as soon as the document
    // commits (before the page's own scripts run).
    api.webNavigation.onBeforeNavigate.addListener((d) => {
      const host = hostOf(d.url);
      if (active(host)) pageRules(host);
    });
    api.webNavigation.onCommitted.addListener((d) => {
      const host = hostOf(d.url);
      if (!active(host)) return;
      pageRules(host).then((data) => {
        if (!data || data.disabled || data.allowlisted) return;
        inject(d.tabId, d.frameId, data);
      });
    });

    // Pop-up tabs opened by a page to a known pop-up ad domain.
    const openedBy = new Map(); // tabId -> { source host, at }
    api.webNavigation.onCreatedNavigationTarget.addListener((d) => {
      openedBy.set(d.tabId, { source: "", sourceTabId: d.sourceTabId, at: Date.now() });
      checkPopup(d.tabId, d.url);
    });
    api.webNavigation.onBeforeNavigate.addListener((d) => {
      if (d.frameId === 0 && openedBy.has(d.tabId)) checkPopup(d.tabId, d.url);
    });
    function checkPopup(tabId, url) {
      const entry = openedBy.get(tabId);
      if (!entry) return;
      if (Date.now() - entry.at > 5000) { openedBy.delete(tabId); return; }
      const host = hostOf(url);
      if (!host || !prefs.extensionEnabled || !desktop.port) return;
      let h = host;
      let known = false;
      while (h) {
        if (desktop.popupDomains.has(h)) { known = true; break; }
        const i = h.indexOf(".");
        if (i < 0) break;
        h = h.slice(i + 1);
      }
      if (!known) return;
      api.tabs.get(entry.sourceTabId, (src) => {
        void (api.runtime.lastError);
        const sourceHost = src ? hostOf(src.url || "") : "";
        if (sourceHost && (site(sourceHost) === site(host) || pausedHost(sourceHost))) return;
        openedBy.delete(tabId);
        try { api.tabs.remove(tabId); } catch (e) { /* already closed */ }
        try {
          api.storage.local.get({ popupsBlocked: 0 }, (s) => api.storage.local.set({ popupsBlocked: (Number(s.popupsBlocked) || 0) + 1 }));
        } catch (e) { /* ignore */ }
      });
    }
    try { api.tabs.onRemoved.addListener((tabId) => openedBy.delete(tabId)); } catch (e) { /* ignore */ }
  }

  // ---- Site filtering switches from the page's shield button -----------
  // A 30-second pause is kept in pausedHosts plus storage.local.pauseUntil
  // (host -> time), and undone by an alarm, or on the next start if the
  // browser was closed meanwhile.
  function siteKey(host) {
    const h = String(host || "").toLowerCase();
    return /^www\.[^.]+\.[^.]+/.test(h) ? h.slice(4) : h;
  }
  function validHost(host) { return /^[a-z0-9.-]+$/.test(host) && host.includes("."); }

  function setPausedHosts(update) {
    return new Promise((resolve) => {
      api.storage.sync.get({ pausedHosts: [] }, (cfg) => {
        const list = update(Array.isArray(cfg.pausedHosts) ? cfg.pausedHosts.slice() : []);
        api.storage.sync.set({ pausedHosts: list }, () => resolve(list));
      });
    });
  }

  function endExpiredPauses() {
    api.storage.local.get({ pauseUntil: {} }, (data) => {
      const until = data && data.pauseUntil && typeof data.pauseUntil === "object" ? data.pauseUntil : {};
      const now = Date.now();
      const expired = Object.keys(until).filter((h) => !(until[h] > now));
      for (const h of Object.keys(until)) {
        if (until[h] > now) scheduleUnpause(h, until[h]);
      }
      if (!expired.length) return;
      for (const h of expired) delete until[h];
      api.storage.local.set({ pauseUntil: until });
      setPausedHosts((list) => list.filter((h) => !expired.includes(h)));
    });
  }

  function scheduleUnpause(host, when) {
    if (api.alarms && api.alarms.create) {
      try { api.alarms.create("cleannet-unpause:" + host, { when }); return; } catch (e) { /* fall back */ }
    }
    setTimeout(endExpiredPauses, Math.max(0, when - Date.now()) + 50);
  }
  if (api.alarms && api.alarms.onAlarm) {
    api.alarms.onAlarm.addListener((alarm) => {
      if (alarm && String(alarm.name).startsWith("cleannet-unpause:")) endExpiredPauses();
    });
  }
  endExpiredPauses();

  async function desktopCall(path, body) {
    const info = await connect(false);
    if (!info) return { offline: true };
    try {
      await call(desktop.port, path, { method: "POST", body: JSON.stringify(body) });
      desktop.pages.clear();
      return { ok: true };
    } catch (e) {
      return { ok: false, error: String(e.message || e), status: e.status };
    }
  }

  async function setSiteFiltering(host, filter) {
    const key = siteKey(host);
    if (!validHost(key)) return { ok: false, error: "This page cannot be changed." };
    const app = await desktopCall("/cleannet/v1/allowlist", { host: key, allow: !filter });
    if (app.status === 403) return { ok: false, error: app.error || "This site is blocked by a CleanNet rule." };
    await setPausedHosts((list) => filter
      ? list.filter((h) => !(host === h || host.endsWith("." + h) || key === h))
      : (list.includes(key) ? list : list.concat(key)));
    if (filter) {
      api.storage.local.get({ pauseUntil: {} }, (data) => {
        const until = (data && data.pauseUntil) || {};
        if (key in until) { delete until[key]; api.storage.local.set({ pauseUntil: until }); }
      });
    }
    return { ok: true };
  }

  async function pauseSite(host, seconds) {
    const key = siteKey(host);
    if (!validHost(key)) return { ok: false, error: "This page cannot be paused." };
    const secs = Math.min(600, Math.max(1, Number(seconds) || 30));
    const app = await desktopCall("/cleannet/v1/pause", { host: key, seconds: secs });
    if (app.status === 403) return { ok: false, error: app.error || "This site is blocked by a CleanNet rule." };
    const when = Date.now() + secs * 1000;
    await new Promise((resolve) => api.storage.local.get({ pauseUntil: {} }, (data) => {
      const until = (data && data.pauseUntil) || {};
      until[key] = when;
      api.storage.local.set({ pauseUntil: until }, resolve);
    }));
    await setPausedHosts((list) => (list.includes(key) ? list : list.concat(key)));
    scheduleUnpause(key, when);
    return { ok: true };
  }

  // Messages from the popup and the element picker.
  api.runtime.onMessage.addListener((msg, sender, reply) => {
    if (!msg || typeof msg.type !== "string") return false;
    if (msg.type === "cleannet-site-filter") {
      setSiteFiltering(String(msg.host || ""), !!msg.filter).then(reply, (e) => reply({ ok: false, error: String(e) }));
      return true;
    }
    if (msg.type === "cleannet-pause-site") {
      pauseSite(String(msg.host || ""), msg.seconds).then(reply, (e) => reply({ ok: false, error: String(e) }));
      return true;
    }
    if (msg.type === "cleannet-desktop-status") {
      connect(!!msg.refresh).then((info) => reply({ connected: !!info, port: desktop.port, info }));
      return true;
    }
    if (msg.type === "cleannet-desktop-rule") {
      connect(false).then(async (info) => {
        if (!info) { reply({ ok: false, offline: true }); return; }
        try {
          await call(desktop.port, "/cleannet/v1/rule", { method: "POST", body: JSON.stringify({ rule: String(msg.rule || "") }) });
          desktop.pages.clear();
          reply({ ok: true });
        } catch (e) { reply({ ok: false, error: String(e.message || e) }); }
      });
      return true;
    }
    if (msg.type === "cleannet-desktop-allowlist") {
      connect(false).then(async (info) => {
        if (!info) { reply({ ok: false, offline: true }); return; }
        try {
          await call(desktop.port, "/cleannet/v1/allowlist", { method: "POST", body: JSON.stringify({ host: String(msg.host || ""), allow: !!msg.allow }) });
          desktop.pages.clear();
          reply({ ok: true });
        } catch (e) { reply({ ok: false, error: String(e.message || e), status: e.status }); }
      });
      return true;
    }
    return false;
  });

  connect(true);
})();
