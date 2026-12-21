// CleanNet Shield popup: power switch, live stats & sparkline graph,
// YouTube/SponsorBlock/Network/EXE toggles, per-site pause and element picker.
const store = (typeof browser !== "undefined" && browser.storage)
  ? browser.storage.sync
  : ((typeof chrome !== "undefined" && chrome.storage) ? chrome.storage.sync : null);
const localStore = (typeof browser !== "undefined" && browser.storage)
  ? browser.storage.local
  : ((typeof chrome !== "undefined" && chrome.storage) ? chrome.storage.local : null);
const tabsApi = (typeof chrome !== "undefined" && chrome.tabs)
  ? chrome.tabs
  : ((typeof browser !== "undefined" && browser.tabs) ? browser.tabs : null);
const runtimeApi = (typeof chrome !== "undefined" && chrome.runtime)
  ? chrome.runtime
  : ((typeof browser !== "undefined" && browser.runtime) ? browser.runtime : null);
const dnr = (typeof chrome !== "undefined" && chrome.declarativeNetRequest) ? chrome.declarativeNetRequest : null;
const PAUSE_RULE_BASE = 100000;
const HISTORY_LEN = 14;

const powerBtn = document.getElementById("powerBtn");
const powerTitle = document.getElementById("powerTitle");
const statusPill = document.getElementById("statusPill");
const block = document.getElementById("blockYoutube");
const sponsor = document.getElementById("sponsorblock");
const blockNet = document.getElementById("blockNetwork");
const blockExeEl = document.getElementById("blockExe");
const showAssistantEl = document.getElementById("showAssistant");
const countEl = document.getElementById("blockedCount");
const totalEl = document.getElementById("totalBlocked");
const graphSvg = document.getElementById("statsGraph");
const graphPeakEl = document.getElementById("graphPeak");
const siteEl = document.getElementById("siteHost");
const pauseEl = document.getElementById("pauseSite");
const pauseStateEl = document.getElementById("pauseState");
const pickEl = document.getElementById("pickElement");
const desktopLine = document.getElementById("desktopLine");
const desktopText = document.getElementById("desktopText");

let activeTab = null;
let host = "";
let paused = false;
let extensionEnabled = true;
let lastTabCount = null;

function storageGet(area, defaults) {
  return new Promise((resolve) => {
    if (!area) { resolve(defaults); return; }
    try {
      const result = area.get(defaults);
      if (result && typeof result.then === "function") {
        result.then(resolve).catch(() => resolve(defaults));
      } else {
        area.get(defaults, resolve);
      }
    } catch (e) { resolve(defaults); }
  });
}

function storageSet(area, values) {
  return new Promise((resolve) => {
    if (!area) { resolve(); return; }
    try {
      const result = area.set(values);
      if (result && typeof result.then === "function") result.then(resolve).catch(() => resolve());
      else area.set(values, resolve);
    } catch (e) { resolve(); }
  });
}

function queryTabs() {
  return new Promise((resolve) => {
    if (!tabsApi) { resolve([]); return; }
    try {
      const result = tabsApi.query({ active: true, currentWindow: true });
      if (result && typeof result.then === "function") result.then(resolve).catch(() => resolve([]));
      else tabsApi.query({ active: true, currentWindow: true }, resolve);
    } catch (e) { resolve([]); }
  });
}

function hostOf(url) {
  try { return new URL(url).hostname.toLowerCase(); } catch (e) { return ""; }
}

function isPausedHost(value, list) {
  if (!Array.isArray(list)) return false;
  return list.some((item) => value === item || value.endsWith("." + item));
}

function formatTotal(n) {
  const num = Number(n) || 0;
  if (num >= 1000000) return (num / 1000000).toFixed(1).replace(/\.0$/, "") + "M";
  if (num >= 10000) return (num / 1000).toFixed(1).replace(/\.0$/, "") + "k";
  return String(num);
}

function renderGraph(history) {
  if (!graphSvg) return;
  const values = Array.isArray(history) && history.length ? history.slice(-HISTORY_LEN) : [];
  while (values.length < HISTORY_LEN) values.unshift(0);
  const max = Math.max(1, ...values);
  if (graphPeakEl) graphPeakEl.textContent = `peak ${Math.max(0, ...values)}`;
  const w = 260;
  const h = 48;
  const padY = 5;
  const stepX = w / (values.length - 1);
  const pts = values.map((v, i) => {
    const x = +(i * stepX).toFixed(1);
    const y = +(h - padY - ((v / max) * (h - padY * 2))).toFixed(1);
    return [x, y];
  });
  const line = pts.map(([x, y]) => `${x},${y}`).join(" ");
  const area = `0,${h} ${line} ${w},${h}`;
  const color = extensionEnabled ? "#22e48a" : "#ef4444";
  const fill = extensionEnabled ? "rgba(34,228,138,0.18)" : "rgba(239,68,68,0.16)";
  graphSvg.innerHTML =
    `<line x1="0" y1="${h - padY}" x2="${w}" y2="${h - padY}" stroke="#212c25" stroke-dasharray="3 3" stroke-width="1"/>` +
    `<line x1="0" y1="${(h / 2).toFixed(1)}" x2="${w}" y2="${(h / 2).toFixed(1)}" stroke="#1b241e" stroke-dasharray="3 3" stroke-width="1"/>` +
    `<polygon points="${area}" fill="${fill}"/>` +
    `<polyline points="${line}" fill="none" stroke="${color}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>`;
}

function updatePowerUi() {
  document.body.classList.toggle("is-off", !extensionEnabled);
  if (powerTitle) {
    if (!extensionEnabled) powerTitle.textContent = "Protection is off";
    else if (paused) powerTitle.textContent = "Paused on this site";
    else powerTitle.textContent = "Protection is active";
  }
  if (statusPill) {
    if (!extensionEnabled) statusPill.textContent = "Off";
    else if (paused) statusPill.textContent = "Paused";
    else statusPill.textContent = "Active";
  }
}

function updatePauseUi() {
  if (!pauseEl) return;
  pauseEl.disabled = !host;
  pauseEl.textContent = paused ? "Resume" : "Pause on site";
  if (pauseStateEl) pauseStateEl.textContent = paused ? "paused" : (extensionEnabled ? "active" : "off");
  updatePowerUi();
}

async function updateStats() {
  let tabCount = null;
  if (activeTab) {
    try {
      if (dnr && dnr.getMatchedRules) {
        const result = await dnr.getMatchedRules({ tabId: activeTab.id });
        const info = result && result.rulesMatchedInfo ? result.rulesMatchedInfo : [];
        tabCount = info.filter((item) => !item.rule || item.rule.ruleId < PAUSE_RULE_BASE).length;
        if (countEl) countEl.textContent = String(tabCount);
      } else if (runtimeApi && runtimeApi.sendMessage) {
        await new Promise((resolve) => {
          runtimeApi.sendMessage({ type: "cleannet-stats", tabId: activeTab.id }, (response) => {
            if (chrome.runtime && chrome.runtime.lastError) { resolve(); return; }
            if (response) {
              if (typeof response.blocked === "number" && countEl) countEl.textContent = String(response.blocked);
              if (typeof response.totalBlocked === "number" && totalEl) totalEl.textContent = formatTotal(response.totalBlocked);
              if (Array.isArray(response.history)) renderGraph(response.history);
            }
            resolve();
          });
        });
        return;
      }
    } catch (e) {
      if (countEl) countEl.textContent = "—";
    }
  } else if (countEl) {
    countEl.textContent = "—";
  }

  const localData = await storageGet(localStore, { totalBlocked: 0, blockHistory: [] });
  let total = Number(localData.totalBlocked) || 0;
  const hist = Array.isArray(localData.blockHistory) ? localData.blockHistory.slice(-HISTORY_LEN) : [];
  while (hist.length < HISTORY_LEN) hist.unshift(0);

  // If onRuleMatchedDebug is inactive (packed extension), fold live tab count deltas into stats.
  if (typeof tabCount === "number") {
    if (lastTabCount !== null && tabCount > lastTabCount && total === 0) {
      const delta = tabCount - lastTabCount;
      total += delta;
      hist[hist.length - 1] = (Number(hist[hist.length - 1]) || 0) + delta;
      await storageSet(localStore, { totalBlocked: total, blockHistory: hist });
    }
    if (total < tabCount) total = tabCount;
    if (tabCount > 0 && hist.every((v) => v === 0)) hist[hist.length - 1] = tabCount;
    lastTabCount = tabCount;
  }

  if (totalEl) totalEl.textContent = formatTotal(total);
  renderGraph(hist);
}

async function togglePower() {
  extensionEnabled = !extensionEnabled;
  await storageSet(store, { extensionEnabled });
  updatePauseUi();
  updateStats();
  if (activeTab && tabsApi && tabsApi.reload) {
    try { tabsApi.reload(activeTab.id); } catch (e) { /* restricted page */ }
  }
}

function sendRuntime(message) {
  return new Promise((resolve) => {
    if (!runtimeApi || !runtimeApi.sendMessage) { resolve(null); return; }
    try {
      runtimeApi.sendMessage(message, (response) => {
        void (typeof chrome !== "undefined" && chrome.runtime && chrome.runtime.lastError);
        resolve(response || null);
      });
    } catch (e) { resolve(null); }
  });
}

function setDesktopLine(text, mode) {
  if (!desktopLine || !desktopText) return;
  desktopText.textContent = text;
  desktopLine.classList.toggle("on", mode === "on");
  desktopLine.classList.toggle("warn", mode === "warn");
}

async function refreshDesktop() {
  const status = await sendRuntime({ type: "cleannet-desktop-status", refresh: true });
  if (!status || !status.connected) {
    setDesktopLine("CleanNet app not running: using the extension's basic list", "off");
    return;
  }
  const info = status.info || {};
  if (!info.running) {
    setDesktopLine("CleanNet app found, but protection is off in the app", "warn");
    return;
  }
  setDesktopLine("Connected to CleanNet: full filter lists, page rules and pop-up blocking", "on");
}

async function togglePause() {
  if (!host) return;
  const cfg = await storageGet(store, { pausedHosts: [] });
  let list = Array.isArray(cfg.pausedHosts) ? cfg.pausedHosts.slice() : [];
  const nextPaused = !paused;
  if (nextPaused) {
    if (!list.includes(host)) list.push(host);
  } else {
    list = list.filter((item) => !(host === item || host.endsWith("." + item)));
  }
  // Also tell the desktop app, so the site is allowlisted there too (like
  // AdGuard's "Do not filter this website").
  const result = await sendRuntime({ type: "cleannet-desktop-allowlist", host, allow: nextPaused });
  if (result && result.status === 403) {
    setDesktopLine(result.error || "This site is blocked by a CleanNet rule.", "warn");
    return;
  }
  await storageSet(store, { pausedHosts: list });
  paused = nextPaused;
  updatePauseUi();
  if (activeTab && tabsApi && tabsApi.reload) {
    try { tabsApi.reload(activeTab.id); } catch (e) { /* restricted page */ }
  }
}

async function init() {
  if (store) {
    const cfg = await storageGet(store, {
      extensionEnabled: true,
      blockYoutube: true,
      sponsorblock: true,
      blockNetwork: true,
      blockExe: true,
      showAssistant: true,
      pausedHosts: []
    });
    extensionEnabled = cfg.extensionEnabled !== false;
    if (block) block.checked = cfg.blockYoutube !== false;
    if (sponsor) sponsor.checked = cfg.sponsorblock !== false;
    if (blockNet) blockNet.checked = cfg.blockNetwork !== false;
    if (blockExeEl) blockExeEl.checked = cfg.blockExe !== false;
    if (showAssistantEl) showAssistantEl.checked = cfg.showAssistant !== false;
    const tabs = await queryTabs();
    activeTab = tabs && tabs[0] ? tabs[0] : null;
    host = activeTab ? hostOf(activeTab.url || "") : "";
    paused = isPausedHost(host, cfg.pausedHosts);
    if (siteEl) siteEl.textContent = host || "This page";
    updatePauseUi();
    if (pickEl) pickEl.disabled = !activeTab;
  }
  if (powerBtn) powerBtn.addEventListener("click", togglePower);
  if (block) block.addEventListener("change", () => storageSet(store, { blockYoutube: block.checked }));
  if (sponsor) sponsor.addEventListener("change", () => storageSet(store, { sponsorblock: sponsor.checked }));
  if (blockNet) blockNet.addEventListener("change", () => storageSet(store, { blockNetwork: blockNet.checked }));
  if (blockExeEl) blockExeEl.addEventListener("change", () => storageSet(store, { blockExe: blockExeEl.checked }));
  if (showAssistantEl) showAssistantEl.addEventListener("change", () => storageSet(store, { showAssistant: showAssistantEl.checked }));
  if (pauseEl) pauseEl.addEventListener("click", togglePause);
  if (pickEl) {
    pickEl.addEventListener("click", () => {
      if (!activeTab || !tabsApi || !tabsApi.sendMessage) return;
      try {
        tabsApi.sendMessage(activeTab.id, { type: "cleannet-pick" }, () => {
          void (chrome.runtime && chrome.runtime.lastError);
          window.close();
        });
      } catch (e) {
        window.close();
      }
    });
  }
  updateStats();
  setInterval(updateStats, 1000);
  refreshDesktop();
}

init();
