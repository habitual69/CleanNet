//! Saved settings: the same JSON document the web UI writes (`saveState` in
//! ui/app.js), read from and written to `settings.json` in the data folder.
//! Unknown fields are kept (`extra`) so the two front ends never drop each
//! other's data.

use crate::data::{self, FILTER_GROUPS, LANGUAGE_DEFAULTS_VERSION, MODULES};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

type Extra = Map<String, Value>;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModuleState {
    pub id: String,
    #[serde(default)]
    pub on: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub launch: bool,
    pub theme: String,
    pub accent: String,
    #[serde(flatten)]
    pub extra: Extra,
}
impl Default for AppSettings {
    fn default() -> Self {
        Self { launch: false, theme: "System".into(), accent: crate::theme::DEFAULT_ACCENT.into(), extra: Extra::new() }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CustomTracking {
    pub block_trackers: bool,
    pub strip: bool,
    pub dnt: bool,
    pub block_etag: bool,
    pub block_auth: bool,
    pub hide_referer: bool,
    pub referer: String,
    pub hide_user_agent: bool,
    pub user_agent: String,
    pub mask_ip: bool,
    pub ip: String,
    pub remove_client_data: bool,
    #[serde(flatten)]
    pub extra: Extra,
}
impl Default for CustomTracking {
    fn default() -> Self {
        Self {
            block_trackers: true,
            strip: true,
            dnt: true,
            block_etag: false,
            block_auth: false,
            hide_referer: false,
            referer: "Default".into(),
            hide_user_agent: false,
            user_agent: "Default".into(),
            mask_ip: false,
            ip: String::new(),
            remove_client_data: true,
            extra: Extra::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Parental {
    pub block_adult: bool,
    /// While Parental control is on, resolve names through Cloudflare for
    /// Families (blocks adult and malware sites by category).
    pub family_dns: bool,
    pub block_gambling: bool,
    pub safe_search: bool,
    pub block_exe: bool,
    pub password_protected: bool,
    pub password_salt: String,
    pub password_hash: String,
    pub allowlist_enabled: bool,
    pub blocklist_enabled: bool,
    pub allowlist: Vec<String>,
    pub blocklist: Vec<String>,
    pub user_selected: bool,
    /// Blocked services (catalog::SERVICES ids).
    pub services: Vec<ParentalItem>,
    /// Blocked categories (catalog::CATEGORIES ids).
    pub categories: Vec<ParentalItem>,
    /// Recreation time, Monday first (7 entries).
    pub recreation: Vec<RecreationDay>,
    pub youtube_restricted: bool,
    pub block_bypass: bool,
    #[serde(flatten)]
    pub extra: Extra,
}

/// A blocked service or category; `recreation` lets it through during
/// recreation time.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ParentalItem {
    pub id: String,
    pub recreation: bool,
}

/// One weekday's recreation window, minutes from midnight.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RecreationDay {
    pub on: bool,
    pub start: u16,
    pub end: u16,
}

impl Default for RecreationDay {
    fn default() -> Self {
        RecreationDay { on: false, start: 18 * 60, end: 20 * 60 }
    }
}

impl Default for Parental {
    fn default() -> Self {
        Self {
            block_adult: false,
            family_dns: true,
            block_gambling: false,
            safe_search: false,
            block_exe: false,
            password_protected: false,
            password_salt: String::new(),
            password_hash: String::new(),
            allowlist_enabled: false,
            blocklist_enabled: false,
            allowlist: Vec::new(),
            blocklist: Vec::new(),
            user_selected: true,
            services: Vec::new(),
            categories: Vec::new(),
            recreation: vec![RecreationDay::default(); 7],
            youtube_restricted: false,
            block_bypass: false,
            extra: Extra::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Adblocking {
    pub basic: bool,
    pub popups: bool,
    pub assistant: bool,
    pub search_ads: bool,
    pub windows_ads: bool,
    pub language: bool,
    pub auto_language: bool,
    #[serde(flatten)]
    pub extra: Extra,
}
impl Default for Adblocking {
    fn default() -> Self {
        Self {
            basic: true,
            popups: true,
            assistant: true,
            search_ads: true,
            windows_ads: false,
            language: true,
            auto_language: true,
            extra: Extra::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomServer {
    pub name: String,
    pub address: String,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Dns {
    pub server: String,
    pub filters: bool,
    pub user_rules_enabled: bool,
    pub custom_servers: Vec<CustomServer>,
    pub filter_version: String,
    pub filter_rules: u64,
    pub protocol: String,
    #[serde(flatten)]
    pub extra: Extra,
}
impl Default for Dns {
    fn default() -> Self {
        Self {
            server: "AdGuard DNS".into(),
            filters: true,
            user_rules_enabled: true,
            custom_servers: Vec::new(),
            filter_version: "1.0.89.29".into(),
            filter_rules: 202102,
            protocol: "DNS-over-HTTPS".into(),
            extra: Extra::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ExtItem {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub version: String,
    pub updated: String,
    pub on: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Extensions {
    pub enabled: bool,
    pub auto_detect: bool,
    pub items: Vec<ExtItem>,
    #[serde(flatten)]
    pub extra: Extra,
}
impl Default for Extensions {
    fn default() -> Self {
        let item = |id: &str, name: &str, kind: &str, version: &str, updated: &str, on: bool| ExtItem {
            id: id.into(),
            name: name.into(),
            kind: kind.into(),
            version: version.into(),
            updated: updated.into(),
            on,
            ..Default::default()
        };
        Self {
            enabled: true,
            auto_detect: true,
            items: vec![
                item("assistant", "AdGuard Assistant", "Third-party userscript", "4.4.18", "December 4th, 2026 at 23:35", false),
                item("extra", "AdGuard Extra", "Third-party userscript", "1.1.41", "November 27th, 2026 at 23:12", true),
                item("popup", "AdGuard Popup Blocker", "Third-party userscript", "2.5.117", "November 27th, 2026 at 23:08", true),
                item("reputation", "Reputation check (deprecated)", "Userscript", "1.1.40", "December 6th, 2026 at 09:42", false),
            ],
            extra: Extra::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Advanced {
    pub block_java: bool,
    pub block_flash: bool,
    pub capture_har: bool,
    pub bootstrap: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Network {
    pub use_system_proxy: bool,
    pub port: u16,
    pub https_filtering: bool,
    pub https_decrypt: bool,
    pub allowlist: Vec<String>,
    pub allowlist_enabled: bool,
}
impl Default for Network {
    fn default() -> Self {
        Self {
            use_system_proxy: true,
            port: 49037,
            https_filtering: true,
            https_decrypt: true,
            allowlist: Vec::new(),
            allowlist_enabled: true,
        }
    }
}

/// One filter list. Built-in lists are saved as `{id, on}` only and take the
/// rest from `FILTER_GROUPS`; custom and catalogue lists carry everything.
#[derive(Clone, Debug, Default)]
pub struct Filter {
    pub id: String,
    pub db_id: Option<i64>,
    pub name: String,
    pub version: String,
    pub updated: String,
    pub rules: u64,
    pub tags: Vec<String>,
    pub on: bool,
    pub custom: bool,
    pub url: String,
    pub file_id: String,
    pub rules_text: String,
    pub cat: u8,
    pub home: String,
    pub expires: u64,
    /// Being downloaded right now (not saved).
    pub loading: bool,
}

#[derive(Clone, Debug)]
pub struct Group {
    pub id: String,
    pub title: String,
    pub open: bool,
    pub filters: Vec<Filter>,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub protection: bool,
    pub modules: Vec<ModuleState>,
    pub settings: AppSettings,
    pub user_rules: Vec<String>,
    pub selected_filter: String,
    pub tracking_level: String,
    pub custom_tracking: CustomTracking,
    pub adblocking: Adblocking,
    pub parental: Parental,
    pub dns: Dns,
    pub dns_rules: Vec<String>,
    pub extensions: Extensions,
    pub advanced: Advanced,
    pub network: Network,
    pub filters: Vec<Group>,
    pub language_defaults: i64,
    pub sidebar_hidden: bool,
    /// Top-level fields this front end does not use, kept as they were.
    pub extra: Extra,
}

fn builtin_groups() -> Vec<Group> {
    FILTER_GROUPS
        .iter()
        .map(|g| Group {
            id: g.id.into(),
            title: g.title.into(),
            open: true,
            filters: g
                .filters
                .iter()
                .map(|f| Filter {
                    id: f.id.into(),
                    db_id: Some(f.db_id),
                    name: f.name.into(),
                    version: f.version.into(),
                    updated: f.updated.into(),
                    rules: f.rules,
                    tags: f.tags.iter().map(|t| t.to_string()).collect(),
                    on: f.on,
                    ..Default::default()
                })
                .collect(),
        })
        .collect()
}

/// The user's languages (Windows locale), as `navigator.languages` gives them
/// to the web UI.
/// Screenshot mode pins the language (the web preview runs as en-US), so
/// demo content doesn't follow this machine's locale.
pub static FIXED_LANGUAGE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn user_languages() -> Vec<String> {
    if let Some(l) = FIXED_LANGUAGE.get() {
        return vec![l.clone()];
    }
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetUserDefaultLocaleName(name: *mut u16, len: i32) -> i32;
        }
        let mut buf = [0u16; 85];
        let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        if n > 1 {
            return vec![String::from_utf16_lossy(&buf[..(n - 1) as usize])];
        }
    }
    vec!["en-US".into()]
}

/// Language lists for the system language (`languageDefaultFilters`).
fn apply_language_defaults(groups: &mut [Group]) {
    let Some(group) = groups.iter_mut().find(|g| g.id == "language") else { return };
    let mut wanted: Vec<(i64, String)> = Vec::new();
    for tag in user_languages() {
        let lower = tag.to_ascii_lowercase();
        let mut parts = lower.split(['-', '_']);
        let lang = parts.next().unwrap_or("");
        let region = parts.next().unwrap_or("");
        if let Some((_, id, name)) = data::LANGUAGE_FILTERS.iter().find(|(c, _, _)| *c == lang) {
            if !wanted.iter().any(|(w, _)| w == id) {
                wanted.push((*id, name.to_string()));
            }
        }
        if region == "in" && !wanted.iter().any(|(w, _)| *w == 253) {
            wanted.push((253, "IndianList".into()));
        }
    }
    for f in group.filters.iter_mut() {
        f.on = f.db_id.is_some_and(|d| wanted.iter().any(|(w, _)| *w == d));
    }
    for (id, name) in wanted {
        if !group.filters.iter().any(|f| f.db_id == Some(id)) {
            group.filters.push(Filter {
                id: format!("catalog-{id}"),
                db_id: Some(id),
                name,
                tags: vec!["#recommended".into()],
                on: true,
                ..Default::default()
            });
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        let mut filters = builtin_groups();
        apply_language_defaults(&mut filters);
        Settings {
            protection: false,
            modules: MODULES.iter().map(|m| ModuleState { id: m.id.into(), on: if m.link { false } else { m.on } }).collect(),
            settings: AppSettings::default(),
            user_rules: Vec::new(),
            selected_filter: "user".into(),
            tracking_level: "Standard".into(),
            custom_tracking: CustomTracking::default(),
            adblocking: Adblocking::default(),
            parental: Parental::default(),
            dns: Dns::default(),
            dns_rules: Vec::new(),
            extensions: Extensions::default(),
            advanced: Advanced::default(),
            network: Network::default(),
            filters,
            language_defaults: LANGUAGE_DEFAULTS_VERSION,
            sidebar_hidden: false,
            extra: Extra::new(),
        }
    }
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}
fn u(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(|x| x.as_u64().or_else(|| x.as_f64().map(|f| f.max(0.0) as u64))).unwrap_or(0)
}
fn take<T: for<'de> Deserialize<'de> + Default>(v: Option<&Value>) -> T {
    v.and_then(|x| serde_json::from_value(x.clone()).ok()).unwrap_or_default()
}

fn filter_from_json(x: &Value) -> Filter {
    Filter {
        id: s(x, "id"),
        db_id: x.get("dbId").and_then(Value::as_i64),
        name: s(x, "name"),
        version: s(x, "version"),
        updated: s(x, "updated"),
        rules: u(x, "rules"),
        tags: x
            .get("tags")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|t| t.as_str().map(String::from)).collect())
            .unwrap_or_default(),
        on: x.get("on").and_then(Value::as_bool) != Some(false),
        custom: x.get("custom").and_then(Value::as_bool) == Some(true),
        url: s(x, "url"),
        file_id: s(x, "fileId"),
        rules_text: s(x, "rulesText"),
        cat: u(x, "cat").clamp(1, 3) as u8,
        home: s(x, "home"),
        expires: u(x, "expires"),
        loading: false,
    }
}

impl Settings {
    /// `loadState()`: start from the defaults and merge what was saved.
    pub fn from_json(text: &str) -> Settings {
        let mut base = Settings::default();
        let Ok(saved) = serde_json::from_str::<Value>(text) else { return base };
        let Some(obj) = saved.as_object() else { return base };
        base.protection = saved.get("protection").and_then(Value::as_bool) == Some(true);
        if let Some(mods) = saved.get("modules").and_then(Value::as_array) {
            for m in base.modules.iter_mut() {
                if let Some(found) = mods.iter().find(|x| x.get("id").and_then(Value::as_str) == Some(m.id.as_str())) {
                    m.on = found.get("on").and_then(Value::as_bool).unwrap_or(false);
                }
            }
        }
        if let Some(v) = saved.get("settings") {
            base.settings = take(Some(v));
            for k in ["silent", "telemetry", "language", "channel", "interval"] {
                base.settings.extra.remove(k);
            }
        }
        base.user_rules = take(saved.get("userRules"));
        if let Some(v) = saved.get("selectedFilter").and_then(Value::as_str) {
            if !v.is_empty() {
                base.selected_filter = v.into();
            }
        }
        if let Some(v) = saved.get("trackingLevel").and_then(Value::as_str) {
            if !v.is_empty() {
                base.tracking_level = v.into();
            }
        }
        if saved.get("customTracking").is_some() {
            base.custom_tracking = take(saved.get("customTracking"));
            for k in [
                "hideSearch", "thirdPartyCookies", "thirdPartyLifetime", "firstPartyCookies", "firstPartyLifetime", "webrtc",
                "pushApi", "locationApi", "winTelemetry", "winRecall", "advertisingId", "defenderReport", "wapPush", "protectDpi",
            ] {
                base.custom_tracking.extra.remove(k);
            }
        }
        if saved.get("adblocking").is_some() {
            base.adblocking = take(saved.get("adblocking"));
        }
        if saved.get("parental").is_some() {
            base.parental = take(saved.get("parental"));
            if base.parental.password_hash.is_empty()
                && base.parental.extra.get("password").and_then(Value::as_str).unwrap_or("").is_empty()
            {
                base.parental.password_protected = false;
            }
        }
        if saved.get("dns").is_some() {
            base.dns = take(saved.get("dns"));
        }
        base.dns_rules = take(saved.get("dnsRules"));
        if saved.get("extensions").is_some() {
            base.extensions = take(saved.get("extensions"));
        }
        if saved.get("advanced").is_some() {
            base.advanced = take(saved.get("advanced"));
        }
        if let Some(n) = saved.get("network") {
            base.network = take(Some(n));
            if n.get("httpsDecrypt").and_then(Value::as_bool).is_none() {
                base.network.https_decrypt = true;
            }
            if base.network.port == 0 {
                base.network.port = 49037;
            }
        }
        if let Some(saved_groups) = saved.get("filters").and_then(Value::as_array) {
            for g in base.filters.iter_mut() {
                let Some(old) = saved_groups.iter().find(|x| x.get("id").and_then(Value::as_str) == Some(g.id.as_str())) else {
                    continue;
                };
                let old_filters: Vec<Value> = old.get("filters").and_then(Value::as_array).cloned().unwrap_or_default();
                for f in g.filters.iter_mut() {
                    if let Some(of) = old_filters.iter().find(|x| x.get("id").and_then(Value::as_str) == Some(f.id.as_str())) {
                        f.on = of.get("on").and_then(Value::as_bool).unwrap_or(false);
                    }
                }
                let mut extras: Vec<Filter> = Vec::new();
                if g.id == "custom" {
                    for x in &old_filters {
                        let custom = x.get("custom").and_then(Value::as_bool) == Some(true);
                        let id = s(x, "id");
                        if custom && !g.filters.iter().any(|b| b.id == id) {
                            let mut f = filter_from_json(x);
                            f.tags = vec!["#custom".into()];
                            extras.push(f);
                        }
                    }
                }
                for x in &old_filters {
                    let id = s(x, "id");
                    if id.starts_with("catalog-")
                        && x.get("dbId").and_then(Value::as_i64).is_some()
                        && !g.filters.iter().any(|b| b.id == id)
                        && !extras.iter().any(|e| e.id == id)
                    {
                        let mut f = filter_from_json(x);
                        if f.tags.is_empty() {
                            f.tags = vec!["#recommended".into()];
                        }
                        extras.push(f);
                    }
                }
                g.open = old.get("open").and_then(Value::as_bool) != Some(false);
                g.filters.extend(extras);
            }
        }
        let lang_version = saved.get("languageDefaults").and_then(Value::as_i64).unwrap_or(0);
        if lang_version != LANGUAGE_DEFAULTS_VERSION {
            let old_default = base.filters.iter().find(|g| g.id == "language").is_some_and(|g| {
                [6, 9, 253].iter().all(|id| g.filters.iter().any(|f| f.db_id == Some(*id) && f.on))
            });
            if saved.get("filters").is_none() || old_default {
                apply_language_defaults(&mut base.filters);
            }
        }
        base.language_defaults = LANGUAGE_DEFAULTS_VERSION;
        base.sidebar_hidden = saved.get("sidebarHidden").and_then(Value::as_bool) == Some(true);
        let known = [
            "protection", "modules", "settings", "userRules", "selectedFilter", "trackingLevel", "customTracking", "adblocking",
            "parental", "dns", "dnsRules", "extensions", "advanced", "network", "filters", "languageDefaults", "sidebarHidden",
        ];
        base.extra = obj.iter().filter(|(k, _)| !known.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
        base
    }

    /// `saveState()`'s document.
    pub fn to_json(&self) -> String {
        let filters: Vec<Value> = self
            .filters
            .iter()
            .map(|g| {
                let list: Vec<Value> = g
                    .filters
                    .iter()
                    .map(|f| {
                        if f.custom {
                            json!({
                                "id": f.id, "on": f.on, "custom": true, "name": f.name, "url": f.url, "fileId": f.file_id,
                                "version": if f.version.is_empty() { "1.0.0" } else { f.version.as_str() },
                                "rules": f.rules, "updated": f.updated, "rulesText": f.rules_text,
                                "cat": f.cat.max(1), "home": f.home, "expires": f.expires
                            })
                        } else if f.id.starts_with("catalog-") {
                            json!({
                                "id": f.id, "on": f.on, "dbId": f.db_id, "name": f.name, "version": f.version,
                                "rules": f.rules, "updated": f.updated, "tags": f.tags
                            })
                        } else {
                            json!({ "id": f.id, "on": f.on })
                        }
                    })
                    .collect();
                json!({ "id": g.id, "open": g.open, "filters": list })
            })
            .collect();
        let mut doc = self.extra.clone();
        let mut put = |k: &str, v: Value| {
            doc.insert(k.to_string(), v);
        };
        put("protection", json!(self.protection));
        put("modules", json!(self.modules));
        put("settings", json!(self.settings));
        put("userRules", json!(self.user_rules));
        put("selectedFilter", json!(self.selected_filter));
        put("trackingLevel", json!(self.tracking_level));
        put("customTracking", json!(self.custom_tracking));
        put("adblocking", json!(self.adblocking));
        put("parental", json!(self.parental));
        put("dns", json!(self.dns));
        put("dnsRules", json!(self.dns_rules));
        put("extensions", json!(self.extensions));
        put("advanced", json!(self.advanced));
        put("network", json!(self.network));
        put("filters", Value::Array(filters));
        put("languageDefaults", json!(self.language_defaults));
        put("sidebarHidden", json!(self.sidebar_hidden));
        Value::Object(doc).to_string()
    }

    pub fn load() -> Settings {
        cleannet::system::load_settings().map(|t| Settings::from_json(&t)).unwrap_or_default()
    }

    pub fn save(&self) {
        let _ = cleannet::system::save_settings(&self.to_json());
    }

    // ---- derived values (the payload helpers in app.js) ----

    pub fn module_on(&self, id: &str) -> bool {
        self.modules.iter().any(|m| m.id == id && m.on)
    }

    pub fn set_module(&mut self, id: &str, on: bool) {
        if let Some(m) = self.modules.iter_mut().find(|m| m.id == id) {
            m.on = on;
        }
    }

    pub fn trackers_enabled(&self) -> bool {
        if !self.module_on("tracking") {
            return false;
        }
        if self.tracking_level == "Custom" {
            return self.custom_tracking.block_trackers;
        }
        true
    }

    pub fn filter_ids(&self) -> Vec<i64> {
        let mut ids = Vec::new();
        for g in &self.filters {
            for f in &g.filters {
                let Some(db) = f.db_id else { continue };
                if f.id == "user" || !f.on || f.custom {
                    continue;
                }
                if db == 3 && !self.trackers_enabled() {
                    continue;
                }
                if db == 2 && !self.adblocking.basic {
                    continue;
                }
                if [6, 9, 253].contains(&db) && !self.adblocking.language {
                    continue;
                }
                ids.push(db);
            }
        }
        ids
    }

    pub fn user_rules_payload(&self) -> Vec<String> {
        let on = self.filters.first().and_then(|g| g.filters.first()).is_some_and(|f| f.on);
        if on {
            self.user_rules.clone()
        } else {
            Vec::new()
        }
    }

    pub fn allow_payload(&self) -> Vec<String> {
        let mut out = if self.network.allowlist_enabled { self.network.allowlist.clone() } else { Vec::new() };
        if self.module_on("parental") && self.parental.allowlist_enabled {
            out.extend(self.parental.allowlist.iter().cloned());
        }
        out
    }

    /// Everything Parental control blocks, for `blocker::set_parental`
    /// (empty while Parental control is off).
    pub fn parental_config(&self) -> cleannet::blocker::ParentalConfig {
        use crate::catalog;
        let mut c = cleannet::blocker::ParentalConfig::default();
        if !self.module_on("parental") {
            return c;
        }
        let p = &self.parental;
        if p.block_adult {
            // The built-in names under any ending (pornhub.* covers .org,
            // .net, ...), then the OISD NSFW list.
            for d in data::ADULT_DOMAINS {
                c.always.push(format!("{}.*", d.split('.').next().unwrap_or(d)));
            }
            c.always_lists.push(catalog::ADULT_LIST.0.into());
        }
        if p.block_gambling {
            c.always.extend(data::GAMBLING_DOMAINS.iter().map(|s| s.to_string()));
            c.always_lists.push(catalog::GAMBLING_LIST.0.into());
        }
        if p.block_bypass {
            c.always_lists.push(catalog::BYPASS_LIST.0.into());
        }
        if p.blocklist_enabled {
            c.always.extend(p.blocklist.iter().cloned());
        }
        for item in &p.services {
            if let Some(svc) = catalog::service(&item.id) {
                let to = if item.recreation { &mut c.recreation } else { &mut c.always };
                to.extend(svc.domains.iter().map(|d| d.to_string()));
            }
        }
        for item in &p.categories {
            if let Some(cat) = catalog::category(&item.id) {
                let (to, lists) = if item.recreation { (&mut c.recreation, &mut c.recreation_lists) } else { (&mut c.always, &mut c.always_lists) };
                to.extend(catalog::category_domains(cat).map(str::to_string));
                if let Some((id, _)) = cat.list {
                    lists.push(id.to_string());
                }
            }
        }
        for (i, day) in p.recreation.iter().take(7).enumerate() {
            if day.on && day.end > day.start {
                c.schedule[i] = Some((day.start, day.end.min(24 * 60)));
            }
        }
        c.allow = self.parental_allow_payload();
        c.youtube_restricted = p.youtube_restricted;
        c.guard_proxy = p.block_bypass;
        c.always.sort();
        c.always.dedup();
        c.recreation.sort();
        c.recreation.dedup();
        c
    }

    /// Parental control switches name lookups to a family DNS server.
    pub fn parental_family_dns_on(&self) -> bool {
        self.module_on("parental") && self.parental.family_dns
    }

    /// The Parental allowlist, which alone can exempt a site from the adult list.
    pub fn parental_allow_payload(&self) -> Vec<String> {
        if self.module_on("parental") && self.parental.allowlist_enabled {
            self.parental.allowlist.clone()
        } else {
            Vec::new()
        }
    }

    pub fn custom_filter_payload(&self) -> Vec<String> {
        let mut files = Vec::new();
        for g in &self.filters {
            for f in &g.filters {
                if f.custom && f.on && !f.file_id.is_empty() && !f.loading {
                    files.push(if f.cat > 1 { format!("{}@{}", f.file_id, f.cat) } else { f.file_id.clone() });
                }
            }
        }
        files
    }

    pub fn popup_guard_enabled(&self) -> bool {
        self.module_on("ads") && self.adblocking.popups
    }

    pub fn strip_tracking_enabled(&self) -> bool {
        if !self.module_on("tracking") {
            return false;
        }
        match self.tracking_level.as_str() {
            "High" | "Extreme" => true,
            "Custom" => self.custom_tracking.strip,
            _ => false,
        }
    }

    pub fn privacy_options(&self) -> cleannet::blocker::PrivacyOptions {
        let c = &self.custom_tracking;
        let custom = self.tracking_level == "Custom";
        cleannet::blocker::PrivacyOptions {
            dnt: custom && c.dnt,
            block_etag: custom && c.block_etag,
            block_auth: custom && c.block_auth,
            hide_referer: custom && c.hide_referer,
            referer: if c.referer.is_empty() { "Default".into() } else { c.referer.clone() },
            hide_user_agent: custom && c.hide_user_agent,
            user_agent: if c.user_agent.is_empty() { "Default".into() } else { c.user_agent.clone() },
            mask_ip: custom && c.mask_ip,
            ip: c.ip.clone(),
            remove_client_data: !custom || c.remove_client_data,
        }
    }

    pub fn enabled_filter_count(&self) -> usize {
        self.filters.iter().flat_map(|g| g.filters.iter()).filter(|f| f.on && f.id != "user").count()
    }

    pub fn dark(&self) -> bool {
        match self.settings.theme.as_str() {
            "Light" => false,
            "Dark" => true,
            _ => system_dark(),
        }
    }
}

/// Windows app theme (AppsUseLightTheme), for the "System" theme setting.
pub fn system_dark() -> bool {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        if let Ok(key) = winreg::RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        {
            if let Ok(v) = key.get_value::<u32, _>("AppsUseLightTheme") {
                return v == 0;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parental_adult_names_and_family_dns() {
        // Settings saved before these switches existed get their defaults.
        let mut s = Settings::from_json(r#"{"parental":{"blockAdult":true}}"#);
        assert!(s.parental.family_dns);
        assert_eq!(s.parental.recreation.len(), 7);
        s.set_module("parental", false);
        let off = s.parental_config();
        assert!(off.always.is_empty() && off.always_lists.is_empty());
        assert!(!s.parental_family_dns_on());
        s.set_module("parental", true);
        let c = s.parental_config();
        for name in ["pornhub.*", "xvideos.*", "xhamster.*"] {
            assert!(c.always.contains(&name.to_string()), "{name}");
        }
        assert_eq!(c.always.iter().filter(|r| *r == "xhamster.*").count(), 1, "no duplicates");
        assert_eq!(c.always_lists, vec!["parental-adult".to_string()]);
        assert!(s.parental_family_dns_on());
        s.parental.family_dns = false;
        assert!(!s.parental_family_dns_on());
    }

    #[test]
    fn parental_services_categories_and_recreation() {
        let mut s = Settings::default();
        s.set_module("parental", true);
        s.parental.services = vec![ParentalItem { id: "reddit".into(), recreation: false }, ParentalItem { id: "youtube".into(), recreation: true }];
        s.parental.categories = vec![ParentalItem { id: "piracy".into(), recreation: false }, ParentalItem { id: "ai".into(), recreation: true }];
        s.parental.recreation[5] = RecreationDay { on: true, start: 10 * 60, end: 12 * 60 };
        s.parental.block_bypass = true;
        let c = s.parental_config();
        assert!(c.always.contains(&"reddit.com".to_string()) && !c.always.contains(&"youtube.com".to_string()));
        assert!(c.recreation.contains(&"youtube.com".to_string()) && c.recreation.contains(&"claude.ai".to_string()));
        assert!(c.recreation.contains(&"chatgpt.com".to_string()), "a category brings its services' domains");
        assert!(c.always_lists.contains(&"parental-piracy".to_string()) && c.always_lists.contains(&"parental-bypass".to_string()));
        assert_eq!(c.schedule[5], Some((600, 720)));
        assert_eq!(c.schedule.iter().filter(|d| d.is_some()).count(), 1);
        let back = Settings::from_json(&s.to_json());
        assert_eq!(back.parental.services, s.parental.services);
        assert_eq!(back.parental.recreation[5], s.parental.recreation[5]);
    }

    #[test]
    fn round_trips_a_web_ui_document() {
        let web = r##"{"protection":true,"modules":[{"id":"assistant","on":false},{"id":"ads","on":false}],
            "settings":{"launch":false,"theme":"Light","accent":"#4c8dff"},"userRules":["||ads.example^"],
            "trackingLevel":"High","filters":[{"id":"custom","open":true,"filters":[{"id":"user","on":true},
            {"id":"custom-1","on":true,"custom":true,"name":"My list","url":"https://x.example/l.txt","fileId":"file-1",
            "version":"1.0.0","rules":12,"updated":"","rulesText":"","cat":2,"home":"","expires":43200}]}],
            "languageDefaults":2,"sidebarHidden":true,"futureField":{"a":1}}"##;
        let s = Settings::from_json(web);
        assert!(s.protection);
        assert!(!s.module_on("ads"));
        assert!(s.module_on("tracking"), "unsaved modules keep their default");
        assert_eq!(s.settings.theme, "Light");
        assert_eq!(s.tracking_level, "High");
        assert!(s.sidebar_hidden);
        let custom = &s.filters[0].filters[1];
        assert_eq!((custom.cat, custom.expires, custom.file_id.as_str()), (2, 43200, "file-1"));
        assert_eq!(s.custom_filter_payload(), vec!["file-1@2".to_string()]);
        let again = Settings::from_json(&s.to_json());
        assert_eq!(again.filters[0].filters.len(), 2);
        assert_eq!(again.extra.get("futureField"), Some(&json!({"a":1})));
        assert_eq!(again.user_rules, vec!["||ads.example^".to_string()]);
    }

    #[test]
    fn fresh_install_matches_the_web_defaults() {
        let s = Settings::default();
        assert!(!s.protection);
        assert!(!s.module_on("assistant"));
        assert!(!s.module_on("parental"));
        assert!(s.module_on("ads"));
        assert_eq!(s.network.port, 49037);
        assert!(s.filter_ids().contains(&2));
    }
}
