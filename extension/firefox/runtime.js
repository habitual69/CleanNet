// CleanNet page runtime: scriptlets, extended CSS and the popup guard.
//
// One self-contained function so it can be used three ways:
//   * the desktop proxy inlines it into decrypted HTML pages,
//   * the Chrome extension passes it to chrome.scripting.executeScript (MAIN
//     world), which serialises the function, so it must not reference
//     anything outside its own body,
//   * the Firefox extension injects its source as a page script.
//
// cfg = {
//   scriptlets: [[name, ...args]],
//   extended:   ["div:contains(Ad)", "sel { style }", ...],
//   css:        "optional stylesheet text (used when injected without insertCSS)",
//   popup:      { enabled: true, domains: ["popads.net", ...] },
//   verbose:    false
// }
/* eslint-disable no-new-func */
function cleannetRuntime(cfg) {
  "use strict";
  var KEY = "__cleannet_rt_" + "v1";
  try {
    if (window[KEY]) return;
    Object.defineProperty(window, KEY, { value: true, enumerable: false });
  } catch (e) { return; }
  cfg = cfg || {};
  var log = cfg.verbose ? function () { try { console.debug.apply(console, ["[CleanNet]"].concat([].slice.call(arguments))); } catch (e) {} } : function () {};

  // ---------------------------------------------------------------- helpers
  var nativeSetTimeout = window.setTimeout.bind(window);
  var nativeDefine = Object.defineProperty;
  var nativeGetOwn = Object.getOwnPropertyDescriptor;

  function escapeRe(s) { return String(s).replace(/[.*+?^${}()|[\]\\]/g, "\\$&"); }
  function toRegExp(input) {
    var s = input == null ? "" : String(input);
    if (s === "" || s === "*") return /[\s\S]?/;
    var m = /^\/([\s\S]+)\/([dgimsuy]*)$/.exec(s);
    if (m) { try { return new RegExp(m[1], m[2]); } catch (e) { return /(?!)/; } }
    return new RegExp(escapeRe(s));
  }
  // `!pattern` inverts the match, as in AdGuard's scriptlets.
  function matcher(input) {
    var s = input == null ? "" : String(input);
    var invert = false;
    if (s.charAt(0) === "!") { invert = true; s = s.slice(1); }
    var re = toRegExp(s);
    return function (value) { var r = re.test(String(value)); return invert ? !r : r; };
  }
  function noop() {}
  function onReady(fn) {
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", fn, { once: true });
    else fn();
  }
  function stackMatches(re) {
    if (!re) return true;
    try { throw new Error(); } catch (e) { return re.test(String(e.stack || "")); }
  }
  function constantValue(value) {
    switch (value) {
      case "undefined": return undefined;
      case "false": return false;
      case "true": return true;
      case "null": return null;
      case "emptyObj": return {};
      case "emptyArr": return [];
      case "noopFunc": return function () {};
      case "noopCallbackFunc": return function () { return function () {}; };
      case "trueFunc": return function () { return true; };
      case "falseFunc": return function () { return false; };
      case "throwFunc": return function () { throw new Error(); };
      case "noopPromiseResolve": return function () { return Promise.resolve(new Response()); };
      case "noopPromiseReject": return function () { return Promise.reject(); };
      case "": return "";
      case "yes": return "yes";
      case "no": return "no";
      case "-1": return -1;
      default:
        if (/^\d+$/.test(value) && Number(value) <= 32767) return Number(value);
        return { invalid: true };
    }
  }
  var randomId = Math.random().toString(36).slice(2);
  function abortError() { return new ReferenceError(randomId); }
  // Swallow our own abort errors so they do not end up in the console.
  try {
    var prevOnError = window.onerror;
    window.onerror = function (msg) {
      if (typeof msg === "string" && msg.indexOf(randomId) !== -1) return true;
      return typeof prevOnError === "function" ? prevOnError.apply(this, arguments) : false;
    };
  } catch (e) {}

  // Walk `a.b.c` and call cb(owner, prop) when the owner exists, waiting for
  // intermediate objects to be assigned if they do not exist yet.
  function onChain(base, chain, cb) {
    var parts = chain.split(".");
    var owner = base;
    for (var i = 0; i < parts.length - 1; i += 1) {
      var p = parts[i];
      var next = owner[p];
      if (next === undefined || next === null) {
        var rest = parts.slice(i + 1).join(".");
        var holder;
        var desc = nativeGetOwn(owner, p);
        if (desc && desc.configurable === false) return;
        try {
          nativeDefine(owner, p, {
            configurable: true,
            get: function () { return holder; },
            set: function (v) {
              holder = v;
              if (v instanceof Object) onChain(v, rest, cb);
            }
          });
        } catch (e) {}
        return;
      }
      if (!(next instanceof Object)) return;
      owner = next;
    }
    cb(owner, parts[parts.length - 1]);
  }

  // ------------------------------------------------------------- scriptlets
  var S = {};

  S["set-constant"] = function (property, value, stack) {
    if (!property) return;
    var v = constantValue(value === undefined ? "undefined" : value);
    if (v && v.invalid) return;
    setConstant(property, v, stack);
  };
  S["trusted-set-constant"] = function (property, value, stack) {
    if (!property) return;
    var v;
    try { v = JSON.parse(value); } catch (e) { v = value; }
    setConstant(property, v, stack);
  };
  function setConstant(property, v, stack) {
    var stackRe = stack ? toRegExp(stack) : null;
    onChain(window, property, function (owner, prop) {
      var desc = nativeGetOwn(owner, prop);
      if (desc && desc.configurable === false) return;
      var original = owner[prop];
      try {
        nativeDefine(owner, prop, {
          configurable: true,
          get: function () { return stackMatches(stackRe) ? v : original; },
          set: function (nv) { if (!stackMatches(stackRe)) original = nv; }
        });
      } catch (e) {}
    });
  }

  S["abort-on-property-read"] = function (property) {
    if (!property) return;
    onChain(window, property, function (owner, prop) {
      try {
        nativeDefine(owner, prop, { configurable: true, get: function () { throw abortError(); }, set: noop });
      } catch (e) {}
    });
  };
  S["abort-on-property-write"] = function (property) {
    if (!property) return;
    onChain(window, property, function (owner, prop) {
      try {
        nativeDefine(owner, prop, { configurable: true, get: function () { return undefined; }, set: function () { throw abortError(); } });
      } catch (e) {}
    });
  };
  S["abort-on-stack-trace"] = function (property, stack) {
    if (!property || !stack) return;
    var re = toRegExp(stack);
    onChain(window, property, function (owner, prop) {
      var value = owner[prop];
      try {
        nativeDefine(owner, prop, {
          configurable: true,
          get: function () { if (stackMatches(re)) throw abortError(); return value; },
          set: function (v) { if (stackMatches(re)) throw abortError(); value = v; }
        });
      } catch (e) {}
    });
  };
  S["abort-current-inline-script"] = function (property, search) {
    if (!property) return;
    var re = search ? toRegExp(search) : null;
    var ourScript = document.currentScript;
    onChain(window, property, function (owner, prop) {
      var value = owner[prop];
      var desc = nativeGetOwn(owner, prop);
      if (desc && desc.configurable === false) return;
      function check() {
        var el = document.currentScript;
        if (el instanceof HTMLScriptElement && !el.src && el !== ourScript) {
          var text = el.textContent || "";
          if (!re || re.test(text)) throw abortError();
        }
      }
      try {
        nativeDefine(owner, prop, {
          configurable: true,
          get: function () { check(); return desc && desc.get ? desc.get.call(this) : value; },
          set: function (v) { check(); if (desc && desc.set) desc.set.call(this, v); else value = v; }
        });
      } catch (e) {}
    });
  };

  function timerGuard(name, search, delay, adjust) {
    var native = window[name];
    var match = matcher(search || "");
    var delayInvert = false;
    var d = delay;
    if (typeof d === "string" && d.charAt(0) === "!") { delayInvert = true; d = d.slice(1); }
    var wantDelay = d === undefined || d === "" ? null : parseInt(d, 10);
    window[name] = new Proxy(native, {
      apply: function (target, thisArg, args) {
        var cb = args[0];
        var ms = args[1];
        var text = typeof cb === "function" ? Function.prototype.toString.call(cb) : String(cb);
        var delayOk = wantDelay === null || (delayInvert ? Number(ms) !== wantDelay : Number(ms) === wantDelay);
        if (match(text) && delayOk) {
          if (adjust) { args[1] = adjust(ms); return Reflect.apply(target, thisArg, args); }
          log(name + " prevented", text.slice(0, 80));
          return 0;
        }
        return Reflect.apply(target, thisArg, args);
      }
    });
  }
  S["prevent-setTimeout"] = function (search, delay) { timerGuard("setTimeout", search, delay); };
  S["prevent-setInterval"] = function (search, delay) { timerGuard("setInterval", search, delay); };
  function boostFn(boost) {
    var b = parseFloat(boost);
    if (!(b > 0) || b > 50) b = 0.05;
    return function (ms) { return Math.max(0, Math.round((Number(ms) || 0) * b)); };
  }
  S["adjust-setTimeout"] = function (search, delay, boost) { timerGuard("setTimeout", search, delay === undefined ? "1000" : delay, boostFn(boost)); };
  S["adjust-setInterval"] = function (search, delay, boost) { timerGuard("setInterval", search, delay === undefined ? "1000" : delay, boostFn(boost)); };

  S["prevent-addEventListener"] = function (typeSearch, listenerSearch) {
    var typeRe = toRegExp(typeSearch || "");
    var listenerRe = toRegExp(listenerSearch || "");
    var native = EventTarget.prototype.addEventListener;
    EventTarget.prototype.addEventListener = new Proxy(native, {
      apply: function (target, thisArg, args) {
        var type = String(args[0]);
        var fn = args[1];
        var text = "";
        try { text = typeof fn === "function" ? Function.prototype.toString.call(fn) : String(fn); } catch (e) {}
        if (typeRe.test(type) && listenerRe.test(text)) { log("addEventListener prevented", type); return undefined; }
        return Reflect.apply(target, thisArg, args);
      }
    });
  };

  // "url:/ads/ method:POST" or a bare url pattern.
  function requestMatcher(props) {
    var s = props == null ? "" : String(props).trim();
    if (s === "" || s === "*") return function () { return true; };
    var conds = {};
    if (/(^|\s)(url|method|headers|body|credentials|cache|redirect|referrer|referrerPolicy|integrity|keepalive|signal|mode):/.test(s)) {
      s.split(/\s+(?=\w+:)/).forEach(function (pair) {
        var i = pair.indexOf(":");
        if (i > 0) conds[pair.slice(0, i)] = toRegExp(pair.slice(i + 1));
      });
    } else {
      conds.url = toRegExp(s);
    }
    return function (data) {
      return Object.keys(conds).every(function (k) { return conds[k].test(String(data[k] == null ? "" : data[k])); });
    };
  }
  function fakeBody(kind) {
    switch (kind) {
      case "emptyArr": return "[]";
      case "emptyStr": case "": return "";
      case "true": return "true";
      case "false": return "false";
      default: return "{}";
    }
  }
  S["prevent-fetch"] = function (props, responseBody, responseType) {
    if (typeof window.fetch !== "function") return;
    var match = requestMatcher(props);
    var nativeFetch = window.fetch;
    window.fetch = new Proxy(nativeFetch, {
      apply: function (target, thisArg, args) {
        var input = args[0];
        var init = args[1] || {};
        var data = { url: "", method: "GET" };
        try {
          if (input instanceof Request) { data.url = input.url; data.method = input.method; }
          else data.url = String(input);
          Object.keys(init).forEach(function (k) { data[k] = init[k]; });
        } catch (e) {}
        if (!match(data)) return Reflect.apply(target, thisArg, args);
        log("fetch prevented", data.url);
        var resp = new Response(fakeBody(responseBody), { status: 200, statusText: "OK" });
        try {
          nativeDefine(resp, "url", { value: data.url });
          nativeDefine(resp, "type", { value: responseType === "opaque" ? "opaque" : (responseType === "cors" ? "cors" : "basic") });
        } catch (e) {}
        return Promise.resolve(resp);
      }
    });
  };
  S["prevent-xhr"] = function (props, randomize) {
    var match = requestMatcher(props);
    var XO = XMLHttpRequest.prototype.open;
    var XS = XMLHttpRequest.prototype.send;
    var flagged = new WeakMap();
    XMLHttpRequest.prototype.open = function (method, url) {
      if (match({ method: method, url: url })) flagged.set(this, String(url));
      return XO.apply(this, arguments);
    };
    XMLHttpRequest.prototype.send = function () {
      if (!flagged.has(this)) return XS.apply(this, arguments);
      var xhr = this;
      log("xhr prevented", flagged.get(xhr));
      var body = randomize === "true" ? Math.random().toString(36).slice(2) : "";
      var define = function (k, v) { try { nativeDefine(xhr, k, { value: v, configurable: true }); } catch (e) {} };
      define("readyState", 4);
      define("status", 200);
      define("statusText", "OK");
      define("responseText", body);
      define("response", xhr.responseType === "json" ? null : body);
      define("responseURL", flagged.get(xhr));
      nativeSetTimeout(function () {
        ["readystatechange", "load", "loadend"].forEach(function (t) {
          try { xhr.dispatchEvent(new Event(t)); } catch (e) {}
        });
      }, 1);
    };
  };

  function fakeWindow(url) {
    var w = {
      closed: false, opener: window, location: { href: url || "" },
      close: function () { w.closed = true; }, focus: noop, blur: noop,
      postMessage: noop, addEventListener: noop, removeEventListener: noop
    };
    try { w.document = document.implementation.createHTMLDocument(""); } catch (e) {}
    return w;
  }
  S["prevent-window-open"] = function (match, delay, replacement) {
    var test;
    // Legacy syntax: ('1', 'search') blocks matches, ('0', 'search') non-matches.
    if (match === "0" || match === "1") {
      var re = toRegExp(delay || "");
      var inverse = match === "0";
      test = function (url) { var r = re.test(url); return inverse ? !r : r; };
      replacement = undefined;
    } else {
      test = matcher(match || "");
    }
    var nativeOpen = window.open;
    window.open = new Proxy(nativeOpen, {
      apply: function (target, thisArg, args) {
        var url = String(args[0] == null ? "" : args[0]);
        if (!test(url)) return Reflect.apply(target, thisArg, args);
        log("window.open prevented", url);
        if (replacement === "trueFunc") return true;
        if (replacement === "noopFunc" || replacement === undefined) return fakeWindow(url);
        return null;
      }
    });
  };
  S["prevent-eval-if"] = function (search) {
    var re = toRegExp(search || "");
    var nativeEval = window.eval;
    window.eval = new Proxy(nativeEval, {
      apply: function (target, thisArg, args) {
        if (re.test(String(args[0]))) { log("eval prevented"); return undefined; }
        return Reflect.apply(target, thisArg, args);
      }
    });
  };
  S["prevent-element-src-loading"] = function (tagName, search) {
    var tag = String(tagName || "").toLowerCase();
    var protos = { script: window.HTMLScriptElement, img: window.HTMLImageElement, iframe: window.HTMLIFrameElement, link: window.HTMLLinkElement };
    var Ctor = protos[tag];
    if (!Ctor || !search) return;
    var re = toRegExp(search);
    var attr = tag === "link" ? "href" : "src";
    var stub = {
      script: "data:text/javascript;base64,KCk9Pnt9",
      img: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=",
      iframe: "data:text/html;base64,PGRpdj48L2Rpdj4=",
      link: "data:text/plain;base64,"
    }[tag];
    var desc = nativeGetOwn(Ctor.prototype, attr);
    if (desc && desc.set) {
      nativeDefine(Ctor.prototype, attr, {
        configurable: true, enumerable: true, get: desc.get,
        set: function (v) { return desc.set.call(this, re.test(String(v)) ? stub : v); }
      });
    }
    var nativeSetAttr = Element.prototype.setAttribute;
    Element.prototype.setAttribute = function (name, value) {
      if (this instanceof Ctor && String(name).toLowerCase() === attr && re.test(String(value))) {
        return nativeSetAttr.call(this, name, stub);
      }
      return nativeSetAttr.apply(this, arguments);
    };
  };

  // Cookies and storage.
  var SAFE_VALUES = ["true", "false", "yes", "no", "y", "n", "ok", "on", "off", "accept", "accepted", "notaccepted",
    "reject", "rejected", "allow", "allowed", "disallow", "deny", "enable", "enabled", "disable", "disabled",
    "necessary", "required", "checked", "unchecked", "hide", "hidden", "dismiss", "dismissed", "essential",
    "nonessential", "undefined", "null", "emptyObj", "emptyArr", "", "$remove$"];
  function safeValue(v) {
    v = v == null ? "" : String(v);
    if (SAFE_VALUES.indexOf(v) !== -1 || SAFE_VALUES.indexOf(v.toLowerCase()) !== -1) return v === "emptyObj" ? "{}" : v === "emptyArr" ? "[]" : v;
    if (/^\d+$/.test(v) && Number(v) <= 32767) return v;
    return null;
  }
  function trustedValue(v) {
    v = v == null ? "" : String(v);
    return v.replace(/\$now\$/g, String(Date.now())).replace(/\$currentDate\$/g, new Date().toString())
      .replace(/\$currentISODate\$/g, new Date().toISOString());
  }
  function writeCookie(name, value, path, maxAgeSec) {
    var p = path === "none" ? "" : "; path=" + (path === "" || path == null ? "/" : path);
    var age = maxAgeSec ? "; max-age=" + maxAgeSec : "";
    document.cookie = encodeURIComponent(name) + "=" + encodeURIComponent(value) + p + age;
  }
  function readCookie(name) {
    var parts = document.cookie.split(";");
    for (var i = 0; i < parts.length; i += 1) {
      var kv = parts[i].split("=");
      if (decodeURIComponent(kv[0].trim()) === name) return decodeURIComponent(kv.slice(1).join("="));
    }
    return null;
  }
  S["set-cookie"] = function (name, value, path) {
    var v = safeValue(value);
    if (!name || v === null) return;
    writeCookie(name, v, path);
  };
  S["set-cookie-reload"] = function (name, value, path) {
    var v = safeValue(value);
    if (!name || v === null || readCookie(name) === v) return;
    writeCookie(name, v, path);
    if (readCookie(name) === v) window.location.reload();
  };
  S["trusted-set-cookie"] = function (name, value, offset, path) {
    if (!name) return;
    writeCookie(name, trustedValue(value), path, offset ? parseInt(offset, 10) || 0 : 0);
  };
  S["trusted-set-cookie-reload"] = function (name, value, offset, path) {
    if (!name) return;
    var v = trustedValue(value);
    if (readCookie(name) === v) return;
    writeCookie(name, v, path, offset ? parseInt(offset, 10) || 0 : 0);
    if (readCookie(name) === v) window.location.reload();
  };
  S["remove-cookie"] = function (match) {
    var re = toRegExp(match || "");
    function run() {
      document.cookie.split(";").forEach(function (c) {
        var name = c.split("=")[0].trim();
        if (!name || !re.test(name)) return;
        var host = location.hostname;
        ["", "; domain=" + host, "; domain=." + host].forEach(function (d) {
          document.cookie = name + "=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/" + d;
        });
      });
    }
    run();
    window.addEventListener("beforeunload", run);
  };
  function setStorage(storage, key, value, trusted) {
    if (!key) return;
    try {
      var s = window[storage];
      if (value === "$remove$") {
        if (/^\/.*\/$/.test(key)) {
          var re = toRegExp(key);
          Object.keys(s).forEach(function (k) { if (re.test(k)) s.removeItem(k); });
        } else s.removeItem(key);
        return;
      }
      var v = trusted ? trustedValue(value) : safeValue(value);
      if (v === null) return;
      s.setItem(key, v);
    } catch (e) {}
  }
  S["set-local-storage-item"] = function (k, v) { setStorage("localStorage", k, v, false); };
  S["trusted-set-local-storage-item"] = function (k, v) { setStorage("localStorage", k, v, true); };
  S["set-session-storage-item"] = function (k, v) { setStorage("sessionStorage", k, v, false); };
  S["trusted-set-session-storage-item"] = function (k, v) { setStorage("sessionStorage", k, v, true); };

  // DOM attribute / class scriptlets: run now, on DOM ready and on changes.
  function domRepeat(fn, applying) {
    var mode = String(applying || "asap stay");
    var run = function () { try { fn(); } catch (e) {} };
    if (mode.indexOf("asap") !== -1) run();
    if (mode.indexOf("complete") !== -1) {
      if (document.readyState === "complete") run(); else window.addEventListener("load", run, { once: true });
    }
    onReady(run);
    if (mode.indexOf("stay") !== -1) observe(run);
  }
  S["remove-class"] = function (classes, selector, applying) {
    if (!classes) return;
    var list = String(classes).split("|");
    domRepeat(function () {
      var sel = selector || list.map(function (c) { return "." + CSS.escape(c); }).join(",");
      document.querySelectorAll(sel).forEach(function (el) { list.forEach(function (c) { el.classList.remove(c); }); });
    }, applying);
  };
  S["remove-attr"] = function (attrs, selector, applying) {
    if (!attrs) return;
    var list = String(attrs).split("|");
    domRepeat(function () {
      var sel = selector || list.map(function (a) { return "[" + CSS.escape(a) + "]"; }).join(",");
      document.querySelectorAll(sel).forEach(function (el) { list.forEach(function (a) { el.removeAttribute(a); }); });
    }, applying);
  };
  S["set-attr"] = function (selector, attr, value) {
    if (!selector || !attr) return;
    var v = value == null ? "" : String(value);
    if (!/^(\d{1,5}|true|false|)$/.test(v) && v.length > 0 && !/^[\w-]+$/.test(v)) return;
    domRepeat(function () {
      document.querySelectorAll(selector).forEach(function (el) { if (el.getAttribute(attr) !== v) el.setAttribute(attr, v); });
    }, "asap stay");
  };
  S["href-sanitizer"] = function (selector, attribute) {
    if (!selector) return;
    domRepeat(function () {
      document.querySelectorAll(selector).forEach(function (a) {
        var src = attribute && attribute !== "text" ? a.getAttribute(attribute.replace(/^\[|\]$/g, "")) : a.textContent;
        if (src && /^https?:\/\//.test(src.trim()) && a.href !== src.trim()) a.setAttribute("href", src.trim());
      });
    }, "asap stay");
  };
  S["remove-node-text"] = function (nodeName, textMatch) {
    replaceNodeText(nodeName, textMatch, null, null);
  };
  S["trusted-replace-node-text"] = function (nodeName, textMatch, pattern, replacement) {
    replaceNodeText(nodeName, textMatch, pattern, replacement == null ? "" : replacement);
  };
  function replaceNodeText(nodeName, textMatch, pattern, replacement) {
    if (!nodeName || !textMatch) return;
    var nameRe = toRegExp(nodeName);
    var textRe = toRegExp(textMatch);
    var patRe = pattern ? toRegExp(pattern) : null;
    function handle(node) {
      if (!nameRe.test(node.nodeName.toLowerCase()) && !nameRe.test(node.nodeName)) return;
      var text = node.textContent || "";
      if (!textRe.test(text)) return;
      node.textContent = patRe ? text.replace(patRe, replacement) : "";
    }
    function scan(root) {
      var walker = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
      var n = walker.currentNode;
      while (n) { handle(n); n = walker.nextNode(); }
    }
    var mo = new MutationObserver(function (records) {
      records.forEach(function (r) { r.addedNodes.forEach(function (n) { handle(n); if (n.nodeType === 1) scan(n); }); });
    });
    mo.observe(document.documentElement || document, { childList: true, subtree: true });
    onReady(function () { scan(document.documentElement); });
  }

  // json-prune: remove properties from parsed JSON (and fetch().json()).
  function pruneJson(propsToRemove, required, stack) {
    var remove = String(propsToRemove || "").split(/\s+/).filter(Boolean);
    var need = String(required || "").split(/\s+/).filter(Boolean);
    var stackRe = stack ? toRegExp(stack) : null;
    function getPaths(root, path) {
      var segs = path.split(".");
      var owners = [[root, null]];
      for (var i = 0; i < segs.length; i += 1) {
        var seg = segs[i];
        var next = [];
        owners.forEach(function (pair) {
          var obj = pair[0];
          if (!(obj instanceof Object)) return;
          if (seg === "[]" || seg === "*") {
            Object.keys(obj).forEach(function (k) { next.push([obj[k], obj, k]); });
          } else if (Object.prototype.hasOwnProperty.call(obj, seg)) {
            next.push([obj[seg], obj, seg]);
          }
        });
        owners = next;
      }
      return owners;
    }
    return function (obj) {
      if (!(obj instanceof Object) || !stackMatches(stackRe)) return obj;
      if (need.length && !need.every(function (p) { return getPaths(obj, p.replace(/\.?\[-\]$/, "")).length > 0; })) return obj;
      remove.forEach(function (p) {
        getPaths(obj, p).forEach(function (hit) { if (hit[1]) { try { delete hit[1][hit[2]]; } catch (e) {} } });
      });
      return obj;
    };
  }
  S["json-prune"] = function (propsToRemove, required, stack) {
    if (!propsToRemove) return;
    var prune = pruneJson(propsToRemove, required, stack);
    var nativeParse = JSON.parse;
    JSON.parse = new Proxy(nativeParse, {
      apply: function (target, thisArg, args) { return prune(Reflect.apply(target, thisArg, args)); }
    });
    if (window.Response && Response.prototype.json) {
      var nativeJson = Response.prototype.json;
      Response.prototype.json = new Proxy(nativeJson, {
        apply: function (target, thisArg, args) { return Reflect.apply(target, thisArg, args).then(prune); }
      });
    }
  };

  // Click consent buttons ("Reject all", "Accept necessary") once they show.
  S["trusted-click-element"] = function (selectors, extraMatch, delay) {
    if (!selectors) return;
    var list = String(selectors).split(/\s*,\s*/).filter(Boolean);
    if (extraMatch) {
      var ok = String(extraMatch).split(",").every(function (cond) {
        cond = cond.trim();
        var neg = cond.charAt(0) === "!";
        if (neg) cond = cond.slice(1);
        var i = cond.indexOf(":");
        var type = cond.slice(0, i);
        var value = cond.slice(i + 1);
        var hit = false;
        if (type === "cookie") {
          var kv = value.split("=");
          var c = readCookie(kv[0]);
          hit = c !== null && (kv.length < 2 || c === kv.slice(1).join("="));
        } else if (type === "localStorage") {
          try { hit = window.localStorage.getItem(value) !== null; } catch (e) {}
        } else return true;
        return neg ? !hit : hit;
      });
      if (!ok) return;
    }
    var wait = parseInt(delay, 10) || 0;
    var clicked = [];
    var deadline = Date.now() + 10000;
    function tick() {
      list.forEach(function (sel, i) {
        if (clicked[i]) return;
        if (i > 0 && !clicked[i - 1]) return; // clicks are sequential
        var el;
        try { el = document.querySelector(sel); } catch (e) { clicked[i] = true; return; }
        if (el) {
          clicked[i] = true;
          nativeSetTimeout(function () { try { el.click(); } catch (e) {} }, wait);
        }
      });
      if (clicked.length === list.length && clicked.every(Boolean)) return true;
      return Date.now() > deadline;
    }
    if (tick()) return;
    var mo = new MutationObserver(function () { if (tick()) mo.disconnect(); });
    mo.observe(document.documentElement || document, { childList: true, subtree: true, attributes: true });
    nativeSetTimeout(function () { mo.disconnect(); }, 10000);
  };
  S["no-topics"] = function () {
    try {
      if (Document.prototype.browsingTopics) {
        nativeDefine(Document.prototype, "browsingTopics", { configurable: true, value: function () { return Promise.resolve([]); } });
      }
    } catch (e) {}
  };
  S["nowebrtc"] = function () {
    if (!window.RTCPeerConnection) return;
    var Fake = function () { this.close = noop; this.createDataChannel = noop; this.createOffer = noop; this.setRemoteDescription = noop; };
    window.RTCPeerConnection = Fake;
    if (window.webkitRTCPeerConnection) window.webkitRTCPeerConnection = Fake;
  };
  // ------------------------------------------------ less common scriptlets
  // Wrap the function at `path` in a Proxy, now or when the page assigns it.
  function wrapMethod(path, makeHandler) {
    onChain(window, String(path || ""), function (owner, prop) {
      var wrap = function (fn) { try { return new Proxy(fn, makeHandler()); } catch (e) { return fn; } };
      if (typeof owner[prop] === "function") {
        try { owner[prop] = wrap(owner[prop]); } catch (e) {}
        return;
      }
      var desc = nativeGetOwn(owner, prop);
      if (desc && desc.configurable === false) return;
      var current = owner[prop];
      try {
        nativeDefine(owner, prop, {
          configurable: true, enumerable: true,
          get: function () { return current; },
          set: function (v) { current = typeof v === "function" ? wrap(v) : v; }
        });
      } catch (e) {}
    });
  }
  // "replace:/re/with/" or a constant / JSON value.
  function argValue(spec) {
    var s = String(spec == null ? "" : spec);
    var m = /^replace:\/([\s\S]+)\/([\s\S]*)\/$/.exec(s);
    if (m) {
      var re; try { re = new RegExp(m[1]); } catch (e) { return null; }
      return { replace: function (v) { return String(v).replace(re, m[2]); } };
    }
    var c = constantValue(s);
    if (!(c && c.invalid)) return { value: c };
    try { return { value: JSON.parse(s) }; } catch (e) { return { value: s }; }
  }
  S["trusted-replace-argument"] = function (methodPath, argumentIndex, argumentValue, pattern, stack) {
    var idx = parseInt(argumentIndex, 10);
    if (!methodPath || isNaN(idx)) return;
    var val = argValue(argumentValue);
    if (!val) return;
    var match = pattern ? matcher(pattern) : null;
    var stackRe = stack ? toRegExp(stack) : null;
    wrapMethod(methodPath, function () {
      return {
        apply: function (target, thisArg, args) {
          var a = Array.prototype.slice.call(args);
          var cur = a[idx];
          var text = typeof cur === "string" ? cur : (function () { try { return JSON.stringify(cur); } catch (e) { return String(cur); } })();
          if ((!match || match(text)) && stackMatches(stackRe)) {
            a[idx] = val.replace ? val.replace(cur) : val.value;
          }
          return Reflect.apply(target, thisArg, a);
        }
      };
    });
  };
  S["trusted-suppress-native-method"] = function (methodPath, signature, how, stack) {
    if (!methodPath || !signature) return;
    var checks = String(signature).split("|").map(function (s) {
      if (s === "_") return function () { return true; };
      var m = matcher(s);
      return function (v) {
        var t = typeof v === "string" ? v : (function () { try { return JSON.stringify(v); } catch (e) { return String(v); } })();
        return m(t);
      };
    });
    var stackRe = stack ? toRegExp(stack) : null;
    wrapMethod(methodPath, function () {
      return {
        apply: function (target, thisArg, args) {
          var hit = checks.every(function (c, i) { return c(args[i]); }) && stackMatches(stackRe);
          if (!hit) return Reflect.apply(target, thisArg, args);
          log("suppressed", methodPath);
          if (how === "prevent") return undefined;
          throw abortError();
        }
      };
    });
  };
  S["trusted-prune-inbound-object"] = function (functionName, propsToRemove, required, stack) {
    if (!functionName) return;
    var prune = pruneJson(propsToRemove || "", required, stack);
    wrapMethod(functionName, function () {
      return {
        apply: function (target, thisArg, args) {
          if (args[0] instanceof Object && propsToRemove) {
            var copy; try { copy = JSON.parse(JSON.stringify(args[0])); } catch (e) { copy = null; }
            if (copy) { var a = Array.prototype.slice.call(args); a[0] = prune(copy); return Reflect.apply(target, thisArg, a); }
          }
          return Reflect.apply(target, thisArg, args);
        }
      };
    });
  };
  S["trusted-replace-outbound-text"] = function (methodPath, textToReplace, replacement, decodeMethod, stack) {
    if (!methodPath) return;
    var re = toRegExp(textToReplace || "");
    var stackRe = stack ? toRegExp(stack) : null;
    wrapMethod(methodPath, function () {
      return {
        apply: function (target, thisArg, args) {
          var out = Reflect.apply(target, thisArg, args);
          if (typeof out !== "string" || !textToReplace || !stackMatches(stackRe)) return out;
          if (decodeMethod === "base64") {
            try { var d = atob(out); if (re.test(d)) return btoa(d.replace(re, replacement || "")); } catch (e) {}
            return out;
          }
          return out.replace(re, replacement || "");
        }
      };
    });
  };
  S["trusted-set-attr"] = function (selector, attr, value) {
    if (!selector || !attr) return;
    var v = value == null ? "" : String(value);
    domRepeat(function () {
      document.querySelectorAll(selector).forEach(function (el) { if (el.getAttribute(attr) !== v) el.setAttribute(attr, v); });
    }, "asap stay");
  };
  S["trusted-create-element"] = function (parentSelector, tagName, attributePairs, textContent, cleanupDelay) {
    if (!parentSelector || !tagName) return;
    var done = false;
    var run = function () {
      if (done) return;
      var parent = document.querySelector(parentSelector);
      if (!parent) return;
      done = true;
      var el = document.createElement(tagName);
      var re = /([\w:-]+)(?:="([^"]*)")?/g;
      var m;
      while ((m = re.exec(String(attributePairs || ""))) !== null) {
        try { el.setAttribute(m[1], m[2] == null ? "" : m[2]); } catch (e) {}
      }
      if (textContent) el.textContent = textContent;
      parent.appendChild(el);
      var ms = parseInt(cleanupDelay, 10);
      if (ms > 0) nativeSetTimeout(function () { el.remove(); }, ms);
    };
    domRepeat(run, "asap stay");
  };
  S["trusted-dispatch-event"] = function (event, target) {
    if (!event) return;
    var fire = function () {
      var t = !target || target === "document" ? document : target === "window" ? window : document.querySelector(target);
      if (t) { try { t.dispatchEvent(new Event(event)); } catch (e) {} }
    };
    onReady(fire);
  };
  S["prevent-requestAnimationFrame"] = function (search) {
    if (typeof window.requestAnimationFrame !== "function") return;
    var m = matcher(search || "");
    var native = window.requestAnimationFrame;
    window.requestAnimationFrame = new Proxy(native, {
      apply: function (target, thisArg, args) {
        var cb = args[0];
        if (typeof cb === "function" && (search == null || search === "" || m(String(cb)))) {
          log("rAF prevented");
          return Reflect.apply(target, thisArg, [noop]);
        }
        return Reflect.apply(target, thisArg, args);
      }
    });
  };
  S["prevent-innerHTML"] = function (selector, pattern) {
    var desc = nativeGetOwn(Element.prototype, "innerHTML");
    if (!desc || !desc.set) return;
    var m = pattern ? matcher(pattern) : function () { return true; };
    nativeDefine(Element.prototype, "innerHTML", {
      configurable: true, enumerable: desc.enumerable, get: desc.get,
      set: function (v) {
        try { if ((!selector || this.matches(selector)) && m(String(v))) { log("innerHTML prevented"); return; } } catch (e) {}
        return desc.set.call(this, v);
      }
    });
  };
  S["prevent-constructor"] = function (constructorName, argumentsMatch) {
    if (!constructorName) return;
    var m = argumentsMatch ? matcher(argumentsMatch) : function () { return true; };
    wrapMethod(constructorName, function () {
      return {
        construct: function (target, args, newTarget) {
          var text = args.map(function (a) { try { return typeof a === "string" ? a : JSON.stringify(a); } catch (e) { return String(a); } }).join(" ");
          if (m(text)) { log("constructor prevented", constructorName); throw abortError(); }
          return Reflect.construct(target, args, newTarget);
        }
      };
    });
  };
  S["prevent-refresh"] = function (delaySec) {
    onReady(function () {
      var meta = document.querySelector('meta[http-equiv="refresh" i][content]');
      var delay = parseFloat(delaySec);
      if (isNaN(delay) && meta) delay = parseFloat(meta.getAttribute("content"));
      if (isNaN(delay)) return;
      if (meta) meta.remove();
      nativeSetTimeout(function () { try { window.stop(); } catch (e) {} }, Math.max(0, delay * 1000 - 50));
    });
  };
  S["prevent-navigation"] = function (urlToMatch) {
    if (!window.navigation || !window.navigation.addEventListener) return;
    var m = urlToMatch && urlToMatch !== "location" ? matcher(urlToMatch) : null;
    window.navigation.addEventListener("navigate", function (e) {
      try {
        if (!e.cancelable || e.userInitiated) return;
        var url = e.destination && e.destination.url;
        var hit = urlToMatch === "location" ? url === location.href : m ? m(url) : true;
        if (hit) { log("navigation prevented", url); e.preventDefault(); }
      } catch (err) {}
    });
  };
  S["noeval"] = function () {
    window.eval = new Proxy(window.eval, { apply: function () { log("eval prevented"); return undefined; } });
  };
  S["evaldata-prune"] = function (propsToRemove, required, stack) {
    if (!propsToRemove) return;
    var prune = pruneJson(propsToRemove, required, stack);
    window.eval = new Proxy(window.eval, {
      apply: function (target, thisArg, args) { return prune(Reflect.apply(target, thisArg, args)); }
    });
  };
  S["spoof-css"] = function (selectors, property, value) {
    if (!selectors || !property) return;
    var props = {};
    var pairs = [].slice.call(arguments, 1);
    for (var i = 0; i + 1 < pairs.length; i += 2) props[String(pairs[i]).toLowerCase()] = String(pairs[i + 1]);
    var camel = function (s) { return s.replace(/-([a-z])/g, function (_, c) { return c.toUpperCase(); }); };
    var matches = function (el) { try { return el instanceof Element && el.matches(selectors); } catch (e) { return false; } };
    var nativeGCS = window.getComputedStyle;
    window.getComputedStyle = new Proxy(nativeGCS, {
      apply: function (target, thisArg, args) {
        var style = Reflect.apply(target, thisArg, args);
        if (!matches(args[0])) return style;
        return new Proxy(style, {
          get: function (t, prop) {
            if (typeof prop === "string") {
              var key = prop.replace(/[A-Z]/g, function (c) { return "-" + c.toLowerCase(); });
              if (props[key] !== undefined) return props[key];
              if (prop === "getPropertyValue") return function (n) { var k = String(n).toLowerCase(); return props[k] !== undefined ? props[k] : t.getPropertyValue(n); };
            }
            var v = t[prop];
            return typeof v === "function" ? v.bind(t) : v;
          }
        });
      }
    });
    var nativeRect = Element.prototype.getBoundingClientRect;
    Element.prototype.getBoundingClientRect = function () {
      var rect = nativeRect.call(this);
      if (!matches(this)) return rect;
      var out = { x: rect.x, y: rect.y, top: rect.top, left: rect.left, width: rect.width, height: rect.height, right: rect.right, bottom: rect.bottom };
      ["width", "height", "top", "left", "right", "bottom", "x", "y"].forEach(function (k) {
        if (props[k] !== undefined) out[k] = parseFloat(props[k]) || 0;
      });
      out.toJSON = function () { return out; };
      return out;
    };
    void camel;
  };

  // Shadow DOM: open shadow roots are not reached by document selectors.
  function shadowRoots(base) {
    var out = [];
    var walk = function (root) {
      var all = root.querySelectorAll("*");
      for (var i = 0; i < all.length; i += 1) {
        if (all[i].shadowRoot) { out.push(all[i].shadowRoot); walk(all[i].shadowRoot); }
      }
    };
    try { walk(base || document); } catch (e) {}
    return out;
  }
  function inShadow(selector, baseSelector, fn) {
    if (!selector) return;
    var run = function () {
      var bases = baseSelector ? [].slice.call(document.querySelectorAll(baseSelector)).map(function (b) { return b.shadowRoot || b; }) : [document];
      bases.forEach(function (b) {
        shadowRoots(b).concat(b === document ? [] : [b]).forEach(function (root) {
          try { root.querySelectorAll(selector).forEach(fn); } catch (e) {}
        });
      });
    };
    domRepeat(run, "asap stay");
    var n = 0;
    var t = setInterval(function () { run(); n += 1; if (n > 30) clearInterval(t); }, 1000);
  }
  S["hide-in-shadow-dom"] = function (selector, baseSelector) {
    inShadow(selector, baseSelector, function (el) { el.style.setProperty("display", "none", "important"); });
  };
  S["remove-in-shadow-dom"] = function (selector, baseSelector) {
    inShadow(selector, baseSelector, function (el) { el.remove(); });
  };
  S["inject-css-in-shadow-dom"] = function (cssRule, hostSelector) {
    if (!cssRule || /url\(|@import|<\//i.test(cssRule)) return;
    var add = function (root, host) {
      if (hostSelector && host && !(host.matches && host.matches(hostSelector))) return;
      try {
        if (root.adoptedStyleSheets !== undefined && window.CSSStyleSheet) {
          var sheet = new CSSStyleSheet();
          sheet.replaceSync(cssRule);
          root.adoptedStyleSheets = root.adoptedStyleSheets.concat([sheet]);
        } else {
          var st = document.createElement("style");
          st.textContent = cssRule;
          root.appendChild(st);
        }
      } catch (e) {}
    };
    var native = Element.prototype.attachShadow;
    Element.prototype.attachShadow = function () {
      var root = native.apply(this, arguments);
      add(root, this);
      return root;
    };
    onReady(function () { shadowRoots(document).forEach(function (r) { add(r, r.host); }); });
  };

  // Response rewriting for fetch() and XMLHttpRequest. `transform(text, url)`
  // returns the new body text (or the same text).
  var responseHooks = [];
  var responseHooked = false;
  function hookResponses(matchReq, transform) {
    responseHooks.push([matchReq, transform]);
    if (responseHooked) return;
    responseHooked = true;
    var applyAll = function (data, text) {
      var out = text;
      responseHooks.forEach(function (h) {
        if (h[0](data)) { try { out = h[1](out, data.url); } catch (e) {} }
      });
      return out;
    };
    var wanted = function (data) { return responseHooks.some(function (h) { return h[0](data); }); };
    if (typeof window.fetch === "function") {
      window.fetch = new Proxy(window.fetch, {
        apply: function (target, thisArg, args) {
          var data = { url: "", method: "GET" };
          try {
            var input = args[0];
            if (input instanceof Request) { data.url = input.url; data.method = input.method; } else data.url = String(input);
            if (args[1] && args[1].method) data.method = args[1].method;
          } catch (e) {}
          var p = Reflect.apply(target, thisArg, args);
          if (!wanted(data)) return p;
          return p.then(function (resp) {
            return resp.clone().text().then(function (text) {
              var body = applyAll(data, text);
              if (body === text) return resp;
              var out = new Response(body, { status: resp.status, statusText: resp.statusText, headers: resp.headers });
              try { nativeDefine(out, "url", { value: resp.url }); nativeDefine(out, "type", { value: resp.type }); nativeDefine(out, "redirected", { value: resp.redirected }); } catch (e) {}
              return out;
            }, function () { return resp; });
          });
        }
      });
    }
    var XP = XMLHttpRequest.prototype;
    var textGet = nativeGetOwn(XP, "responseText").get;
    var respGet = nativeGetOwn(XP, "response").get;
    var open = XP.open;
    XP.open = function (method, url) {
      var data = { method: String(method), url: String(url) };
      if (wanted(data)) {
        var xhr = this;
        var cache = null;
        var raw = function () {
          var t = xhr.responseType;
          if (t === "" || t === "text") return textGet.call(xhr);
          if (t === "json") { try { return JSON.stringify(respGet.call(xhr)); } catch (e) { return null; } }
          return null;
        };
        var body = function () {
          if (xhr.readyState !== 4) return null;
          if (cache === null) { var r = raw(); cache = r === null ? false : applyAll(data, r); }
          return cache === false ? null : cache;
        };
        try {
          nativeDefine(xhr, "responseText", { configurable: true, get: function () { var b = body(); return b === null ? textGet.call(xhr) : b; } });
          nativeDefine(xhr, "response", { configurable: true, get: function () {
            var b = body();
            if (b === null) return respGet.call(xhr);
            if (xhr.responseType === "json") { try { return JSON.parse(b); } catch (e) { return respGet.call(xhr); } }
            return b;
          } });
        } catch (e) {}
      }
      return open.apply(this, arguments);
    };
  }
  function pruneJsonText(prune) {
    return function (text) {
      var obj; try { obj = JSON.parse(text); } catch (e) { return text; }
      return JSON.stringify(prune(obj));
    };
  }
  S["json-prune-fetch-response"] = function (propsToRemove, required, propsToMatch) {
    if (!propsToRemove) return;
    hookResponses(requestMatcher(propsToMatch), pruneJsonText(pruneJson(propsToRemove, required)));
  };
  S["json-prune-xhr-response"] = S["json-prune-fetch-response"];
  S["trusted-replace-fetch-response"] = function (pattern, replacement, propsToMatch) {
    if (pattern == null || pattern === "") return;
    var re = pattern === "*" ? null : toRegExp(pattern);
    if (re && !re.global) re = new RegExp(re.source, re.flags + "g");
    hookResponses(requestMatcher(propsToMatch), function (text) {
      return re ? text.replace(re, replacement || "") : (replacement || "");
    });
  };
  S["trusted-replace-xhr-response"] = S["trusted-replace-fetch-response"];
  // Video ads in XML (VAST/MPD) and HLS playlists.
  S["xml-prune"] = function (propsToMatch, optionalProp, urlToMatch) {
    if (!propsToMatch) return;
    var urlRe = toRegExp(urlToMatch || "");
    var xp = /^xpath\(([\s\S]+)\)$/.exec(propsToMatch);
    hookResponses(function (d) { return urlRe.test(d.url); }, function (text) {
      if (!/^\s*</.test(text)) return text;
      var doc; try { doc = new DOMParser().parseFromString(text, "text/xml"); } catch (e) { return text; }
      if (!doc || doc.querySelector("parsererror")) return text;
      if (optionalProp && !doc.querySelector(optionalProp)) return text;
      var nodes = [];
      if (xp) {
        var res = doc.evaluate(xp[1], doc, null, XPathResult.ORDERED_NODE_SNAPSHOT_TYPE, null);
        for (var i = 0; i < res.snapshotLength; i += 1) nodes.push(res.snapshotItem(i));
      } else {
        try { nodes = [].slice.call(doc.querySelectorAll(propsToMatch)); } catch (e) { return text; }
      }
      if (!nodes.length) return text;
      nodes.forEach(function (n) {
        if (n.nodeType === 2 && n.ownerElement) n.ownerElement.removeAttribute(n.nodeName);
        else if (n.parentNode) n.parentNode.removeChild(n);
      });
      return new XMLSerializer().serializeToString(doc);
    });
  };
  S["m3u-prune"] = function (propsToRemove, urlToMatch) {
    if (!propsToRemove) return;
    var re = toRegExp(propsToRemove);
    var urlRe = toRegExp(urlToMatch || "");
    hookResponses(function (d) { return urlRe.test(d.url); }, function (text) {
      if (text.indexOf("#EXTM3U") === -1) return text;
      var lines = text.split(/\r?\n/);
      var drop = {};
      lines.forEach(function (line, i) {
        if (!re.test(line)) return;
        drop[i] = true;
        if (/^#EXTINF/.test(line) && i + 1 < lines.length && lines[i + 1].charAt(0) !== "#") drop[i + 1] = true;
        if (line.charAt(0) !== "#" && i > 0 && /^#EXTINF/.test(lines[i - 1])) drop[i - 1] = true;
      });
      return lines.filter(function (_, i) { return !drop[i]; }).join("\n");
    });
  };

  S["log"] = function () { log.apply(null, arguments); };

  // ---------------------------------------------------- shared DOM observer
  var observers = [];
  var scheduled = false;
  var mainObserver = null;
  function flush() {
    scheduled = false;
    observers.forEach(function (fn) { try { fn(); } catch (e) {} });
  }
  function observe(fn) {
    observers.push(fn);
    if (mainObserver) return;
    mainObserver = new MutationObserver(function () {
      if (scheduled) return;
      scheduled = true;
      (window.requestAnimationFrame || nativeSetTimeout)(flush);
    });
    var start = function () {
      mainObserver.observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ["class", "id", "style"] });
    };
    if (document.documentElement) start(); else onReady(start);
  }

  // ----------------------------------------------------------- extended CSS
  var EXT = ["contains", "has-text", "-abp-contains", "upward", "nth-ancestor", "matches-css",
    "matches-css-before", "matches-css-after", "matches-attr", "matches-property", "remove",
    "min-text-length", "xpath", "style"];

  // Split "div.a:contains(x) > span:upward(2)" into a list of steps.
  function parseExtended(text) {
    var style = null;
    var selector = text;
    var brace = -1;
    var depth = 0;
    var quote = null;
    for (var j = 0; j < text.length; j += 1) {
      var ch = text.charAt(j);
      if (quote) { if (ch === "\\") j += 1; else if (ch === quote) quote = null; continue; }
      if (ch === "\"" || ch === "'") quote = ch;
      else if (ch === "(" || ch === "[") depth += 1;
      else if (ch === ")" || ch === "]") depth -= 1;
      else if (ch === "{" && depth === 0) { brace = j; break; }
    }
    if (brace !== -1) {
      selector = text.slice(0, brace).trim();
      style = text.slice(brace + 1, text.lastIndexOf("}")).trim();
    }
    var steps = [];
    var native = "";
    var i = 0;
    while (i < selector.length) {
      var c = selector.charAt(i);
      if (c === ":") {
        var m = /^:([-\w]+)\(/.exec(selector.slice(i));
        if (m && EXT.indexOf(m[1]) !== -1) {
          var start = i + m[0].length;
          var d = 1;
          var k = start;
          var q = null;
          while (k < selector.length && d > 0) {
            var ck = selector.charAt(k);
            if (q) { if (ck === "\\") k += 1; else if (ck === q) q = null; }
            else if (ck === "\"" || ck === "'") q = ck;
            else if (ck === "(") d += 1;
            else if (ck === ")") d -= 1;
            k += 1;
          }
          if (d !== 0) return null;
          steps.push({ native: native, op: m[1], arg: selector.slice(start, k - 1) });
          native = "";
          i = k;
          continue;
        }
      }
      native += c;
      i += 1;
    }
    if (native.trim()) steps.push({ native: native, op: null, arg: null });
    if (!steps.length) return null;
    var remove = false;
    if (style && /(^|;)\s*remove\s*:\s*true\s*;?\s*$/.test(style)) { remove = true; style = null; }
    steps.forEach(function (s) {
      if (s.op === "remove") { remove = true; s.op = null; }
      else if (s.op === "style") { style = s.arg; s.op = null; }
    });
    steps = steps.filter(function (s) { return s.op || s.native.trim(); });
    if (!steps.length) return null;
    return { steps: steps, style: style, remove: remove };
  }
  function textMatcher(arg) {
    var a = String(arg).trim();
    if ((a.charAt(0) === "\"" && a.slice(-1) === "\"") || (a.charAt(0) === "'" && a.slice(-1) === "'")) a = a.slice(1, -1);
    var m = /^\/([\s\S]+)\/([gimsuy]*)$/.exec(a);
    if (m) { var re; try { re = new RegExp(m[1], m[2]); } catch (e) { return function () { return false; }; } return function (t) { return re.test(t); }; }
    return function (t) { return t.indexOf(a) !== -1; };
  }
  function applyStep(elements, step) {
    var out = elements;
    var nat = step.native;
    if (nat && nat.trim()) {
      var trimmed = nat.replace(/^\s+/, "");
      var combinator = /^[>+~]/.test(trimmed) || /^\s/.test(nat);
      if (elements === null) {
        try { out = Array.prototype.slice.call(document.querySelectorAll(nat.trim())); } catch (e) { return []; }
      } else if (combinator) {
        var acc = [];
        elements.forEach(function (el) {
          var sel = /^[+~]/.test(trimmed) ? null : ":scope " + trimmed;
          try {
            if (sel) acc.push.apply(acc, el.querySelectorAll(sel));
            else if (el.parentElement) {
              Array.prototype.forEach.call(el.parentElement.querySelectorAll(":scope > " + trimmed.slice(1).trim()), function (sib) {
                if (sib.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_PRECEDING) {
                  if (trimmed.charAt(0) === "~" || sib.previousElementSibling === el) acc.push(sib);
                }
              });
            }
          } catch (e) {}
        });
        out = acc;
      } else {
        out = elements.filter(function (el) { try { return el.matches("*" + nat); } catch (e) { return false; } });
      }
    } else if (elements === null) {
      out = Array.prototype.slice.call(document.querySelectorAll("*"));
    }
    if (!step.op) return out;
    var arg = step.arg;
    switch (step.op) {
      case "contains": case "has-text": case "-abp-contains": {
        var tm = textMatcher(arg);
        return out.filter(function (el) { return tm(el.textContent || ""); });
      }
      case "min-text-length": {
        var n = parseInt(arg, 10) || 0;
        return out.filter(function (el) { return (el.textContent || "").length >= n; });
      }
      case "upward": case "nth-ancestor": {
        var num = /^\d+$/.test(arg.trim()) ? parseInt(arg, 10) : null;
        var res = [];
        out.forEach(function (el) {
          var p = el;
          if (num !== null) { for (var i = 0; i < num && p; i += 1) p = p.parentElement; }
          else { try { p = el.parentElement && el.parentElement.closest(arg); } catch (e) { p = null; } }
          if (p && res.indexOf(p) === -1) res.push(p);
        });
        return res;
      }
      case "matches-css": case "matches-css-before": case "matches-css-after": {
        var pseudo = step.op === "matches-css" ? null : (step.op === "matches-css-before" ? "::before" : "::after");
        var idx = arg.indexOf(":");
        if (idx < 0) return [];
        var prop = arg.slice(0, idx).trim();
        var vm = textMatcher(arg.slice(idx + 1).trim());
        return out.filter(function (el) {
          try { return vm(window.getComputedStyle(el, pseudo).getPropertyValue(prop)); } catch (e) { return false; }
        });
      }
      case "matches-attr": {
        var parts = /^\s*"?([^"=]+)"?\s*(?:=\s*"?([\s\S]*?)"?)?\s*$/.exec(arg);
        if (!parts) return [];
        var nameM = textMatcher(parts[1]);
        var valM = parts[2] !== undefined ? textMatcher(parts[2]) : null;
        return out.filter(function (el) {
          return Array.prototype.some.call(el.attributes, function (a) { return nameM(a.name) && (!valM || valM(a.value)); });
        });
      }
      case "matches-property": {
        var pp = /^\s*"?([^"=]+)"?\s*(?:=\s*"?([\s\S]*?)"?)?\s*$/.exec(arg);
        if (!pp) return [];
        var chain = pp[1].split(".");
        var pv = pp[2] !== undefined ? textMatcher(pp[2]) : null;
        return out.filter(function (el) {
          var v = el;
          for (var i = 0; i < chain.length; i += 1) { if (v == null) return false; v = v[chain[i]]; }
          return v !== undefined && (!pv || pv(String(v)));
        });
      }
      case "xpath": {
        var found = [];
        var roots = elements === null && !nat.trim() ? [document] : out;
        roots.forEach(function (root) {
          try {
            var r = document.evaluate(arg, root, null, XPathResult.ORDERED_NODE_SNAPSHOT_TYPE, null);
            for (var i = 0; i < r.snapshotLength; i += 1) { var n = r.snapshotItem(i); if (n.nodeType === 1) found.push(n); }
          } catch (e) {}
        });
        return found;
      }
      default:
        return [];
    }
  }
  function runExtended(rules) {
    var parsed = rules.map(parseExtended).filter(Boolean);
    if (!parsed.length) return;
    var applied = new WeakMap();
    function apply() {
      parsed.forEach(function (rule) {
        var els = null;
        for (var i = 0; i < rule.steps.length; i += 1) {
          els = applyStep(els, rule.steps[i]);
          if (!els.length) return;
        }
        (els || []).forEach(function (el) {
          if (el === document.documentElement || el === document.body) return;
          if (rule.remove) { el.remove(); return; }
          if (applied.get(el) === rule) return;
          applied.set(el, rule);
          if (rule.style) {
            rule.style.split(";").forEach(function (decl) {
              var k = decl.indexOf(":");
              if (k < 0) return;
              var prop = decl.slice(0, k).trim();
              var val = decl.slice(k + 1).trim();
              var important = /!important$/.test(val);
              el.style.setProperty(prop, val.replace(/\s*!important$/, ""), important ? "important" : "");
            });
          } else {
            el.style.setProperty("display", "none", "important");
          }
        });
      });
    }
    onReady(apply);
    observe(apply);
  }

  // ------------------------------------------------------------ popup guard
  // Stops pop-ups and pop-unders the way AdGuard's popup blocker does:
  //  * window.open without a user gesture,
  //  * window.open / hidden-link clicks fired from a document-wide click
  //    handler when the user did not click a link or button,
  //  * any popup to a known popup-ad domain ($popup filter rules).
  // Real links, buttons and same-site popups keep working.
  function popupGuard(opts) {
    var domains = {};
    (opts.domains || []).forEach(function (d) { domains[d] = true; });
    var depth = 0;
    var currentEvent = null;
    var docTargets = [window, document];
    function isDocTarget(t) { return docTargets.indexOf(t) !== -1 || t === document.documentElement || t === document.body; }
    function hostOf(url) {
      try { return new URL(url, location.href).hostname.toLowerCase(); } catch (e) { return ""; }
    }
    function knownPopupHost(host) {
      var h = host;
      while (h) {
        if (domains[h]) return true;
        var i = h.indexOf(".");
        if (i < 0) break;
        h = h.slice(i + 1);
      }
      return false;
    }
    function sameSite(host) {
      var a = location.hostname.split(".").slice(-2).join(".");
      var b = host.split(".").slice(-2).join(".");
      return !host || a === b;
    }
    function interactive(target) {
      if (!(target instanceof Element)) return false;
      return !!target.closest("a[href],button,input,select,textarea,label,summary,[role=button],[role=link],[role=menuitem],[contenteditable]");
    }
    function gestureActive() {
      var ua = navigator.userActivation;
      return ua ? ua.isActive : true;
    }
    function suspicious(url) {
      var host = hostOf(url);
      if (knownPopupHost(host)) return true;
      if (sameSite(host)) return false;
      if (!gestureActive()) return true;
      // Opened from a page-wide click/mousedown handler while the user clicked
      // something that is not a link or control: the classic pop-under.
      if (depth > 0 && currentEvent && !interactive(currentEvent.target)) return true;
      return false;
    }

    var toastHost = null;
    function notify(url) {
      try {
        if (window.top !== window) return;
        if (!toastHost) {
          toastHost = document.createElement("div");
          toastHost.style.cssText = "all:initial;position:fixed;z-index:2147483647;right:16px;bottom:16px;";
          var root = toastHost.attachShadow({ mode: "closed" });
          // Built with DOM calls (not innerHTML) so Trusted Types pages work.
          var box = document.createElement("div");
          box.style.cssText = "font:13px/1.4 'Segoe UI',system-ui,sans-serif;background:#0f1411;color:#e6f2ea;border:1px solid #22e48a;border-radius:10px;padding:10px 12px;box-shadow:0 8px 28px rgba(0,0,0,.4);display:flex;gap:10px;align-items:center;max-width:360px";
          var label = document.createElement("span");
          var brand = document.createElement("b");
          brand.style.cssText = "color:#22e48a;font-weight:600";
          brand.textContent = "CleanNet";
          label.appendChild(brand);
          label.appendChild(document.createTextNode(" blocked a pop-up"));
          var btnCss = "all:unset;cursor:pointer;font-weight:600;";
          var openB = document.createElement("button");
          openB.style.cssText = btnCss + "color:#22e48a";
          openB.textContent = "Open";
          var closeB = document.createElement("button");
          closeB.style.cssText = btnCss + "color:#9fb3a7";
          closeB.textContent = "\u2715";
          closeB.setAttribute("aria-label", "Dismiss");
          box.appendChild(label);
          box.appendChild(openB);
          box.appendChild(closeB);
          root.appendChild(box);
          toastHost._open = openB;
          (document.body || document.documentElement).appendChild(toastHost);
          closeB.addEventListener("click", function () { toastHost.style.display = "none"; });
        }
        var openBtn = toastHost._open;
        openBtn.onclick = function () { toastHost.style.display = "none"; nativeOpen.call(window, url, "_blank", "noopener"); };
        openBtn.style.display = url && /^https?:/.test(url) ? "" : "none";
        toastHost.style.display = "";
        clearTimeout(toastHost._t);
        toastHost._t = nativeSetTimeout(function () { toastHost.style.display = "none"; }, 6000);
      } catch (e) {}
    }

    // Track page-wide click handlers.
    var nativeAdd = EventTarget.prototype.addEventListener;
    var nativeRemove = EventTarget.prototype.removeEventListener;
    var wrapped = new WeakMap();
    var CLICKISH = { click: 1, mousedown: 1, mouseup: 1, pointerdown: 1, pointerup: 1, touchstart: 1, touchend: 1, auxclick: 1 };
    EventTarget.prototype.addEventListener = function (type, listener, options) {
      if (listener && CLICKISH[type] && isDocTarget(this)) {
        var w = wrapped.get(listener);
        if (!w) {
          w = function (ev) {
            depth += 1;
            var prev = currentEvent;
            currentEvent = ev;
            try {
              return typeof listener === "function" ? listener.apply(this, arguments) : listener.handleEvent(ev);
            } finally { depth -= 1; currentEvent = prev; }
          };
          wrapped.set(listener, w);
        }
        return nativeAdd.call(this, type, w, options);
      }
      return nativeAdd.apply(this, arguments);
    };
    EventTarget.prototype.removeEventListener = function (type, listener, options) {
      var w = listener && wrapped.get(listener);
      return nativeRemove.call(this, type, w || listener, options);
    };

    var nativeOpen = window.open;
    window.open = new Proxy(nativeOpen, {
      apply: function (target, thisArg, args) {
        var url = args[0] == null ? "" : String(args[0]);
        if (suspicious(url)) {
          log("popup blocked", url);
          notify(url);
          return fakeWindow(url);
        }
        return Reflect.apply(target, thisArg, args);
      }
    });

    // Pop-unders that click a detached or invisible target=_blank link.
    function blockedAnchor(a) {
      if (!(a instanceof HTMLAnchorElement)) return false;
      var t = (a.getAttribute("target") || "").toLowerCase();
      if (t !== "_blank" && t !== "_new") return false;
      var href = a.href;
      if (!href || !suspiciousLink(a)) return false;
      log("popup link blocked", href);
      notify(href);
      return true;
    }
    function suspiciousLink(a) {
      var host = hostOf(a.href);
      if (knownPopupHost(host)) return true;
      if (sameSite(host)) return false;
      var hidden = !a.isConnected || !a.offsetParent && getComputedStyle(a).position !== "fixed";
      return hidden && (depth > 0 || !gestureActive());
    }
    var nativeClick = HTMLElement.prototype.click;
    HTMLElement.prototype.click = function () {
      if (blockedAnchor(this)) return;
      return nativeClick.apply(this, arguments);
    };
    var nativeDispatch = EventTarget.prototype.dispatchEvent;
    EventTarget.prototype.dispatchEvent = function (ev) {
      if (ev && ev.type === "click" && !ev.isTrusted && blockedAnchor(this)) return false;
      return nativeDispatch.apply(this, arguments);
    };
    // Real clicks on links to known popup-ad domains (overlay ads).
    nativeAdd.call(document, "click", function (ev) {
      var a = ev.target instanceof Element ? ev.target.closest("a[href]") : null;
      if (a && knownPopupHost(hostOf(a.href)) && !sameSite(hostOf(a.href))) {
        ev.preventDefault();
        ev.stopImmediatePropagation();
        notify(a.href);
      }
    }, true);
  }

  // ------------------------------------------------------------------- run
  if (cfg.css) {
    try {
      var st = document.createElement("style");
      st.textContent = cfg.css;
      (document.head || document.documentElement).appendChild(st);
    } catch (e) {}
  }
  (cfg.scriptlets || []).forEach(function (item) {
    var fn = S[item[0]];
    if (!fn) return;
    try { fn.apply(null, item.slice(1)); } catch (e) { log("scriptlet failed", item[0], e); }
  });
  if (cfg.popup && cfg.popup.enabled) {
    try { popupGuard(cfg.popup); } catch (e) { log("popup guard failed", e); }
  }
  if (cfg.extended && cfg.extended.length) {
    try { runExtended(cfg.extended); } catch (e) { log("extended css failed", e); }
  }
}
