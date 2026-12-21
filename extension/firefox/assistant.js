// CleanNet Assistant: a small shield button in the corner of each page with a
// menu for that site (filtering on or off, a 30-second pause, blocking an
// element). Shared by the CleanNet app, which serves it to the pages it
// filters, and by the CleanNet Shield extension.
//
// opts: {
//   source: "app" | "extension",
//   host: the page's host name,
//   filtering: whether CleanNet filters this site,
//   act(name, value) -> Promise<{ok, error}>: "filter" (true/false), "pause"
//     (30 seconds) and "rule" (a CSS selector to hide on this site),
//   prefs: optional { get(callback), set(values) } for the icon corner.
// }
// eslint-disable-next-line no-unused-vars
function cleannetAssistant(opts) {
  "use strict";
  if (window.top !== window || !opts || typeof opts.act !== "function") return;
  const doc = document;
  const MARK = "data-cleannet-shield";
  const fromApp = opts.source === "app";
  const host = String(opts.host || location.hostname);
  let filtering = opts.filtering !== false;
  // The extension's copy takes precedence when both are present.
  if (!fromApp && doc.documentElement) doc.documentElement.setAttribute(MARK, "1");

  const CORNERS = ["br", "bl", "tl", "tr"];
  let corner = "br";
  const store = opts.prefs || {
    get(cb) {
      let v = null;
      try { v = JSON.parse(window.localStorage.getItem("__cleannet_assistant") || "null"); } catch (e) { /* storage blocked */ }
      cb(v || {});
    },
    set(values) {
      try { window.localStorage.setItem("__cleannet_assistant", JSON.stringify(values)); } catch (e) { /* storage blocked */ }
    }
  };

  const STYLE = `
:host{all:initial}
*{box-sizing:border-box}
.btn{position:fixed;z-index:2;width:44px;height:44px;border-radius:50%;padding:0;margin:0;background:#1f1f1f;border:1px solid #4d4d4d;box-shadow:0 4px 16px rgba(0,0,0,.35);display:flex;align-items:center;justify-content:center;cursor:pointer;opacity:.6;transition:opacity .15s,transform .15s}
.btn:hover,.btn:focus-visible,.btn.open{opacity:1;transform:scale(1.06);outline:none}
.btn svg{width:26px;height:26px;display:block}
.menu{position:fixed;z-index:3;width:300px;max-width:calc(100vw - 24px);background:#2a2a2a;color:#e4e4e4;border:1px solid #3d3d3d;border-radius:12px;box-shadow:0 12px 40px rgba(0,0,0,.45);font:14px/1.35 "Segoe UI",system-ui,-apple-system,sans-serif;overflow:hidden;display:none;text-align:left}
.menu.open{display:block}
.head{display:flex;align-items:center;justify-content:space-between;gap:8px;padding:14px 12px 14px 16px;border-bottom:1px solid #3d3d3d}
.site{font-weight:600;font-size:15px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.close{background:none;border:0;color:#c3c3c3;cursor:pointer;padding:4px;border-radius:6px;line-height:0}
.close:hover,.close:focus-visible{background:#3d3d3d;outline:none}
.close svg{width:16px;height:16px}
.row{display:flex;align-items:center;justify-content:space-between;gap:12px;padding:12px 16px;cursor:pointer}
.switch{position:relative;width:36px;height:20px;flex:none;border-radius:10px;background:#4d4d4d;transition:background .15s}
.switch::after{content:"";position:absolute;top:2px;left:2px;width:16px;height:16px;border-radius:50%;background:#e4e4e4;transition:left .15s}
.switch.on{background:#67b279}
.switch.on::after{left:18px}
.item{display:flex;gap:14px;align-items:center;width:100%;margin:0;padding:11px 16px;background:none;border:0;color:inherit;font:inherit;text-align:left;cursor:pointer}
.item:hover,.item:focus-visible,.row:hover{background:#3d3d3d;outline:none}
.item[disabled]{opacity:.45;cursor:default;background:none}
.item svg{width:18px;height:18px;flex:none;fill:none;stroke:#969696;stroke-width:1.6;stroke-linecap:round;stroke-linejoin:round}
.note{padding:10px 16px;color:#969696;font-size:12px;border-top:1px solid #3d3d3d}
.note.warn{color:#f0a35e}
.hl{position:fixed;z-index:1;pointer-events:none;border:2px solid #67b279;background:rgba(103,178,121,.18);border-radius:2px;display:none}
.bar{position:fixed;z-index:4;left:50%;top:16px;transform:translateX(-50%);display:none;align-items:center;gap:10px;max-width:calc(100vw - 24px);background:#2a2a2a;color:#e4e4e4;border:1px solid #67b279;border-radius:10px;padding:8px 10px 8px 14px;font:13px/1.35 "Segoe UI",system-ui,sans-serif;box-shadow:0 8px 28px rgba(0,0,0,.45)}
.bar.show{display:flex}
.bar .msg{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.bar button{font:inherit;border-radius:7px;padding:5px 10px;cursor:pointer;border:1px solid #4d4d4d;background:#3d3d3d;color:#e4e4e4;white-space:nowrap}
.bar button.primary{background:#67b279;border-color:#67b279;color:#10261a;font-weight:600}
.bar button:hover{filter:brightness(1.1)}
`;

  // Icons are built with DOM calls (no innerHTML), so pages that require
  // Trusted Types still show them.
  const SVG_NS = "http://www.w3.org/2000/svg";
  function svg(viewBox, parts, attrs) {
    const node = doc.createElementNS(SVG_NS, "svg");
    node.setAttribute("viewBox", viewBox);
    node.setAttribute("aria-hidden", "true");
    for (const [k, v] of Object.entries(attrs || {})) node.setAttribute(k, v);
    for (const [tag, a] of parts) {
      const child = doc.createElementNS(SVG_NS, tag);
      for (const [k, v] of Object.entries(a)) child.setAttribute(k, v);
      node.appendChild(child);
    }
    return node;
  }
  const ICONS = {
    shield: (on) => svg("0 0 24 24", [
      ["path", { d: "M12 2.5 4 5.6v5.9c0 4.9 3.4 8.9 8 10 4.6-1.1 8-5.1 8-10V5.6z", fill: on ? "#67b279" : "#6d6d6d" }],
      on
        ? ["path", { d: "m8.4 12.2 2.5 2.5 4.9-5", fill: "none", stroke: "#10261a", "stroke-width": "2", "stroke-linecap": "round", "stroke-linejoin": "round" }]
        : ["path", { d: "M9 12h6", stroke: "#1f1f1f", "stroke-width": "2", "stroke-linecap": "round" }]
    ]),
    close: () => svg("0 0 16 16", [["path", { d: "m3.5 3.5 9 9m0-9-9 9", stroke: "currentColor", "stroke-width": "1.8", "stroke-linecap": "round" }]]),
    clock: () => svg("0 0 24 24", [["circle", { cx: "12", cy: "12", r: "8.5" }], ["path", { d: "M12 7.5V12l3 2" }]]),
    pick: () => svg("0 0 24 24", [["rect", { x: "3.5", y: "4.5", width: "17", height: "15", rx: "2" }], ["path", { d: "m3.5 16 5-5 4 4 3-3 5 5" }]]),
    check: () => svg("0 0 24 24", [["path", { d: "M12 3 5 5.8v5.6c0 4.3 3 7.9 7 9 4-1.1 7-4.7 7-9V5.8z" }], ["path", { d: "m9.5 12 1.8 1.8 3.5-3.6" }]]),
    move: () => svg("0 0 24 24", [["path", { d: "M12 3v18M3 12h18M12 3l-2.5 2.5M12 3l2.5 2.5M12 21l-2.5-2.5M12 21l2.5-2.5M3 12l2.5-2.5M3 12l2.5 2.5M21 12l-2.5-2.5M21 12l-2.5 2.5" }]]),
    hide: () => svg("0 0 24 24", [["path", { d: "M3 3l18 18M10.6 6.1A9.7 9.7 0 0 1 12 6c5 0 8.5 4.5 9.5 6-.5.8-1.6 2.3-3.2 3.6M6.4 7.6C4.6 8.9 3.2 10.6 2.5 12c1 1.5 4.5 6 9.5 6 1.5 0 2.9-.4 4.1-1" }], ["path", { d: "M9.9 9.9a3 3 0 0 0 4.2 4.2" }]])
  };

  let shell = null;
  let ui = null;
  let watcher = null;
  let removed = false;

  function el(tag, cls, child) {
    const node = doc.createElement(tag);
    if (cls) node.className = cls;
    if (typeof child === "string") node.textContent = child;
    else if (child) node.appendChild(child);
    return node;
  }

  function applyStyles(root) {
    try {
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(STYLE);
      root.adoptedStyleSheets = [sheet];
      return;
    } catch (e) { /* constructable stylesheets unavailable */ }
    root.appendChild(el("style", null, STYLE));
  }

  function place() {
    if (!ui) return;
    const bottom = corner[0] === "b";
    const right = corner[1] === "r";
    const set = (node, offset) => {
      node.style.top = bottom ? "auto" : offset + "px";
      node.style.bottom = bottom ? offset + "px" : "auto";
      node.style.left = right ? "auto" : "16px";
      node.style.right = right ? "16px" : "auto";
    };
    set(ui.btn, 16);
    set(ui.menu, 68);
  }

  function setNote(text, warn) {
    ui.note.textContent = text;
    ui.note.className = warn ? "note warn" : "note";
  }

  function render() {
    ui.btn.replaceChildren(ICONS.shield(filtering));
    ui.btn.title = filtering ? "CleanNet is filtering this site" : "CleanNet is not filtering this site";
    ui.toggle.className = filtering ? "switch on" : "switch";
    ui.row.setAttribute("aria-checked", String(filtering));
    ui.pause.disabled = !filtering;
    ui.pick.disabled = !filtering;
    setNote(filtering ? "Protected by CleanNet" : "Filtering is off for this site");
  }

  function openMenu(open) {
    ui.menu.classList.toggle("open", open);
    ui.btn.classList.toggle("open", open);
    ui.btn.setAttribute("aria-expanded", String(open));
  }

  function run(name, value, done, failed) {
    setNote("Working…");
    const fail = (text) => {
      setNote(text, true);
      if (failed) failed(text);
    };
    let result;
    try { result = Promise.resolve(opts.act(name, value)); } catch (e) { result = Promise.reject(e); }
    result.then((res) => {
      if (res && res.ok) done(res);
      else fail((res && res.error) || "CleanNet did not accept that.");
    }, () => fail("CleanNet is not reachable right now."));
  }

  function reloadSoon(text) {
    setNote(text);
    setTimeout(() => location.reload(), 350);
  }

  // ---- Element picker ------------------------------------------------------
  const picker = { on: false, target: null };

  function selectorFor(node) {
    const parts = [];
    while (node && node.nodeType === 1 && parts.length < 7) {
      if (node.id && /^[A-Za-z][\w-]*$/.test(node.id)) {
        const id = "#" + CSS.escape(node.id);
        if (doc.querySelectorAll(id).length === 1) {
          parts.unshift(id);
          break;
        }
      }
      let part = node.tagName.toLowerCase();
      const classes = Array.from(node.classList).filter((c) => /^[A-Za-z_-][\w-]*$/.test(c)).slice(0, 2);
      if (classes.length) part += "." + classes.map((c) => CSS.escape(c)).join(".");
      const parent = node.parentElement;
      if (parent) {
        const same = Array.from(parent.children).filter((c) => c.tagName === node.tagName);
        if (same.length > 1) part += ":nth-of-type(" + (same.indexOf(node) + 1) + ")";
      }
      parts.unshift(part);
      if (!parent || parent === doc.body || parent === doc.documentElement) break;
      node = parent;
    }
    const selector = parts.join(" > ");
    try {
      if (selector && doc.querySelector(selector)) return selector;
    } catch (e) { /* invalid selector */ }
    return null;
  }

  function highlight(node) {
    picker.target = node;
    if (!node) {
      ui.hl.style.display = "none";
      return;
    }
    const r = node.getBoundingClientRect();
    ui.hl.style.display = "block";
    ui.hl.style.left = r.left + "px";
    ui.hl.style.top = r.top + "px";
    ui.hl.style.width = r.width + "px";
    ui.hl.style.height = r.height + "px";
  }

  function showBar(message, buttons) {
    ui.barMsg.textContent = message;
    ui.barButtons.textContent = "";
    for (const [label, primary, handler] of buttons) {
      const b = el("button", primary ? "primary" : "");
      b.type = "button";
      b.textContent = label;
      b.addEventListener("click", handler);
      ui.barButtons.appendChild(b);
    }
    ui.bar.classList.add("show");
  }

  function hideBar(after) {
    if (after) setTimeout(() => ui.bar.classList.remove("show"), after);
    else ui.bar.classList.remove("show");
  }

  function pageTarget(event) {
    const node = event.target;
    if (!node || node === shell || node.nodeType !== 1) return null;
    if (node === doc.documentElement || node === doc.body) return null;
    return node;
  }

  function onMove(event) {
    if (picker.on) highlight(pageTarget(event));
  }

  function swallow(event) {
    if (!picker.on || event.target === shell) return;
    event.preventDefault();
    event.stopPropagation();
    event.stopImmediatePropagation();
  }

  function onPick(event) {
    if (!picker.on || event.target === shell) return;
    swallow(event);
    const node = pageTarget(event);
    if (!node) return;
    stopListening();
    highlight(node);
    confirmPick(node);
  }

  function onKey(event) {
    if (event.key === "Escape" && (picker.on || ui.bar.classList.contains("show"))) {
      event.preventDefault();
      cancelPick();
    }
  }

  function stopListening() {
    picker.on = false;
    window.removeEventListener("mousemove", onMove, true);
    window.removeEventListener("click", onPick, true);
    for (const type of ["mousedown", "mouseup", "pointerdown", "pointerup", "auxclick"]) {
      window.removeEventListener(type, swallow, true);
    }
  }

  function cancelPick() {
    stopListening();
    highlight(null);
    hideBar();
    window.removeEventListener("keydown", onKey, true);
  }

  function confirmPick(node) {
    const selector = selectorFor(node);
    if (!selector) {
      showBar("CleanNet could not identify that element.", [["Pick again", true, startPick], ["Cancel", false, cancelPick]]);
      return;
    }
    const count = (() => { try { return doc.querySelectorAll(selector).length; } catch (e) { return 1; } })();
    const parent = node.parentElement;
    const buttons = [
      ["Block", true, () => blockSelector(selector)],
      ["Cancel", false, cancelPick]
    ];
    if (parent && parent !== doc.body && parent !== doc.documentElement) {
      buttons.splice(1, 0, ["Bigger area", false, () => { highlight(parent); confirmPick(parent); }]);
    }
    showBar(count > 1 ? `Block ${count} matching elements on ${host}?` : `Block this element on ${host}?`, buttons);
  }

  function blockSelector(selector) {
    highlight(null);
    showBar("Saving…", []);
    run("rule", selector, (res) => {
      try {
        doc.querySelectorAll(selector).forEach((node) => node.style.setProperty("display", "none", "important"));
      } catch (e) { /* selector changed */ }
      showBar(res && res.message ? res.message : "Blocked. CleanNet will hide it on this site from now on.", []);
      hideBar(2200);
      window.removeEventListener("keydown", onKey, true);
    }, (text) => showBar(text, [["Close", false, cancelPick]]));
  }

  function startPick() {
    openMenu(false);
    highlight(null);
    picker.on = true;
    showBar("Click the element you want to block. Esc cancels.", [["Cancel", false, cancelPick]]);
    window.addEventListener("mousemove", onMove, true);
    window.addEventListener("click", onPick, true);
    for (const type of ["mousedown", "mouseup", "pointerdown", "pointerup", "auxclick"]) {
      window.addEventListener(type, swallow, true);
    }
    window.addEventListener("keydown", onKey, true);
  }

  // ---- Build ---------------------------------------------------------------
  function build() {
    if (shell || removed || !doc.documentElement) return;
    shell = doc.createElement("cleannet-assistant");
    for (const [k, v] of [["all", "initial"], ["position", "fixed"], ["z-index", "2147483646"], ["top", "0"], ["left", "0"], ["width", "0"], ["height", "0"], ["display", "block"]]) {
      shell.style.setProperty(k, v, "important");
    }
    let root;
    try { root = shell.attachShadow({ mode: "closed" }); } catch (e) { shell = null; return; }
    applyStyles(root);

    const btn = el("button", "btn");
    btn.type = "button";
    btn.setAttribute("aria-haspopup", "menu");
    btn.setAttribute("aria-label", "CleanNet Assistant");

    const menu = el("div", "menu");
    menu.setAttribute("role", "menu");
    const head = el("div", "head");
    const site = el("div", "site");
    site.textContent = host;
    const close = el("button", "close", ICONS.close());
    close.type = "button";
    close.setAttribute("aria-label", "Close");
    head.append(site, close);

    const row = el("div", "row");
    row.setAttribute("role", "switch");
    row.tabIndex = 0;
    const rowText = el("span");
    rowText.textContent = "Filtering on this website";
    const toggle = el("span", "switch");
    row.append(rowText, toggle);

    const item = (icon, label) => {
      const b = el("button", "item", ICONS[icon]());
      b.type = "button";
      b.setAttribute("role", "menuitem");
      const span = el("span");
      span.textContent = label;
      b.appendChild(span);
      return b;
    };
    const pause = item("clock", "Don't filter for 30 seconds");
    const pick = item("pick", "Block an element");
    const check = item("check", "Check this site on VirusTotal");
    const move = item("move", "Move icon to the next corner");
    const hide = item("hide", "Hide icon on this page");
    const note = el("div", "note");
    menu.append(head, row, pause, pick, check, move, hide, note);

    const hl = el("div", "hl");
    const bar = el("div", "bar");
    const barMsg = el("span", "msg");
    const barButtons = el("span");
    barButtons.style.display = "flex";
    barButtons.style.gap = "6px";
    bar.append(barMsg, barButtons);

    root.append(hl, btn, menu, bar);
    ui = { btn, menu, row, toggle, pause, pick, note, hl, bar, barMsg, barButtons };

    btn.addEventListener("click", () => openMenu(!menu.classList.contains("open")));
    close.addEventListener("click", () => openMenu(false));
    const flip = () => {
      const next = !filtering;
      run("filter", next, () => {
        filtering = next;
        render();
        reloadSoon(next ? "Filtering is on. Reloading…" : "Filtering is off for this site. Reloading…");
      });
    };
    row.addEventListener("click", flip);
    row.addEventListener("keydown", (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); flip(); } });
    pause.addEventListener("click", () => run("pause", 30, () => reloadSoon("Not filtering this site for 30 seconds. Reloading…")));
    pick.addEventListener("click", startPick);
    check.addEventListener("click", () => {
      openMenu(false);
      window.open("https://www.virustotal.com/gui/domain/" + encodeURIComponent(host), "_blank", "noopener,noreferrer");
    });
    move.addEventListener("click", () => {
      corner = CORNERS[(CORNERS.indexOf(corner) + 1) % CORNERS.length];
      place();
      store.set({ corner });
    });
    hide.addEventListener("click", () => {
      cancelPick();
      shell.style.setProperty("display", "none", "important");
    });
    doc.addEventListener("click", (e) => {
      if (e.target !== shell && menu.classList.contains("open")) openMenu(false);
    }, true);
    window.addEventListener("keydown", (e) => {
      if (e.key === "Escape" && menu.classList.contains("open")) openMenu(false);
    }, true);

    render();
    place();
    store.get((saved) => {
      if (saved && CORNERS.includes(saved.corner)) {
        corner = saved.corner;
        place();
      }
    });

    const mount = () => {
      if (shell.parentNode !== doc.documentElement) doc.documentElement.appendChild(shell);
    };
    mount();
    // Some pages rewrite <html>'s children; put the button back.
    watcher = new MutationObserver(() => {
      if (shell.parentNode !== doc.documentElement) mount();
      if (fromApp) {
        shell.style.setProperty("display", doc.documentElement.hasAttribute(MARK) ? "none" : "block", "important");
      }
    });
    watcher.observe(doc.documentElement, { childList: true, attributes: fromApp, attributeFilter: fromApp ? [MARK] : undefined });
    if (fromApp && doc.documentElement.hasAttribute(MARK)) shell.style.setProperty("display", "none", "important");
  }

  if (doc.readyState === "loading") doc.addEventListener("DOMContentLoaded", build, { once: true });
  else build();

  return {
    setFiltering(value) {
      filtering = !!value;
      if (ui) render();
    },
    remove() {
      removed = true;
      if (watcher) watcher.disconnect();
      if (ui) cancelPick();
      if (shell) shell.remove();
      if (!fromApp && doc.documentElement) doc.documentElement.removeAttribute(MARK);
    }
  };
}
