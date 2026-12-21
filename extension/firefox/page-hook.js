// CleanNet Shield — YouTube player hook + SponsorBlock client.
// Runs in the page context at document_start and syncs popup switches via
// cleannet-yt-config messages from content.js.
(() => {
  if (window.__cleanNetShield) return;
  window.__cleanNetShield = true;

  const config = (() => {
    try {
      const src = document.currentScript && document.currentScript.src;
      if (src && src.includes("?")) {
        const params = new URL(src).searchParams;
        return { yt: params.get("yt") !== "0", sb: params.get("sb") !== "0", ready: true };
      }
    } catch (e) { /* ignore */ }
    return { yt: true, sb: true, ready: false };
  })();

  const realFetch = window.fetch;

  const isAdFeedItem = (item) => {
    if (!item || typeof item !== "object") return false;
    if (
      item.adSlotRenderer ||
      item.promotedSparklesWebRenderer ||
      item.promotedVideoRenderer ||
      item.displayAdRenderer ||
      item.inFeedAdLayoutRenderer ||
      item.compactPromotedVideoRenderer
    ) {
      return true;
    }
    if (item.richItemRenderer && item.richItemRenderer.content) {
      const c = item.richItemRenderer.content;
      if (c.adSlotRenderer || c.inFeedAdLayoutRenderer || c.promotedVideoRenderer || c.displayAdRenderer) {
        return true;
      }
    }
    if (item.richSectionRenderer && item.richSectionRenderer.content) {
      const c = item.richSectionRenderer.content;
      if (c.adSlotRenderer || c.statementBannerRenderer || c.brandVideoSingletonRenderer || c.brandVideoShelfRenderer || c.bannerPromoRenderer) {
        return true;
      }
    }
    if (item.command && item.command.reelWatchEndpoint && item.command.reelWatchEndpoint.adClientParams) {
      return true;
    }
    return false;
  };

  const isAdStubUrl = (url) => {
    const s = String(url || "");
    return s.includes("/youtubei/v1/player/ad_break") ||
      s.includes("/get_midroll_info") ||
      s.includes("/api/stats/ads") ||
      s.includes("/ptracking") ||
      s.includes("/pagead/");
  };

  const BLOCKED_POPUP_RE = /experiencing interruptions|ad blockers?\s*(?:violate|are not allowed)|3037019|enforcementMessageViewModel|bkaEnforcementMessageViewModel/i;

  const isBlockedPopupText = (text) => BLOCKED_POPUP_RE.test(String(text || ""));

  const isBlockedPopupPayload = (val) => {
    if (!val || typeof val !== "object") return false;
    try {
      return BLOCKED_POPUP_RE.test(JSON.stringify(val));
    } catch (e) {
      return false;
    }
  };

  const scrub = (data, depth = 0) => {
    if (!config.yt || !data || typeof data !== "object" || depth > 12) return data;
    if (Array.isArray(data.adPlacements)) data.adPlacements = [];
    if (Array.isArray(data.playerAds)) data.playerAds = [];
    if (Array.isArray(data.adSlots)) data.adSlots = [];
    if ("adBreakHeartbeatParams" in data) delete data.adBreakHeartbeatParams;
    if ("playerLegacyDesktopWatchAdsRenderer" in data) delete data.playerLegacyDesktopWatchAdsRenderer;
    if ("bkaEnforcementMessageViewModel" in data) delete data.bkaEnforcementMessageViewModel;
    if ("enforcementMessageViewModel" in data) delete data.enforcementMessageViewModel;
    if (data.auxiliaryUi && data.auxiliaryUi.messageRenderers) {
      delete data.auxiliaryUi.messageRenderers.bkaEnforcementMessageViewModel;
      delete data.auxiliaryUi.messageRenderers.enforcementMessageViewModel;
      if (data.auxiliaryUi.messageRenderers.toast && isBlockedPopupPayload(data.auxiliaryUi.messageRenderers.toast)) {
        delete data.auxiliaryUi.messageRenderers.toast;
      }
    }
    for (const key of ["showToastAction", "toastCommand", "openPopupAction", "notificationActionRenderer", "mealbarPromoRenderer"]) {
      if (data[key] && isBlockedPopupPayload(data[key])) delete data[key];
    }
    for (const actKey of ["onResponseReceivedActions", "onResponseReceivedEndpoints", "actions"]) {
      if (Array.isArray(data[actKey])) {
        data[actKey] = data[actKey].filter((act) => !isBlockedPopupPayload(act));
      }
    }
    for (const arrKey of ["entries", "contents", "items", "continuationItems"]) {
      if (Array.isArray(data[arrKey])) {
        data[arrKey] = data[arrKey].filter((entry) => !isAdFeedItem(entry));
        for (let i = 0; i < data[arrKey].length; i += 1) {
          scrub(data[arrKey][i], depth + 1);
        }
      }
    }
    for (const key of [
      "contents",
      "playerResponse",
      "response",
      "twoColumnBrowseResultsRenderer",
      "richGridRenderer",
      "tabRenderer",
      "content",
      "sectionListRenderer",
      "itemSectionRenderer",
      "appendContinuationItemsAction",
      "reloadContinuationItemsCommand",
      "continuationEndpoint"
    ]) {
      if (data[key] && !Array.isArray(data[key]) && typeof data[key] === "object") {
        scrub(data[key], depth + 1);
      }
    }
    for (const arrKey of ["tabs", "onResponseReceivedActions", "onResponseReceivedEndpoints", "actions"]) {
      if (Array.isArray(data[arrKey])) {
        for (let i = 0; i < data[arrKey].length; i += 1) scrub(data[arrKey][i], depth + 1);
      }
    }
    if (Array.isArray(data)) {
      for (let i = 0; i < data.length; i += 1) {
        scrub(data[i], depth + 1);
      }
    }
    return data;
  };

  const isPlayerUrl = (url) => {
    const s = String(url || "");
    return s.includes("/youtubei/v1/player") ||
      s.includes("/youtubei/v1/next") ||
      s.includes("/youtubei/v1/browse") ||
      s.includes("/youtubei/v1/reel/reel_watch_sequence") ||
      s.includes("/youtubei/v1/search");
  };

  const hookGlobal = (name) => {
    try {
      let current = window[name];
      if (current && config.yt) scrub(current);
      const desc = Object.getOwnPropertyDescriptor(window, name);
      if (desc && desc.configurable === false) return;
      Object.defineProperty(window, name, {
        configurable: true,
        get() { return current; },
        set(val) { current = config.yt ? scrub(val) : val; }
      });
    } catch (e) { /* non-configurable global */ }
  };

  hookGlobal("ytInitialPlayerResponse");
  hookGlobal("ytInitialData");

  // JSON.parse hook for inline serialized player and toast/popup responses.
  const realParse = JSON.parse;
  JSON.parse = function (text, reviver) {
    const parsed = realParse.call(this, text, reviver);
    if (
      config.yt &&
      typeof text === "string" &&
      (
        text.includes("adPlacements") ||
        text.includes("playerAds") ||
        text.includes("adSlots") ||
        text.includes("adBreakHeartbeatParams") ||
        text.includes("adSlotRenderer") ||
        text.includes("enforcementMessageViewModel") ||
        text.includes("Experiencing interruptions") ||
        text.includes("3037019") ||
        text.includes("showToastAction") ||
        text.includes("toastCommand") ||
        text.includes("openPopupAction")
      )
    ) {
      return scrub(parsed);
    }
    return parsed;
  };

  // fetch(): return an instant 200 stub for ad-break/pingback endpoints and scrub API responses.
  if (realFetch) {
    window.fetch = async function (...args) {
      const url = args[0] && args[0].url ? args[0].url : args[0];
      if (config.yt && isAdStubUrl(url)) {
        return new Response("{}", {
          status: 200,
          statusText: "OK",
          headers: { "content-type": "application/json" }
        });
      }
      const response = await realFetch.apply(this, args);
      try {
        if (config.yt && isPlayerUrl(url) && response.ok) {
          const data = scrub(await response.clone().json());
          return new Response(JSON.stringify(data), {
            status: response.status,
            statusText: response.statusText,
            headers: response.headers
          });
        }
      } catch (e) { /* leave the response untouched */ }
      return response;
    };
  }

  // XMLHttpRequest: stub ad pingbacks with 200 OK and scrub YouTube API JSON payloads.
  const realOpen = XMLHttpRequest.prototype.open;
  const realSend = XMLHttpRequest.prototype.send;
  const realAbort = XMLHttpRequest.prototype.abort;
  XMLHttpRequest.prototype.open = function (method, url, ...rest) {
    this.__cleanNetUrl = url;
    this.__cleanNetAborted = false;
    return realOpen.call(this, method, url, ...rest);
  };
  XMLHttpRequest.prototype.abort = function (...args) {
    this.__cleanNetAborted = true;
    return realAbort.apply(this, args);
  };
  XMLHttpRequest.prototype.send = function (...args) {
    if (config.yt && isAdStubUrl(this.__cleanNetUrl)) {
      const xhr = this;
      const body = "{}";
      setTimeout(() => {
        if (xhr.__cleanNetAborted) return;
        try {
          Object.defineProperty(xhr, "readyState", { configurable: true, value: 4 });
          Object.defineProperty(xhr, "status", { configurable: true, value: 200 });
          Object.defineProperty(xhr, "statusText", { configurable: true, value: "OK" });
          Object.defineProperty(xhr, "responseText", { configurable: true, value: body });
          Object.defineProperty(xhr, "response", { configurable: true, value: body });
          Object.defineProperty(xhr, "responseURL", { configurable: true, value: String(xhr.__cleanNetUrl || "") });
          xhr.getAllResponseHeaders = () => "content-type: application/json\r\n";
          xhr.getResponseHeader = (name) => (String(name || "").toLowerCase() === "content-type" ? "application/json" : null);
          xhr.dispatchEvent(new Event("readystatechange"));
          xhr.dispatchEvent(new Event("load"));
          xhr.dispatchEvent(new Event("loadend"));
        } catch (e) { /* ignore synthetic XHR errors */ }
      }, 0);
      return;
    }
    this.addEventListener("readystatechange", function () {
      if (!config.yt || this.readyState !== 4 || !isPlayerUrl(this.__cleanNetUrl)) return;
      try {
        const data = scrub(realParse(this.responseText));
        const body = JSON.stringify(data);
        Object.defineProperty(this, "responseText", { configurable: true, value: body });
        Object.defineProperty(this, "response", { configurable: true, value: body });
      } catch (e) { /* not JSON */ }
    });
    return realSend.apply(this, args);
  };

  // navigator.sendBeacon: swallow ad/pingback beacons without failing.
  if (navigator && typeof navigator.sendBeacon === "function") {
    const realBeacon = navigator.sendBeacon.bind(navigator);
    navigator.sendBeacon = function (url, data) {
      if (config.yt && isAdStubUrl(url)) return true;
      return realBeacon(url, data);
    };
  }

  const readToastText = (el, extra) => {
    const parts = [
      extra,
      el && el.text,
      el && el.textContent,
      el && el.shadowRoot && el.shadowRoot.textContent
    ];
    return parts.filter(Boolean).join(" ");
  };

  const blockToastEl = (el) => {
    try {
      el.classList.add("cleannet-blocked-toast");
      el.style.setProperty("display", "none", "important");
      HTMLElement.prototype.removeAttribute.call(el, "opened");
    } catch (e) { /* ignore */ }
  };

  const allowToastEl = (el) => {
    try {
      if (el.classList.contains("cleannet-blocked-toast")) {
        el.classList.remove("cleannet-blocked-toast");
        el.style.removeProperty("display");
      }
    } catch (e) { /* ignore */ }
  };

  // Intercept Polymer / YouTube toast components before they render interruption popups.
  const patchToastElement = (tagName) => {
    if (!window.customElements || typeof window.customElements.whenDefined !== "function") return;
    window.customElements.whenDefined(tagName).then(() => {
      const Ctor = window.customElements.get(tagName);
      if (!Ctor || !Ctor.prototype || Ctor.prototype.__cleanNetToastPatched) return;
      Ctor.prototype.__cleanNetToastPatched = true;

      for (const method of ["open", "show"]) {
        const orig = Ctor.prototype[method];
        if (typeof orig !== "function") continue;
        Ctor.prototype[method] = function (...args) {
          if (config.yt) {
            const first = args[0];
            const msg = typeof first === "string"
              ? first
              : first && (first.text || first.message || "");
            if (isBlockedPopupText(readToastText(this, msg))) {
              blockToastEl(this);
              return;
            }
            allowToastEl(this);
          }
          return orig.apply(this, args);
        };
      }

      const origSetAttr = Ctor.prototype.setAttribute;
      Ctor.prototype.setAttribute = function (name, value) {
        if (config.yt && String(name).toLowerCase() === "opened") {
          if (isBlockedPopupText(readToastText(this))) {
            blockToastEl(this);
            return;
          }
          allowToastEl(this);
        }
        return origSetAttr.call(this, name, value);
      };

      const openedDesc = Object.getOwnPropertyDescriptor(Ctor.prototype, "opened");
      if (openedDesc && openedDesc.configurable && typeof openedDesc.set === "function") {
        Object.defineProperty(Ctor.prototype, "opened", {
          configurable: true,
          enumerable: openedDesc.enumerable,
          get: openedDesc.get,
          set(val) {
            if (config.yt && val && isBlockedPopupText(readToastText(this))) {
              blockToastEl(this);
              return;
            }
            if (val) allowToastEl(this);
            return openedDesc.set.call(this, val);
          }
        });
      }
    }).catch(() => {});
  };
  patchToastElement("tp-yt-paper-toast");
  patchToastElement("yt-toast");

  // Active player ad skipper for server-side or fallback video ads.
  const skipAdPlayback = () => {
    if (!config.yt) return;
    const player = document.querySelector("#movie_player, .html5-video-player");
    if (!player) return;
    const adShowing = player.classList.contains("ad-showing") || player.classList.contains("ad-interrupting");
    if (!adShowing) return;
    const video = player.querySelector("video");
    if (video) {
      video.muted = true;
      if (Number.isFinite(video.duration) && video.duration > 0 && video.currentTime < video.duration - 0.1) {
        video.currentTime = video.duration;
      } else {
        video.playbackRate = 16;
      }
    }
    document.querySelectorAll(
      ".ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-skip-ad-button, .ytp-ad-skip-button-slot button"
    ).forEach((btn) => {
      try { btn.click(); } catch (e) { /* ignore */ }
    });
  };
  setInterval(skipAdPlayback, 250);

  // SponsorBlock: skip sponsor/self-promo/interaction/intro/outro segments.
  const CATEGORIES = ["sponsor", "selfpromo", "interaction", "intro", "outro"];
  let videoId = "";
  let segments = [];
  let sbStarted = false;

  const currentVideo = () => new URLSearchParams(location.search).get("v") || "";
  const loadSegments = async () => {
    if (!config.sb) return;
    const id = currentVideo();
    if (!id || id === videoId) return;
    videoId = id;
    segments = [];
    try {
      const url = "https://sponsor.ajay.app/api/skipSegments?videoID=" + encodeURIComponent(id) +
        "&categories=" + encodeURIComponent(JSON.stringify(CATEGORIES));
      const res = await (realFetch || window.fetch)(url);
      if (res.ok) {
        const data = await res.json();
        segments = data.map((x) => x.segment).filter((s) => Array.isArray(s) && s.length === 2);
      }
    } catch (e) { /* offline or unavailable */ }
  };

  const tick = () => {
    if (!config.sb) return;
    const video = document.querySelector("video");
    if (!video || !segments.length) return;
    for (const [start, end] of segments) {
      if (video.currentTime >= start && video.currentTime < end - 0.15) {
        video.currentTime = end;
        break;
      }
    }
  };

  const startSponsorBlock = () => {
    if (sbStarted) return;
    sbStarted = true;
    document.addEventListener("yt-navigate-finish", loadSegments);
    setInterval(() => {
      if (config.sb && currentVideo() !== videoId) loadSegments();
      tick();
    }, 900);
    if (config.sb) loadSegments();
  };

  window.addEventListener("message", (event) => {
    if (event.source !== window || !event.data || event.data.type !== "cleannet-yt-config") return;
    config.yt = event.data.yt !== false;
    config.sb = event.data.sb !== false;
    config.ready = true;
    if (config.yt) {
      scrub(window.ytInitialPlayerResponse);
      scrub(window.ytInitialData);
    }
    if (config.sb) startSponsorBlock();
  });

  if (config.ready) {
    startSponsorBlock();
  } else {
    setTimeout(() => {
      if (!config.ready) config.ready = true;
      if (config.sb) startSponsorBlock();
    }, 150);
  }
})();
