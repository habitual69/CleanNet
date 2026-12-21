// CleanNet Shield — Chrome MV3 service worker.
// Handles executable download blocking, per-site pause DNR rules, global
// power/network toggles, and cumulative block stats/history. The bridge to
// the CleanNet desktop app (page rules, pop-ups, picker rules) is desktop.js.
importScripts("runtime.js", "desktop.js");
const EXECUTABLE = /\.(exe|msi|msix|dmg|pkg)(?:[?#]|$)/i;
const PAUSE_RULE_BASE = 100000;
const HISTORY_LEN = 14;

let state = {
  extensionEnabled: true,
  blockNetwork: true,
  blockExe: true,
  pausedHosts: []
};

function isExecutable(item) {
  return EXECUTABLE.test(item.filename || "") || EXECUTABLE.test(item.url || "");
}

function recordStatBump(delta = 1) {
  chrome.storage.local.get({ totalBlocked: 0, blockHistory: [] }, (data) => {
    const total = (Number(data.totalBlocked) || 0) + delta;
    const hist = Array.isArray(data.blockHistory) ? data.blockHistory.slice(-(HISTORY_LEN - 1)) : [];
    while (hist.length < HISTORY_LEN) hist.unshift(0);
    hist[hist.length - 1] = (Number(hist[hist.length - 1]) || 0) + delta;
    chrome.storage.local.set({ totalBlocked: total, blockHistory: hist });
  });
}

// Track tab-level DNR matches when supported (unpacked / debug feedback).
if (chrome.declarativeNetRequest && chrome.declarativeNetRequest.onRuleMatchedDebug) {
  try {
    chrome.declarativeNetRequest.onRuleMatchedDebug.addListener((info) => {
      if (info && info.rule && info.rule.ruleId < PAUSE_RULE_BASE) {
        recordStatBump(1);
      }
    });
  } catch (e) { /* onRuleMatchedDebug unavailable */ }
}

const ignoreLastError = () => { void chrome.runtime.lastError; };

function cancelBlockedDownload(item, bumpStats) {
  if (!item || (item.state && item.state !== "in_progress")) return;
  if (bumpStats) recordStatBump(1);
  chrome.downloads.cancel(item.id, () => {
    ignoreLastError();
    chrome.downloads.erase({ id: item.id }, ignoreLastError);
  });
}

chrome.downloads.onCreated.addListener((item) => {
  if (!state.extensionEnabled || !state.blockExe) return;
  if (isExecutable(item)) {
    cancelBlockedDownload(item, true);
  }
});

chrome.downloads.onDeterminingFilename.addListener((item, suggest) => {
  if (state.extensionEnabled && state.blockExe && isExecutable(item)) {
    cancelBlockedDownload(item, false);
  }
  suggest();
});

function pauseRuleId(host) {
  let hash = 2166136261;
  for (let i = 0; i < host.length; i += 1) {
    hash ^= host.charCodeAt(i);
    hash = Math.imul(hash, 16777619) >>> 0;
  }
  return PAUSE_RULE_BASE + (hash % 90000);
}

function syncRules() {
  chrome.storage.sync.get(
    { extensionEnabled: true, blockNetwork: true, blockExe: true, pausedHosts: [] },
    (cfg) => {
      state.extensionEnabled = cfg.extensionEnabled !== false;
      state.blockNetwork = cfg.blockNetwork !== false;
      state.blockExe = cfg.blockExe !== false;
      state.pausedHosts = Array.isArray(cfg.pausedHosts) ? cfg.pausedHosts : [];

      const networkActive = state.extensionEnabled && state.blockNetwork;
      if (chrome.declarativeNetRequest.updateEnabledRulesets) {
        chrome.declarativeNetRequest.updateEnabledRulesets(
          networkActive
            ? { enableRulesetIds: ["cleanads"] }
            : { disableRulesetIds: ["cleanads"] },
          () => { void chrome.runtime.lastError; }
        );
      }

      const hosts = state.pausedHosts.filter((h) => typeof h === "string" && /^[a-z0-9.-]+$/i.test(h));
      chrome.declarativeNetRequest.getDynamicRules((rules) => {
        const removeRuleIds = (rules || [])
          .filter((rule) => rule.id >= PAUSE_RULE_BASE)
          .map((rule) => rule.id);
        const addRules = hosts.map((host) => ({
          id: pauseRuleId(host),
          priority: 1000,
          action: { type: "allow" },
          condition: { initiatorDomains: [host] }
        }));
        chrome.declarativeNetRequest.updateDynamicRules({ removeRuleIds }, () => {
          void chrome.runtime.lastError;
          if (!addRules.length) return;
          chrome.declarativeNetRequest.updateDynamicRules({ addRules }, () => {
            void chrome.runtime.lastError;
          });
        });
      });
    }
  );
}

syncRules();
chrome.runtime.onInstalled.addListener(syncRules);
chrome.runtime.onStartup.addListener(syncRules);
chrome.storage.onChanged.addListener((changes, area) => {
  if (area === "sync" && (changes.pausedHosts || changes.extensionEnabled || changes.blockNetwork || changes.blockExe)) {
    syncRules();
  }
});
