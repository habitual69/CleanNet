// CleanNet Shield — Firefox MV2 network blocking via webRequest.
// CLEANNET_DOMAINS / CLEANNET_URL_PATHS / CLEANNET_AD_LABELS /
// CLEANNET_TRACKER_LABELS come from blocklist.js.
const api = typeof browser !== "undefined" ? browser : chrome;

const EXECUTABLE = /\.(exe|msi|msix|dmg|pkg)(?:[?#]|$)/i;
const LABELS = CLEANNET_AD_LABELS.concat(CLEANNET_TRACKER_LABELS);
const HISTORY_LEN = 14;

let extensionEnabled = true;
let blockNetwork = true;
let blockExe = true;
let paused = new Set();
const blockedByTab = new Map();
let totalBlocked = 0;
let blockHistory = new Array(HISTORY_LEN).fill(0);

function loadState() {
  api.storage.sync.get(
    { extensionEnabled: true, blockNetwork: true, blockExe: true, pausedHosts: [] },
    (cfg) => {
      extensionEnabled = cfg.extensionEnabled !== false;
      blockNetwork = cfg.blockNetwork !== false;
      blockExe = cfg.blockExe !== false;
      paused = new Set(Array.isArray(cfg.pausedHosts) ? cfg.pausedHosts : []);
    }
  );
  api.storage.local.get({ totalBlocked: 0, blockHistory: [] }, (data) => {
    totalBlocked = Number(data.totalBlocked) || 0;
    if (Array.isArray(data.blockHistory) && data.blockHistory.length) {
      blockHistory = data.blockHistory.slice(-HISTORY_LEN);
      while (blockHistory.length < HISTORY_LEN) blockHistory.unshift(0);
    }
  });
}

function recordBlock(tabId) {
  totalBlocked += 1;
  blockHistory[blockHistory.length - 1] = (blockHistory[blockHistory.length - 1] || 0) + 1;
  api.storage.local.set({ totalBlocked, blockHistory });
  if (tabId >= 0) {
    blockedByTab.set(tabId, (blockedByTab.get(tabId) || 0) + 1);
  }
}

setInterval(() => {
  blockHistory.push(0);
  if (blockHistory.length > HISTORY_LEN) blockHistory.shift();
}, 5000);

loadState();
api.storage.onChanged.addListener((changes, area) => {
  if (area === "sync" && (changes.pausedHosts || changes.extensionEnabled || changes.blockNetwork || changes.blockExe)) {
    loadState();
  }
});

function isPaused(host) {
  if (paused.has(host)) return true;
  for (const item of paused) {
    if (host.endsWith("." + item)) return true;
  }
  return false;
}

function initiatorHost(details) {
  try {
    const url = details.originUrl || details.documentUrl || "";
    if (url) return new URL(url).hostname.toLowerCase();
  } catch (e) { /* no initiator */ }
  return "";
}

function labelMatch(label) {
  if (!label) return false;
  for (const key of LABELS) {
    if (label === key) return true;
    if (!label.startsWith(key)) continue;
    const rest = label.slice(key.length);
    if (rest.startsWith("-") || /^\d/.test(rest)) return true;
  }
  return false;
}

const isAd = (url) => {
  try {
    const parsed = new URL(url);
    if (blockExe && EXECUTABLE.test(parsed.pathname + parsed.search)) return true;
    if (!blockNetwork) return false;
    const host = parsed.hostname.toLowerCase();
    if (isPaused(host)) return false;
    if (CLEANNET_DOMAINS.some((d) => host === d || host.endsWith("." + d))) return true;
    const pathLower = (parsed.pathname || "").toLowerCase();
    if (typeof CLEANNET_URL_PATHS !== "undefined" && CLEANNET_URL_PATHS.some(([h, prefix]) =>
      (host === h || host.endsWith("." + h)) && pathLower.startsWith(prefix)
    )) return true;
    return host.split(".").some(labelMatch);
  } catch (e) {
    return false;
  }
};

api.downloads.onCreated.addListener((item) => {
  if (!extensionEnabled || !blockExe) return;
  if (item && (!item.state || item.state === "in_progress") &&
    (EXECUTABLE.test(item.filename || "") || EXECUTABLE.test(item.url || ""))) {
    recordBlock(-1);
    const ignoreErr = () => {
      if (typeof chrome !== "undefined" && chrome.runtime) void chrome.runtime.lastError;
    };
    Promise.resolve(api.downloads.cancel(item.id, ignoreErr)).catch(() => {});
    Promise.resolve(api.downloads.erase({ id: item.id }, ignoreErr)).catch(() => {});
  }
});

function stubFor(details) {
  let hp = "";
  try {
    const u = new URL(details.url);
    hp = u.hostname + u.pathname;
  } catch (e) {
    return null;
  }
  if (details.type === "script" && typeof CLEANNET_LIBRARY_STUBS !== "undefined") {
    for (const [prefix, file] of CLEANNET_LIBRARY_STUBS) {
      if (hp === prefix || (hp.endsWith(prefix) && hp.charAt(hp.length - prefix.length - 1) === ".")) return file;
    }
  }
  return (typeof CLEANNET_TYPE_STUBS !== "undefined" && CLEANNET_TYPE_STUBS[details.type]) || null;
}

api.webRequest.onBeforeRequest.addListener(
  (details) => {
    if (details.tabId >= 0) {
      if (details.type === "main_frame") blockedByTab.set(details.tabId, 0);
      if (extensionEnabled && !isPaused(initiatorHost(details)) && isAd(details.url)) {
        recordBlock(details.tabId);
        // Scripts, frames and images get a harmless stand-in so the page
        // does not break on the missing resource.
        const stub = stubFor(details);
        return stub ? { redirectUrl: api.runtime.getURL("stubs/" + stub) } : { cancel: true };
      }
    }
    return {};
  },
  { urls: ["<all_urls>"] },
  ["blocking"]
);

api.runtime.onMessage.addListener((message, sender, sendResponse) => {
  if (message && message.type === "cleannet-stats") {
    sendResponse({
      blocked: blockedByTab.get(message.tabId) || 0,
      totalBlocked,
      history: blockHistory.slice()
    });
    return true;
  }
  return false;
});
