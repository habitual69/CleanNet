// Page-level ("cosmetic") filtering, the part of AdGuard-style blocking that
// works inside the page instead of on the network:
//
//   example.com##.ad-slot                 element hiding
//   example.com#@#.ad-slot                element hiding exception
//   example.com#$#body { overflow: auto } CSS injection
//   example.com#?#div:contains(Sponsored) extended CSS (evaluated by runtime.js)
//   example.com#%#//scriptlet('set-constant', 'adsEnabled', 'false')
//   @@||example.com^$elemhide,jsinject    document-level exceptions
//   ||ads.example^$popup                  popup-only targets
//
// The index is built once per filter configuration; `payload_for` answers
// "what should run on this host" and is cached per host by the caller.

use std::collections::{HashMap, HashSet};

pub const FLAG_ELEMHIDE: u8 = 1; // no hiding / CSS rules at all
pub const FLAG_GENERICHIDE: u8 = 2; // no generic (domain-less) hiding rules
pub const FLAG_JSINJECT: u8 = 4; // no scriptlets / JS rules
pub const FLAG_CONTENT: u8 = 8; // no page modification at all
pub const FLAG_SPECIFICHIDE: u8 = 16; // no domain-specific hiding rules
pub const FLAG_DOCUMENT: u8 = 32; // the site is fully allowlisted

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Hide,
    Css,
    Ext,
    Scriptlet,
    Js,
}

impl Kind {
    fn tag(self) -> char {
        match self {
            Kind::Hide => 'h',
            Kind::Css => 'c',
            Kind::Ext => 'e',
            Kind::Scriptlet => 's',
            Kind::Js => 'j',
        }
    }
}

#[derive(Clone, Debug)]
struct Rule {
    kind: Kind,
    body: String,
    /// Parsed scriptlet name and arguments (Kind::Scriptlet only).
    scriptlet: Option<(String, Vec<String>)>,
    exclude: Vec<String>,
    category: u8,
}

#[derive(Default, Clone)]
pub struct Index {
    rules: Vec<Rule>,
    /// Domain-less hiding rules (with or without ~excluded domains).
    generic: Vec<usize>,
    /// Domain-less non-hiding rules (CSS, extended, scriptlets): rare but valid.
    generic_other: Vec<usize>,
    specific: HashMap<String, Vec<usize>>,
    /// `example.*` rules keyed by "example".
    wildcard: HashMap<String, Vec<usize>>,
    /// domain -> disabled rule keys (`#@#` and friends).
    exceptions: HashMap<String, HashSet<String>>,
    global_exceptions: HashSet<String>,
    flags: HashMap<String, u8>,
    popup_domains: HashSet<String>,
    seen: HashSet<(char, String, String)>,
    pub stats: Stats,
}

#[derive(Default, Clone, Copy, Debug, serde::Serialize)]
pub struct Stats {
    pub hide: usize,
    pub css: usize,
    pub extended: usize,
    pub scriptlets: usize,
    pub js: usize,
    pub exceptions: usize,
    pub popup: usize,
    pub skipped: usize,
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Payload {
    /// Site-specific hiding and CSS-injection rules.
    pub specific_css: String,
    /// Generic (all-sites) hiding rules that apply on this host. Usually the
    /// same text for every host; callers share it instead of inlining it.
    #[serde(skip)]
    pub generic_css: String,
    pub generic_hidden: bool,
    pub extended: Vec<String>,
    pub scriptlets: Vec<(String, Vec<String>)>,
    pub js: Vec<String>,
    pub disabled: bool,
}

const EXT_PSEUDOS: &[&str] = &[
    ":contains(",
    ":has-text(",
    ":-abp-contains(",
    ":upward(",
    ":nth-ancestor(",
    ":matches-css(",
    ":matches-css-before(",
    ":matches-css-after(",
    ":matches-attr(",
    ":matches-property(",
    ":xpath(",
    ":remove(",
    ":min-text-length(",
    ":-abp-properties(",
    ":if-not(",
    ":if(",
    ":others(",
    ":watch-attr(",
    ":style(",
];

/// Scriptlets implemented by runtime.js. Anything else is skipped rather than
/// injected as a call that would do nothing.
pub const SUPPORTED_SCRIPTLETS: &[&str] = &[
    "set-constant",
    "trusted-set-constant",
    "abort-on-property-read",
    "abort-on-property-write",
    "abort-current-inline-script",
    "abort-on-stack-trace",
    "prevent-setTimeout",
    "prevent-setInterval",
    "adjust-setTimeout",
    "adjust-setInterval",
    "prevent-addEventListener",
    "prevent-fetch",
    "prevent-xhr",
    "prevent-window-open",
    "prevent-eval-if",
    "prevent-element-src-loading",
    "set-cookie",
    "set-cookie-reload",
    "trusted-set-cookie",
    "trusted-set-cookie-reload",
    "remove-cookie",
    "set-local-storage-item",
    "trusted-set-local-storage-item",
    "set-session-storage-item",
    "trusted-set-session-storage-item",
    "remove-class",
    "remove-attr",
    "set-attr",
    "json-prune",
    "remove-node-text",
    "trusted-replace-node-text",
    "trusted-click-element",
    "href-sanitizer",
    "no-topics",
    "nowebrtc",
    "log",
    "trusted-replace-argument",
    "trusted-suppress-native-method",
    "trusted-prune-inbound-object",
    "trusted-replace-outbound-text",
    "trusted-set-attr",
    "trusted-create-element",
    "trusted-dispatch-event",
    "prevent-requestAnimationFrame",
    "prevent-innerHTML",
    "prevent-constructor",
    "prevent-refresh",
    "prevent-navigation",
    "noeval",
    "evaldata-prune",
    "spoof-css",
    "hide-in-shadow-dom",
    "remove-in-shadow-dom",
    "inject-css-in-shadow-dom",
    "json-prune-fetch-response",
    "json-prune-xhr-response",
    "trusted-replace-fetch-response",
    "trusted-replace-xhr-response",
    "xml-prune",
    "m3u-prune",
];

/// uBlock Origin scriptlet names that appear in AdGuard-compatible lists.
fn scriptlet_alias(name: &str) -> &str {
    let n = name
        .trim()
        .strip_prefix("ubo-")
        .unwrap_or(name.trim())
        .trim_end_matches(".js");
    match n {
        "set" | "set-constant" => "set-constant",
        "aopr" | "abort-on-property-read" => "abort-on-property-read",
        "aopw" | "abort-on-property-write" => "abort-on-property-write",
        "acis" | "acs" | "abort-current-inline-script" | "abort-current-script" => {
            "abort-current-inline-script"
        }
        "aost" | "abort-on-stack-trace" => "abort-on-stack-trace",
        "nostif" | "no-setTimeout-if" | "setTimeout-defuser" => "prevent-setTimeout",
        "nosiif" | "no-setInterval-if" | "setInterval-defuser" => "prevent-setInterval",
        "aeld" | "addEventListener-defuser" => "prevent-addEventListener",
        "nowoif" | "no-window-open-if" | "window.open-defuser" => "prevent-window-open",
        "no-fetch-if" => "prevent-fetch",
        "no-xhr-if" => "prevent-xhr",
        "ra" | "remove-attr" => "remove-attr",
        "rc" | "remove-class" => "remove-class",
        "rmnt" | "remove-node-text" => "remove-node-text",
        "noeval-if" => "prevent-eval-if",
        "noeval" | "noeval-silent" | "silent-noeval" => "noeval",
        "norafif" | "no-requestAnimationFrame-if" => "prevent-requestAnimationFrame",
        "refresh-defuser" => "prevent-refresh",
        "trusted-replace-argument" => "trusted-replace-argument",
        "trusted-suppress-native-method" => "trusted-suppress-native-method",
        "trusted-prune-inbound-object" => "trusted-prune-inbound-object",
        "trusted-replace-outbound-text" => "trusted-replace-outbound-text",
        "trusted-set-attr" => "trusted-set-attr",
        "trusted-create-element" => "trusted-create-element",
        "trusted-dispatch-event" => "trusted-dispatch-event",
        "trusted-replace-fetch-response" => "trusted-replace-fetch-response",
        "trusted-replace-xhr-response" => "trusted-replace-xhr-response",
        "json-prune-fetch-response" => "json-prune-fetch-response",
        "json-prune-xhr-response" => "json-prune-xhr-response",
        "xml-prune" => "xml-prune",
        "m3u-prune" => "m3u-prune",
        "spoof-css" => "spoof-css",
        "evaldata-prune" => "evaldata-prune",
        _ => {
            // Already an AdGuard name (or unsupported).
            if SUPPORTED_SCRIPTLETS.contains(&name) {
                name
            } else {
                n
            }
        }
    }
}

/// JavaScript stand-in for scriptlets named after an ad library.
fn surrogate_js(name: &str) -> Option<String> {
    if name.starts_with("noop") {
        return None;
    }
    let r = crate::redirects::resource(name)?;
    if !r.content_type.starts_with("application/javascript") {
        return None;
    }
    let code = String::from_utf8(r.body.to_vec()).ok()?;
    (!code.contains("</") && !code.is_empty()).then_some(code)
}

fn is_supported_scriptlet(name: &str) -> bool {
    SUPPORTED_SCRIPTLETS.contains(&name)
}

impl Index {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn popup_domains(&self) -> &HashSet<String> {
        &self.popup_domains
    }

    /// Feed a whole filter list. `trusted` lists (AdGuard's own filters and
    /// the user's own rules) may use trusted-* scriptlets and raw JS rules,
    /// as in AdGuard; third-party custom lists may not.
    pub fn add_text(&mut self, text: &str, category: u8, trusted: bool) {
        for line in text.lines() {
            self.add_rule(line, category, trusted);
        }
    }

    pub fn add_rule(&mut self, line: &str, category: u8, trusted: bool) {
        let l = line.trim();
        if l.is_empty() || l.starts_with('!') || l.starts_with("[Adblock") {
            return;
        }
        // `[$path=...]example.com##...` and other rule modifiers: skip.
        if l.starts_with("[$") {
            self.stats.skipped += 1;
            return;
        }
        if let Some(rest) = l.strip_prefix("@@") {
            self.add_network_exception(rest);
            return;
        }
        if l.starts_with("||") && !l.contains('#') {
            self.add_popup_rule(l);
            return;
        }
        let Some((domains, marker, body)) = split_cosmetic(l) else {
            return;
        };
        let body = body.trim();
        if body.is_empty() {
            return;
        }
        let (is_exception, kind) = match marker {
            "##" => (false, Kind::Hide),
            "#@#" => (true, Kind::Hide),
            "#?#" => (false, Kind::Ext),
            "#@?#" => (true, Kind::Ext),
            "#$#" => (false, Kind::Css),
            "#@$#" => (true, Kind::Css),
            "#$?#" => (false, Kind::Ext),
            "#@$?#" => (true, Kind::Ext),
            "#%#" => (false, Kind::Js),
            "#@%#" => (true, Kind::Js),
            _ => {
                self.stats.skipped += 1;
                return;
            }
        };

        // Classify the body.
        let (kind, body, scriptlet) = match kind {
            Kind::Js => match body.strip_prefix("//scriptlet(") {
                Some(args) => {
                    let Some(args) = args.strip_suffix(')') else {
                        self.stats.skipped += 1;
                        return;
                    };
                    let parsed = parse_scriptlet_args(args);
                    if parsed.is_empty() {
                        // `#@%#//scriptlet()` disables every scriptlet.
                        if is_exception {
                            self.add_exception(domains, "s:*".to_string());
                        }
                        return;
                    }
                    let name = scriptlet_alias(&parsed[0]).to_string();
                    if is_exception {
                        if parsed.len() == 1 {
                            self.add_exception(domains, format!("s:{name}"));
                        } else {
                            self.add_exception(domains, format!("s:{name}|{}", parsed[1..].join("|")));
                        }
                        return;
                    }
                    if !is_supported_scriptlet(&name) {
                        // Scriptlets that are stand-ins for an ad library
                        // (google-ima3, googletagservices-gpt, ...) run
                        // CleanNet's built-in stand-in code; these are
                        // CleanNet's own scripts, so any list may use them.
                        match surrogate_js(&name) {
                            Some(code) if !domains.trim().is_empty() => (Kind::Js, code, None),
                            _ => {
                                self.stats.skipped += 1;
                                return;
                            }
                        }
                    } else if name.starts_with("trusted-") && !trusted {
                        self.stats.skipped += 1;
                        return;
                    } else {
                        let args = parsed[1..].to_vec();
                        let key = format!("{name}|{}", args.join("|"));
                        (Kind::Scriptlet, key, Some((name, args)))
                    }
                }
                None => {
                    if is_exception {
                        self.add_exception(domains, format!("j:{body}"));
                        return;
                    }
                    // Raw JavaScript only from trusted lists, and never as a
                    // generic (all-sites) rule.
                    if !trusted || domains.trim().is_empty() || body.contains("</") {
                        self.stats.skipped += 1;
                        return;
                    }
                    (Kind::Js, body.to_string(), None)
                }
            },
            Kind::Hide | Kind::Ext => {
                let selector = normalize_selector(body);
                let is_style_rule = marker.contains('$');
                if !selector_is_safe(&selector, is_style_rule) {
                    self.stats.skipped += 1;
                    return;
                }
                let k = if is_style_rule || has_ext_pseudo(&selector) {
                    Kind::Ext
                } else {
                    Kind::Hide
                };
                if is_style_rule && !css_block_is_safe(&selector) {
                    self.stats.skipped += 1;
                    return;
                }
                (k, selector, None)
            }
            Kind::Css => {
                if !css_block_is_safe(body) {
                    self.stats.skipped += 1;
                    return;
                }
                // `sel { remove: true }` is handled by the runtime.
                if body.replace(' ', "").contains("{remove:true}") || has_ext_pseudo(body) {
                    (Kind::Ext, normalize_selector(body), None)
                } else {
                    (Kind::Css, body.to_string(), None)
                }
            }
            Kind::Scriptlet => unreachable!(),
        };

        if is_exception {
            self.add_exception(domains, format!("{}:{body}", kind.tag()));
            // An exception for a hiding rule also covers the same selector
            // written as an extended rule, and vice versa.
            if matches!(kind, Kind::Hide | Kind::Ext) {
                let other = if kind == Kind::Hide { Kind::Ext } else { Kind::Hide };
                self.add_exception(domains, format!("{}:{body}", other.tag()));
            }
            return;
        }

        let (include, exclude) = split_domains(domains);
        let dedupe = (kind.tag(), body.clone(), domains.to_string());
        if !self.seen.insert(dedupe) {
            return;
        }
        let rule = Rule {
            kind,
            body,
            scriptlet,
            exclude,
            category,
        };
        match kind {
            Kind::Hide => self.stats.hide += 1,
            Kind::Css => self.stats.css += 1,
            Kind::Ext => self.stats.extended += 1,
            Kind::Scriptlet => self.stats.scriptlets += 1,
            Kind::Js => self.stats.js += 1,
        }
        let id = self.rules.len();
        self.rules.push(rule);
        if include.is_empty() {
            if kind == Kind::Hide {
                self.generic.push(id);
            } else {
                self.generic_other.push(id);
            }
            return;
        }
        for d in include {
            if let Some(stem) = d.strip_suffix(".*") {
                self.wildcard.entry(stem.to_string()).or_default().push(id);
            } else {
                self.specific.entry(d).or_default().push(id);
            }
        }
    }

    fn add_exception(&mut self, domains: &str, key: String) {
        self.stats.exceptions += 1;
        let (include, _exclude) = split_domains(domains);
        if include.is_empty() {
            self.global_exceptions.insert(key);
            return;
        }
        for d in include {
            self.exceptions.entry(d).or_default().insert(key.clone());
        }
    }

    /// `@@||example.com^$elemhide,jsinject,...`: page-level switches.
    fn add_network_exception(&mut self, rest: &str) {
        let Some((pattern, mods)) = rest.split_once('$') else {
            return;
        };
        let mut flags = 0u8;
        let mut domain_scope: Vec<String> = Vec::new();
        for m in mods.split(',') {
            let m = m.trim().to_ascii_lowercase();
            match m.as_str() {
                "elemhide" | "ehide" => flags |= FLAG_ELEMHIDE,
                "generichide" | "ghide" => flags |= FLAG_GENERICHIDE,
                "specifichide" | "shide" => flags |= FLAG_SPECIFICHIDE,
                "jsinject" => flags |= FLAG_JSINJECT,
                "content" => flags |= FLAG_CONTENT,
                "document" | "doc" => flags |= FLAG_DOCUMENT | FLAG_ELEMHIDE | FLAG_JSINJECT | FLAG_CONTENT,
                "important" | "~third-party" | "third-party" | "match-case" => {}
                _ => {
                    if let Some(list) = m.strip_prefix("domain=") {
                        domain_scope = list
                            .split('|')
                            .filter(|d| !d.starts_with('~'))
                            .map(|d| d.to_string())
                            .collect();
                    }
                }
            }
        }
        if flags == 0 {
            return;
        }
        let mut targets: Vec<String> = Vec::new();
        if let Some(d) = pattern_domain(pattern) {
            targets.push(d);
        }
        // `@@$generichide,domain=a.com|b.com` style rules.
        if pattern.is_empty() || pattern == "*" {
            targets.extend(domain_scope);
        }
        for d in targets {
            *self.flags.entry(d).or_insert(0) |= flags;
        }
    }

    fn add_popup_rule(&mut self, l: &str) {
        let Some((pattern, mods)) = l.split_once('$') else {
            return;
        };
        let mods: Vec<String> = mods.split(',').map(|m| m.trim().to_ascii_lowercase()).collect();
        if !mods.iter().any(|m| m == "popup") {
            return;
        }
        // Only plain popup targets, not ones scoped to particular sites.
        if mods.iter().any(|m| m.contains('=')) {
            return;
        }
        if let Some(d) = pattern_domain(pattern) {
            self.stats.popup += 1;
            self.popup_domains.insert(d);
        }
    }

    pub fn flags_for(&self, host: &str) -> u8 {
        let mut out = 0u8;
        for suffix in host_suffixes(host) {
            if let Some(f) = self.flags.get(suffix) {
                out |= f;
            }
        }
        out
    }

    fn exceptions_for<'a>(&'a self, host: &str) -> Vec<&'a HashSet<String>> {
        let mut out = Vec::new();
        for suffix in host_suffixes(host) {
            if let Some(set) = self.exceptions.get(suffix) {
                out.push(set);
            }
        }
        for stem in wildcard_stems(host) {
            if let Some(set) = self.exceptions.get(&format!("{stem}.*")) {
                out.push(set);
            }
        }
        out
    }

    fn excluded(rule: &Rule, host: &str) -> bool {
        rule.exclude.iter().any(|d| {
            if let Some(stem) = d.strip_suffix(".*") {
                wildcard_stems(host).any(|s| s == stem)
            } else {
                host == d || host.ends_with(&format!(".{d}"))
            }
        })
    }

    /// Matching rule ids for a host: specific first, generic last.
    fn matching(&self, host: &str) -> (Vec<usize>, Vec<usize>) {
        let mut specific = Vec::new();
        for suffix in host_suffixes(host) {
            if let Some(ids) = self.specific.get(suffix) {
                specific.extend(ids.iter().copied());
            }
        }
        for stem in wildcard_stems(host) {
            if let Some(ids) = self.wildcard.get(stem) {
                specific.extend(ids.iter().copied());
            }
        }
        let mut generic: Vec<usize> = self.generic_other.clone();
        generic.extend(self.generic.iter().copied());
        (specific, generic)
    }
}

/// Combine the filter index with the user's own rules for one host.
/// `enabled(category)` reports whether the module owning a filter is on.
pub fn payload_for(indexes: &[&Index], host: &str, enabled: &dyn Fn(u8) -> bool) -> Payload {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let mut flags = 0u8;
    for idx in indexes {
        flags |= idx.flags_for(&host);
    }
    if flags & (FLAG_DOCUMENT | FLAG_CONTENT) != 0 {
        return Payload {
            disabled: true,
            ..Payload::default()
        };
    }
    let mut excepted: HashSet<&str> = HashSet::new();
    for idx in indexes {
        for key in &idx.global_exceptions {
            excepted.insert(key.as_str());
        }
        for set in idx.exceptions_for(&host) {
            for key in set {
                excepted.insert(key.as_str());
            }
        }
    }
    // Generic rules that any site excludes or excepts are "conditional": they
    // go inline per host. The rest are identical everywhere and are shared.
    let mut site_excepted: HashSet<&str> = HashSet::new();
    for idx in indexes {
        for set in idx.exceptions.values() {
            for key in set {
                site_excepted.insert(key.as_str());
            }
        }
    }
    let all_scriptlets_off = excepted.contains("s:*");
    let generic_hidden = flags & (FLAG_GENERICHIDE | FLAG_ELEMHIDE) != 0;
    let hide_off = flags & FLAG_ELEMHIDE != 0;
    let specific_hide_off = flags & FLAG_SPECIFICHIDE != 0;
    let js_off = flags & FLAG_JSINJECT != 0;

    let mut specific_css = String::new();
    let mut generic_css = String::new();
    let mut extended = Vec::new();
    let mut scriptlets = Vec::new();
    let mut js = Vec::new();
    // Specific and generic rules are de-duplicated separately, so the generic
    // stylesheet stays identical across sites and can be shared/cached.
    let mut emitted: HashSet<(bool, char, &str)> = HashSet::new();

    for idx in indexes {
        let (specific, generic) = idx.matching(&host);
        let groups = [(specific, true), (generic, false)];
        for (ids, is_specific) in groups.iter() {
            for &id in ids {
                let rule = &idx.rules[id];
                if !enabled(rule.category) || Index::excluded(rule, &host) {
                    continue;
                }
                let key = format!("{}:{}", rule.kind.tag(), rule.body);
                if excepted.contains(key.as_str()) {
                    continue;
                }
                if !emitted.insert((*is_specific, rule.kind.tag(), rule.body.as_str())) {
                    continue;
                }
                match rule.kind {
                    Kind::Hide => {
                        if hide_off || (*is_specific && specific_hide_off) || (!*is_specific && generic_hidden) {
                            continue;
                        }
                        let conditional = !*is_specific
                            && (!rule.exclude.is_empty() || site_excepted.contains(key.as_str()));
                        let target = if *is_specific || conditional { &mut specific_css } else { &mut generic_css };
                        target.push_str(&rule.body);
                        target.push_str("{display:none!important}\n");
                    }
                    Kind::Css => {
                        if hide_off || (!*is_specific && generic_hidden) {
                            continue;
                        }
                        specific_css.push_str(&rule.body);
                        specific_css.push('\n');
                    }
                    Kind::Ext => {
                        if hide_off || (!*is_specific && generic_hidden) {
                            continue;
                        }
                        extended.push(rule.body.clone());
                    }
                    Kind::Scriptlet => {
                        if js_off || all_scriptlets_off {
                            continue;
                        }
                        let Some((name, args)) = &rule.scriptlet else { continue };
                        if excepted.contains(format!("s:{name}").as_str()) {
                            continue;
                        }
                        let full = format!("s:{name}|{}", args.join("|"));
                        if excepted.contains(full.as_str()) {
                            continue;
                        }
                        scriptlets.push((name.clone(), args.clone()));
                    }
                    Kind::Js => {
                        if js_off {
                            continue;
                        }
                        js.push(rule.body.clone());
                    }
                }
            }
        }
    }
    Payload {
        specific_css,
        generic_css,
        generic_hidden,
        extended,
        scriptlets,
        js,
        disabled: false,
    }
}

/// Split `domains##body` at the first cosmetic marker.
fn split_cosmetic(l: &str) -> Option<(&str, &'static str, &str)> {
    const MARKERS: &[&str] = &[
        "#@$?#", "#@%#", "#@$#", "#@?#", "#@#", "#$?#", "#%#", "#$#", "#?#", "##",
    ];
    let pos = l.find('#')?;
    // Find the first position where any marker starts.
    let bytes = l.as_bytes();
    let mut i = pos;
    while i < bytes.len() {
        if bytes[i] == b'#' {
            for m in MARKERS {
                if l[i..].starts_with(m) {
                    let domains = &l[..i];
                    // Network rules can contain '#' in a URL; a cosmetic rule's
                    // domain part never contains these characters.
                    if domains.contains(['/', '$', '|', '^', '=', '?']) {
                        return None;
                    }
                    return Some((domains, m, &l[i + m.len()..]));
                }
            }
        }
        i += 1;
    }
    None
}

#[cfg(test)]
impl Payload {
    pub fn css(&self) -> String {
        let mut css = self.specific_css.clone();
        css.push_str(&self.generic_css);
        css
    }
}

/// The generic stylesheet shared by every host (no per-site exceptions).
pub fn shared_generic_css(indexes: &[&Index], enabled: &dyn Fn(u8) -> bool) -> String {
    payload_for(indexes, "", enabled).generic_css
}

fn split_domains(domains: &str) -> (Vec<String>, Vec<String>) {
    let mut include = Vec::new();
    let mut exclude = Vec::new();
    for d in domains.split(',') {
        let d = d.trim().to_ascii_lowercase();
        if d.is_empty() {
            continue;
        }
        if let Some(rest) = d.strip_prefix('~') {
            exclude.push(rest.to_string());
        } else {
            include.push(d);
        }
    }
    (include, exclude)
}

/// `||example.com^` -> example.com
fn pattern_domain(pattern: &str) -> Option<String> {
    let p = pattern.trim();
    let p = p.strip_prefix("||").or_else(|| {
        p.strip_prefix("|https://")
            .or_else(|| p.strip_prefix("|http://"))
    })?;
    let host = p.trim_end_matches('^').trim_end_matches('/').trim_end_matches('|');
    if host.is_empty()
        || host.contains(['/', '*', '^', '?', '|', ' ', ':'])
        || !host.contains('.')
    {
        return None;
    }
    Some(host.to_ascii_lowercase())
}

fn host_suffixes(host: &str) -> impl Iterator<Item = &str> {
    let mut next = Some(host);
    std::iter::from_fn(move || {
        let current = next?;
        next = current.split_once('.').map(|(_, rest)| rest).filter(|r| !r.is_empty());
        Some(current)
    })
}

/// For `www.example.co` yields "www.example", "example": every suffix with its
/// last label (the TLD) removed, matching AdGuard's `example.*` domains.
fn wildcard_stems(host: &str) -> impl Iterator<Item = &str> {
    host_suffixes(host).filter_map(|s| s.rsplit_once('.').map(|(stem, _)| stem))
}

fn has_ext_pseudo(selector: &str) -> bool {
    let lower = selector.to_ascii_lowercase();
    EXT_PSEUDOS.iter().any(|p| lower.contains(p))
}

/// `:-abp-has(` is the old spelling of the native `:has(`.
fn normalize_selector(s: &str) -> String {
    s.trim().replace(":-abp-has(", ":has(")
}

/// A hiding selector must not be able to break out of the generated
/// `<style>` or rule block.
fn selector_is_safe(s: &str, allow_block: bool) -> bool {
    !s.is_empty()
        && s.len() < 4096
        && !s.contains("</")
        && !s.contains("<!--")
        && !s.contains(['\n', '\r'])
        && (allow_block || !s.contains(['{', '}']))
}

/// `selector { declarations }` with exactly one block and no remote loads.
fn css_block_is_safe(s: &str) -> bool {
    if s.contains("</") || s.contains("<!--") || s.contains('\n') || s.len() > 4096 {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    if lower.contains("url(") || lower.contains("@import") || lower.contains("expression(") {
        return false;
    }
    let opens = s.matches('{').count();
    let closes = s.matches('}').count();
    if opens == 0 && closes == 0 {
        return true; // plain selector (e.g. #$?# with :remove())
    }
    opens == 1 && closes == 1 && s.trim_end().ends_with('}')
}

/// Parse `'name', 'arg', "arg2"` into strings.
fn parse_scriptlet_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && (chars[i] == ',' || chars[i].is_whitespace()) {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let quote = chars[i];
        if quote == '\'' || quote == '"' {
            i += 1;
            let mut cur = String::new();
            while i < chars.len() && chars[i] != quote {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    // Keep escapes of the quote char unescaped; keep others
                    // as written (regex arguments rely on them).
                    if chars[i + 1] == quote {
                        cur.push(quote);
                        i += 2;
                        continue;
                    }
                    cur.push(chars[i]);
                    cur.push(chars[i + 1]);
                    i += 2;
                    continue;
                }
                cur.push(chars[i]);
                i += 1;
            }
            i += 1; // closing quote
            out.push(cur);
        } else {
            let mut cur = String::new();
            while i < chars.len() && chars[i] != ',' {
                cur.push(chars[i]);
                i += 1;
            }
            out.push(cur.trim().to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(_: u8) -> bool {
        true
    }

    #[test]
    fn hiding_rules_apply_per_domain_with_exceptions() {
        let mut idx = Index::new();
        idx.add_text(
            "##.ad-banner\nexample.com##.promo\n~news.example.com##.sidebar-ad\nexample.com#@#.ad-banner\nfoo.*##.wild",
            1,
            true,
        );
        let p = payload_for(&[&idx], "www.example.com", &all);
        assert!(p.css().contains(".promo{display:none!important}"));
        assert!(!p.css().contains(".ad-banner"), "exception removes generic rule");
        assert!(p.css().contains(".sidebar-ad"));
        let p = payload_for(&[&idx], "news.example.com", &all);
        assert!(!p.css().contains(".sidebar-ad"), "negated domain");
        let p = payload_for(&[&idx], "other.org", &all);
        assert!(p.css().contains(".ad-banner"));
        assert!(!p.css().contains(".promo"));
        let p = payload_for(&[&idx], "foo.de", &all);
        assert!(p.css().contains(".wild"), "wildcard TLD rule");
    }

    #[test]
    fn scriptlets_are_parsed_and_untrusted_ones_dropped() {
        let mut idx = Index::new();
        idx.add_text(
            "example.com#%#//scriptlet('set-constant', 'ads.enabled', 'false')\nexample.com#%#//scriptlet(\"trusted-set-cookie\", \"a\", \"b\")\nexample.com#%#//scriptlet('ubo-nostif.js', 'adblock')\nexample.com#%#//scriptlet('unknown-thing')",
            1,
            false,
        );
        let p = payload_for(&[&idx], "example.com", &all);
        assert_eq!(p.scriptlets.len(), 2);
        assert_eq!(p.scriptlets[0].0, "set-constant");
        assert_eq!(p.scriptlets[0].1, vec!["ads.enabled".to_string(), "false".to_string()]);
        assert_eq!(p.scriptlets[1].0, "prevent-setTimeout");
    }

    #[test]
    fn scriptlet_exceptions_and_jsinject_disable_scripts() {
        let mut idx = Index::new();
        idx.add_text(
            "example.com,test.org#%#//scriptlet('set-constant', 'a', '1')\ntest.org#@%#//scriptlet('set-constant')\n@@||example.com^$jsinject",
            1,
            true,
        );
        assert!(payload_for(&[&idx], "example.com", &all).scriptlets.is_empty());
        assert!(payload_for(&[&idx], "test.org", &all).scriptlets.is_empty());
    }

    #[test]
    fn extended_and_css_rules_are_classified() {
        let mut idx = Index::new();
        idx.add_text(
            "example.com#?#div:contains(Sponsored)\nexample.com#?#div:-abp-has(> .ad)\nexample.com#$#body { overflow: auto !important; }\nexample.com#$#.x { background: url(http://evil) }\nexample.com##.a</style><script>",
            1,
            true,
        );
        let p = payload_for(&[&idx], "example.com", &all);
        assert_eq!(p.extended, vec!["div:contains(Sponsored)".to_string()]);
        assert!(p.css().contains("div:has(> .ad){display:none!important}"));
        assert!(p.css().contains("body { overflow: auto !important; }"));
        assert!(!p.css().contains("evil"));
        assert!(!p.css().contains("</style>"));
    }

    #[test]
    fn document_flags_disable_injection() {
        let mut idx = Index::new();
        idx.add_text("##.ad\n@@||bank.example^$document\n@@||shop.example^$generichide\nshop.example##.x", 1, true);
        assert!(payload_for(&[&idx], "www.bank.example", &all).disabled);
        let p = payload_for(&[&idx], "shop.example", &all);
        assert!(p.generic_hidden);
        assert!(!p.css().contains(".ad{"));
        assert!(p.css().contains(".x{"));
    }

    #[test]
    fn popup_targets_are_collected() {
        let mut idx = Index::new();
        idx.add_text("||popads.example^$popup\n||scoped.example^$popup,domain=a.com\n||ads.example^$third-party", 1, true);
        assert!(idx.popup_domains().contains("popads.example"));
        assert!(!idx.popup_domains().contains("scoped.example"));
        assert!(!idx.popup_domains().contains("ads.example"));
    }

    #[test]
    fn modules_gate_rules_by_category() {
        let mut idx = Index::new();
        idx.add_text("##.cookie-banner", 3, true);
        let p = payload_for(&[&idx], "example.com", &|c| c != 3);
        assert!(p.css().is_empty());
    }

    #[test]
    fn network_rules_with_hash_are_not_cosmetic() {
        assert!(split_cosmetic("||example.com/page#anchor$script").is_none());
        assert!(split_cosmetic("example.com##.ad").is_some());
    }
}
