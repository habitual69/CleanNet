// Local filtering proxy with cross-platform system-proxy integration for
// CleanNet. The original uses a WFP driver; this build filters through a
// loopback HTTP proxy and applies it as the current user's system proxy while
// protection is on. Requests to blocked domains are counted and refused; HTTPS
// is blocked at CONNECT time (domain level) without decrypting traffic.

use crate::paths;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
#[cfg(windows)]
use winreg::RegKey;

const FILTER_DB: &str = r"C:\ProgramData\Adguard\FLM\agflm_standard.db";
const DNS_FILTER_DB: &str = r"C:\ProgramData\Adguard\FLM\agflm_dns.db";
const DEFAULT_PORT: u16 = 49037;
const MAX_HEADER: usize = 65536;
const RECENT_LIMIT: usize = 40;

const FALLBACK_DOMAINS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "adservice.google.com",
    "pagead2.googlesyndication.com",
    "securepubads.g.doubleclick.net",
    "static.doubleclick.net",
    "googleads.g.doubleclick.net",
    "tpc.googlesyndication.com",
    "ads.yahoo.com",
    "advertising.yahoo.com",
    "criteo.com",
    "criteo.net",
    "taboola.com",
    "outbrain.com",
    "amazon-adsystem.com",
    "scorecardresearch.com",
    "quantserve.com",
    "moatads.com",
    "adnxs.com",
    "rubiconproject.com",
    "pubmatic.com",
    "openx.net",
    "casalemedia.com",
    "contextweb.com",
    "smartadserver.com",
    "33across.com",
    "bat.bing.com",
    "ads.linkedin.com",
    "ads.twitter.com",
    "ads.reddit.com",
    "adcolony.com",
    "applovin.com",
    "chartboost.com",
    "vungle.com",
    "ironsrc.com",
    "supersonicads.com",
    "mopub.com",
    "unityads.unity3d.com",
    "admob.com",
    "adswizz.com",
    "adeventtracker.spotify.com",
];

/// Analytics and social-pixel endpoints that are commonly missed by
/// domain-only parsing because their lists use URL paths. Kept as trackers so
/// the Tracking protection switch has a visible effect.
const TRACKER_FALLBACK_DOMAINS: &[&str] = &[
    "google-analytics.com",
    "analytics.google.com",
    "region1.google-analytics.com",
    "googletagmanager.com",
    "app-measurement.com",
    "connect.facebook.net",
    "px.ads.linkedin.com",
    "ads.linkedin.com",
    "bat.bing.com",
    "static.hotjar.com",
    "script.hotjar.com",
];

include!("builtin_domains.rs");

#[derive(Clone, Serialize, Deserialize)]
pub struct Activity {
    pub domain: String,
    pub category: String,
    pub at: u64,
    #[serde(default)]
    pub app: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct AppStat {
    pub name: String,
    pub category: String,
    pub ads: u64,
    pub trackers: u64,
    pub annoyances: u64,
    pub dns: u64,
    pub requests: u64,
}

impl AppStat {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            category: app_category(name).to_string(),
            ads: 0,
            trackers: 0,
            annoyances: 0,
            dns: 0,
            requests: 0,
        }
    }
    fn blocked(&self) -> u64 {
        self.ads + self.trackers + self.annoyances + self.dns
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct DomainStat {
    pub domain: String,
    pub category: String,
    pub count: u64,
}

#[derive(Clone, Serialize)]
pub struct Status {
    pub running: bool,
    pub port: u16,
    pub ads: u64,
    pub trackers: u64,
    pub annoyances: u64,
    pub dns: u64,
    pub requests: u64,
    pub recent: Vec<Activity>,
    pub apps: Vec<AppStat>,
    pub top_domains: Vec<DomainStat>,
    pub https_filtering: bool,
    pub https_decrypt: bool,
    pub ca_installed: bool,
    pub system_proxy: bool,
    pub ad_blocking: bool,
    pub domain_count: usize,
    pub security_count: usize,
    pub error: Option<String>,
    pub driver: String,
}

#[derive(Default)]
struct Counters {
    ads: u64,
    trackers: u64,
    annoyances: u64,
    dns: u64,
    requests: u64,
}

#[derive(Clone)]
struct DomainCount {
    category: String,
    count: u64,
}

#[derive(Default)]
struct OwnerCache {
    at: u64,
    ports: HashMap<u16, u32>,
}

#[derive(Serialize, Deserialize, Default)]
struct StoredStats {
    #[serde(default)]
    ads: u64,
    #[serde(default)]
    trackers: u64,
    #[serde(default)]
    annoyances: u64,
    #[serde(default)]
    dns: u64,
    #[serde(default)]
    requests: u64,
    #[serde(default)]
    apps: Vec<AppStat>,
    #[serde(default)]
    domains: Vec<DomainStat>,
}

/// Header-level privacy options applied to plain HTTP requests. HTTPS is
/// tunneled without decryption, so these cannot be applied there.
#[derive(Clone, Deserialize)]
pub struct PrivacyOptions {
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
}

impl Default for PrivacyOptions {
    fn default() -> Self {
        Self {
            dnt: false,
            block_etag: false,
            block_auth: false,
            hide_referer: false,
            referer: "Default".to_string(),
            hide_user_agent: false,
            user_agent: "Default".to_string(),
            mask_ip: false,
            ip: String::new(),
            remove_client_data: true,
        }
    }
}

type UrlRuleMap = HashMap<String, Vec<(String, u8)>>;
type UrlAllowMap = HashMap<String, Vec<String>>;

/// `$redirect=` / `$redirect-rule=` rules: host -> (path prefix, resource,
/// only-if-blocked-by-another-rule, category).
#[derive(Clone, Debug, PartialEq)]
enum ScopedAction {
    Block,
    Allow,
    /// Serve a stand-in; `only_if_blocked` for `$redirect-rule`.
    Redirect { resource: String, only_if_blocked: bool },
}

/// A network rule with conditions checked per request: the page that made
/// it (`$domain=`), the resource type and first/third party. Covers
/// `$redirect`, site-scoped blocks and site-scoped exceptions.
#[derive(Clone, Debug)]
struct RedirectRule {
    /// Lower-case path prefix ("" = the whole host).
    path: String,
    action: ScopedAction,
    category: u8,
    /// Sec-Fetch-Dest values the rule applies to (empty: any).
    dests: Vec<&'static str>,
    not_dests: Vec<&'static str>,
    /// Page sites the rule applies to (empty: any) / never applies to.
    domains: Vec<String>,
    not_domains: Vec<String>,
    third_party: Option<bool>,
    important: bool,
}

impl RedirectRule {
    #[cfg(test)]
    fn resource(&self) -> &str {
        match &self.action {
            ScopedAction::Redirect { resource, .. } => resource,
            _ => "",
        }
    }
}

type RedirectMap = HashMap<String, Vec<RedirectRule>>;

/// Everything a filter list contributes besides plain domain/URL blocks.
#[derive(Default)]
struct ParseExtras {
    /// Domains blocked only when loaded by another site (`$third-party`).
    third_party: HashMap<String, u8>,
    redirects: RedirectMap,
    cosmetic: crate::cosmetic::Index,
    /// Whether the list being parsed may use trusted scriptlets / JS rules.
    trusted: bool,
}

/// Cached per-host page injection (proxy) and payload (extension API).
struct HostInjection {
    payload: crate::cosmetic::Payload,
    injection: crate::page::Injection,
}

struct BlockerState {
    running: AtomicBool,
    port: AtomicU16,
    listening: AtomicBool,
    counts: Mutex<Counters>,
    recent: Mutex<VecDeque<Activity>>,
    apps: Mutex<HashMap<String, AppStat>>,
    top_domains: Mutex<HashMap<String, DomainCount>>,
    owner_cache: Mutex<OwnerCache>,
    stats_saved_at: AtomicU64,
    stats_io: Mutex<()>,
    domains: Mutex<Arc<HashMap<String, u8>>>,
    url_block: Mutex<Arc<UrlRuleMap>>,
    url_allow: Mutex<Arc<UrlAllowMap>>,
    third_party: Mutex<Arc<HashMap<String, u8>>>,
    redirects: Mutex<Arc<RedirectMap>>,
    cosmetic: Mutex<Arc<crate::cosmetic::Index>>,
    user_cosmetic: Mutex<Arc<crate::cosmetic::Index>>,
    host_cache: Mutex<HashMap<String, Arc<HostInjection>>>,
    generic_css: Mutex<Arc<(u64, String)>>,
    rules_version: AtomicU64,
    popup_guard: AtomicBool,
    domain_cache: Mutex<Option<DomainCache>>,
    allow: Mutex<HashSet<String>>,
    user_block: Mutex<HashSet<String>>,
    /// `name.*` user/Parental rules: `name` under any top-level domain.
    user_block_any_tld: Mutex<HashSet<String>>,
    /// Parental control's own blocking (services, categories, adult and
    /// other lists, the Parental blocklist). Enforced whatever the other
    /// modules and the general allowlist say; only the Parental allowlist
    /// (password-protected) exempts a site.
    parental: Mutex<Arc<ParentalRules>>,
    /// Parsed Parental lists by filter id, with the file time they came from.
    parental_lists: Mutex<HashMap<String, (SystemTime, Arc<HashSet<String>>)>>,
    /// Point YouTube at restrict.youtube.com (Restricted Mode over HTTPS).
    parental_youtube_restricted: AtomicBool,
    /// Put the system proxy back when something outside CleanNet removes it.
    parental_guard_proxy: AtomicBool,
    user_allow: Mutex<HashSet<String>>,
    user_url_block: Mutex<UrlRuleMap>,
    user_url_allow: Mutex<UrlAllowMap>,
    module_ads: AtomicBool,
    module_trackers: AtomicBool,
    module_annoyances: AtomicBool,
    module_dns: AtomicBool,
    module_browsing: AtomicBool,
    parental_safe_search: AtomicBool,
    parental_block_exe: AtomicBool,
    parental_gambling_keywords: AtomicBool,
    strip_tracking: AtomicBool,
    extreme_tracking: AtomicBool,
    block_java: AtomicBool,
    block_flash: AtomicBool,
    capture_har: AtomicBool,
    har_entries: Mutex<Vec<serde_json::Value>>,
    har_saved_at: AtomicU64,
    privacy: Mutex<PrivacyOptions>,
    https_filtering: AtomicBool,
    https_decrypt: AtomicBool,
    system_proxy: AtomicBool,
    backup: Mutex<Option<ProxyBackup>>,
    error: Mutex<Option<String>>,
    domain_count: AtomicU64,
    security_count: AtomicU64,
    driver: Mutex<String>,
}

fn state() -> &'static BlockerState {
    static S: OnceLock<BlockerState> = OnceLock::new();
    S.get_or_init(|| {
        let s = BlockerState {
            running: AtomicBool::new(false),
            port: AtomicU16::new(0),
            listening: AtomicBool::new(false),
            counts: Mutex::new(Counters::default()),
            recent: Mutex::new(VecDeque::new()),
            apps: Mutex::new(HashMap::new()),
            top_domains: Mutex::new(HashMap::new()),
            owner_cache: Mutex::new(OwnerCache::default()),
            stats_saved_at: AtomicU64::new(0),
            stats_io: Mutex::new(()),
            domains: Mutex::new(Arc::new(HashMap::new())),
            url_block: Mutex::new(Arc::new(HashMap::new())),
            url_allow: Mutex::new(Arc::new(HashMap::new())),
            third_party: Mutex::new(Arc::new(HashMap::new())),
            redirects: Mutex::new(Arc::new(HashMap::new())),
            cosmetic: Mutex::new(Arc::new(crate::cosmetic::Index::new())),
            user_cosmetic: Mutex::new(Arc::new(crate::cosmetic::Index::new())),
            host_cache: Mutex::new(HashMap::new()),
            generic_css: Mutex::new(Arc::new((0, String::new()))),
            rules_version: AtomicU64::new(1),
            popup_guard: AtomicBool::new(true),
            domain_cache: Mutex::new(None),
            allow: Mutex::new(HashSet::new()),
            user_block: Mutex::new(HashSet::new()),
            user_block_any_tld: Mutex::new(HashSet::new()),
            parental: Mutex::new(Arc::new(ParentalRules::default())),
            parental_lists: Mutex::new(HashMap::new()),
            parental_youtube_restricted: AtomicBool::new(false),
            parental_guard_proxy: AtomicBool::new(false),
            user_allow: Mutex::new(HashSet::new()),
            user_url_block: Mutex::new(HashMap::new()),
            user_url_allow: Mutex::new(HashMap::new()),
            module_ads: AtomicBool::new(true),
            module_trackers: AtomicBool::new(true),
            module_annoyances: AtomicBool::new(true),
            module_dns: AtomicBool::new(true),
            module_browsing: AtomicBool::new(true),
            parental_safe_search: AtomicBool::new(false),
            parental_block_exe: AtomicBool::new(false),
            parental_gambling_keywords: AtomicBool::new(false),
            strip_tracking: AtomicBool::new(false),
            extreme_tracking: AtomicBool::new(false),
            block_java: AtomicBool::new(false),
            block_flash: AtomicBool::new(false),
            capture_har: AtomicBool::new(false),
            har_entries: Mutex::new(Vec::new()),
            har_saved_at: AtomicU64::new(0),
            privacy: Mutex::new(PrivacyOptions::default()),
            https_filtering: AtomicBool::new(true),
            https_decrypt: AtomicBool::new(true),
            system_proxy: AtomicBool::new(false),
            backup: Mutex::new(None),
            error: Mutex::new(None),
            domain_count: AtomicU64::new(0),
            security_count: AtomicU64::new(0),
            driver: Mutex::new("System HTTP proxy".to_string()),
        };
        load_statistics(&s);
        s
    })
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The inputs that decide the contents of the domain map. The parsed map is
/// cached so flipping a UI switch does not re-read and re-parse every filter
/// row in the databases on each configure call.
#[derive(Clone, PartialEq, Eq)]
struct DomainCacheKey {
    filters: Vec<i64>,
    dns_filters: bool,
    custom: Vec<String>,
    stamp: Vec<(u64, u64)>,
}

struct DomainCache {
    key: DomainCacheKey,
    domains: Arc<HashMap<String, u8>>,
    url_block: Arc<UrlRuleMap>,
    url_allow: Arc<UrlAllowMap>,
    third_party: Arc<HashMap<String, u8>>,
    redirects: Arc<RedirectMap>,
    cosmetic: Arc<crate::cosmetic::Index>,
    security_count: usize,
    error: Option<String>,
}

fn path_stamp(path: &Path) -> (u64, u64) {
    match std::fs::metadata(path) {
        Ok(meta) => {
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0);
            (meta.len(), modified)
        }
        Err(_) => (0, 0),
    }
}

fn file_stamp(path: &str) -> (u64, u64) {
    path_stamp(Path::new(path))
}

fn domain_cache_key(filters: &[i64], dns_filters: bool, custom: &[String]) -> DomainCacheKey {
    let mut ids = filters.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let mut files = custom.to_vec();
    files.sort();
    files.dedup();
    let mut stamp = vec![file_stamp(FILTER_DB), file_stamp(DNS_FILTER_DB), crate::filters::stamp()];
    for id in &files {
        stamp.push(
            custom_filter_file(id.split('@').next().unwrap_or(id))
                .map(|path| path_stamp(&path))
                .unwrap_or((0, 0)),
        );
    }
    DomainCacheKey {
        filters: ids,
        dns_filters,
        custom: files,
        stamp,
    }
}

/// Build the domain map from the enabled filter databases, DNS filters,
/// custom filter files and the browsing-security list. Returns the map, the
/// number of security-category domains and the first error to surface in the
/// UI (if any).
struct BuiltRuleSet {
    domains: HashMap<String, u8>,
    url_block: UrlRuleMap,
    url_allow: UrlAllowMap,
    extras: ParseExtras,
    security_count: usize,
    error: Option<String>,
}

fn build_domain_map(
    filters: &[i64],
    dns_filters: bool,
    custom: &[String],
) -> BuiltRuleSet {
    let mut error: Option<String> = None;
    // Always start with the built-in public ad/tracker hostnames so CleanNet
    // blocks common advertising even without a locally installed filter DB.
    let mut map: HashMap<String, u8> = HashMap::new();
    let mut exceptions: HashSet<String> = HashSet::new();
    let mut url_block: UrlRuleMap = HashMap::new();
    let mut url_allow: UrlAllowMap = HashMap::new();
    let mut extras = ParseExtras::default();
    let mut missing_lists = false;
    for d in FALLBACK_DOMAINS {
        if let Some(n) = normalize_domain(d) {
            map.entry(n).or_insert(1u8);
        }
    }
    for d in TRACKER_FALLBACK_DOMAINS {
        if let Some(n) = normalize_domain(d) {
            map.entry(n).or_insert(2u8);
        }
    }
    for d in BUILTIN_AD_DOMAINS {
        if let Some(n) = normalize_domain(d) {
            map.entry(n).or_insert(1u8);
        }
    }
    for d in BUILTIN_TRACKER_DOMAINS {
        if let Some(n) = normalize_domain(d) {
            map.entry(n).or_insert(2u8);
        }
    }
    for (host, prefix) in BUILTIN_URL_PATHS {
        if let Some(n) = normalize_domain(host) {
            url_block
                .entry(n)
                .or_default()
                .push((prefix.to_ascii_lowercase(), 1u8));
        }
    }
    if !filters.is_empty() {
        extras.trusted = true;
        match load_db_domains(filters, &mut extras) {
            Ok((db_map, db_exceptions, db_url_block, db_url_allow, unavailable)) => {
                if !unavailable.is_empty() {
                    missing_lists = true;
                }
                for (domain, category) in db_map {
                    map.entry(domain).or_insert(category);
                }
                exceptions.extend(db_exceptions);
                merge_url_blocks(&mut url_block, db_url_block);
                merge_url_allows(&mut url_allow, db_url_allow);
            }
            Err(err) => {
                missing_lists = true;
                error = Some(format!(
                    "Filter lists unavailable ({err}); using the built-in ad/tracker lists until they download."
                ));
            }
        }
    }
    if dns_filters {
        match load_dns_domains() {
            Ok((dns_map, dns_exceptions)) => {
                for (domain, category) in dns_map {
                    map.entry(domain).or_insert(category);
                }
                exceptions.extend(dns_exceptions);
            }
            Err(err) => {
                missing_lists = true;
                error = Some(format!("DNS filter unavailable ({err})."));
            }
        }
    }
    for entry in custom {
        // "file-123@2": the list's id and its category (1 ads, 2 trackers,
        // 3 annoyances), so module switches and statistics treat it like
        // the matching built-in lists.
        let (id, category) = match entry.split_once('@') {
            Some((id, c)) => (id, c.parse::<u8>().ok().filter(|c| (1..=3).contains(c)).unwrap_or(1)),
            None => (entry.as_str(), 1),
        };
        if let Ok(text) = read_custom_filter(id) {
            // Lists added by URL are third-party: no trusted scriptlets.
            extras.trusted = false;
            parse_filter_text(
                &text,
                category,
                &mut map,
                &mut exceptions,
                &mut url_block,
                &mut url_allow,
                &mut extras,
            );
        }
    }
    match load_security_rules() {
        Ok(text) => {
            parse_filter_text(
                &text,
                5,
                &mut map,
                &mut exceptions,
                &mut url_block,
                &mut url_allow,
                &mut extras,
            );
        }
        Err(err) => {
            missing_lists = true;
            error = Some(format!("Browsing security filter unavailable ({err})."));
        }
    }
    if missing_lists {
        request_filter_download(filters.to_vec(), dns_filters);
    }
    for d in exceptions {
        map.remove(&d);
        extras.third_party.remove(&d);
    }
    let security_count = map.values().filter(|category| **category == 5).count();
    BuiltRuleSet {
        domains: map,
        url_block,
        url_allow,
        extras,
        security_count,
        error,
    }
}

fn invalidate_domain_cache() {
    *lock(&state().domain_cache) = None;
}

pub fn status() -> Status {
    let s = state();
    let (ads, trackers, annoyances, dns, requests) = {
        let counts = lock(&s.counts);
        (counts.ads, counts.trackers, counts.annoyances, counts.dns, counts.requests)
    };
    let recent = lock(&s.recent).iter().cloned().collect::<Vec<_>>();
    let mut apps: Vec<AppStat> = lock(&s.apps).values().cloned().collect();
    apps.sort_by(|a, b| {
        b.requests
            .cmp(&a.requests)
            .then_with(|| b.blocked().cmp(&a.blocked()))
    });
    let mut top_domains: Vec<DomainStat> = lock(&s.top_domains)
        .iter()
        .map(|(domain, entry)| DomainStat {
            domain: domain.clone(),
            category: entry.category.clone(),
            count: entry.count,
        })
        .collect();
    top_domains.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.domain.cmp(&b.domain)));
    top_domains.truncate(12);
    save_statistics_if_due(s);
    save_har_if_due(s);
    Status {
        running: s.running.load(Ordering::SeqCst),
        port: s.port.load(Ordering::SeqCst),
        ads,
        trackers,
        annoyances,
        dns,
        requests,
        recent,
        apps,
        top_domains,
        https_filtering: s.https_filtering.load(Ordering::SeqCst),
        https_decrypt: s.https_decrypt.load(Ordering::SeqCst),
        ca_installed: crate::certs::is_ca_installed(),
        system_proxy: s.system_proxy.load(Ordering::SeqCst),
        ad_blocking: s.module_ads.load(Ordering::SeqCst),
        domain_count: s.domain_count.load(Ordering::SeqCst) as usize,
        security_count: s.security_count.load(Ordering::SeqCst) as usize,
        error: lock(&s.error).clone(),
        driver: lock(&s.driver).clone(),
    }
}

fn statistics_file() -> Option<PathBuf> {
    Some(paths::data_dir().join("statistics.json"))
}

fn load_statistics(s: &BlockerState) {
    let Some(path) = statistics_file() else { return };
    let Ok(text) = std::fs::read_to_string(path) else { return };
    let Ok(data) = serde_json::from_str::<StoredStats>(&text) else { return };
    {
        let mut counts = lock(&s.counts);
        counts.ads = data.ads;
        counts.trackers = data.trackers;
        counts.annoyances = data.annoyances;
        counts.dns = data.dns;
        counts.requests = data.requests;
    }
    {
        let mut apps = lock(&s.apps);
        apps.clear();
        for app in data.apps {
            apps.insert(app.name.clone(), app);
        }
    }
    {
        let mut domains = lock(&s.top_domains);
        domains.clear();
        for entry in data.domains {
            domains.insert(
                entry.domain.clone(),
                DomainCount {
                    category: entry.category,
                    count: entry.count,
                },
            );
        }
    }
}

fn save_statistics(s: &BlockerState) {
    let Some(path) = statistics_file() else { return };
    let (ads, trackers, annoyances, dns, requests) = {
        let counts = lock(&s.counts);
        (counts.ads, counts.trackers, counts.annoyances, counts.dns, counts.requests)
    };
    let mut apps: Vec<AppStat> = lock(&s.apps).values().cloned().collect();
    apps.sort_by(|a, b| b.requests.cmp(&a.requests));
    let mut domains: Vec<DomainStat> = lock(&s.top_domains)
        .iter()
        .map(|(domain, entry)| DomainStat {
            domain: domain.clone(),
            category: entry.category.clone(),
            count: entry.count,
        })
        .collect();
    domains.sort_by(|a, b| b.count.cmp(&a.count));
    domains.truncate(300);
    let data = StoredStats {
        ads,
        trackers,
        annoyances,
        dns,
        requests,
        apps,
        domains,
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _write_guard = lock(&s.stats_io);
    if let Ok(text) = serde_json::to_string_pretty(&data) {
        let _ = std::fs::write(path, text);
    }
}

fn save_statistics_if_due(s: &BlockerState) {
    let now = now_epoch();
    let last = s.stats_saved_at.load(Ordering::Relaxed);
    if now.saturating_sub(last) < 10 {
        return;
    }
    if s.stats_saved_at
        .compare_exchange(last, now, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        save_statistics(s);
    }
}

pub fn reset_statistics() {
    let s = state();
    *lock(&s.counts) = Counters::default();
    lock(&s.apps).clear();
    lock(&s.top_domains).clear();
    lock(&s.recent).clear();
    save_statistics(s);
    s.stats_saved_at.store(now_epoch(), Ordering::SeqCst);
}

pub fn start(preferred_port: u16, use_system_proxy: bool) -> Result<Status, String> {
    crate::certs::install_tls_provider();
    forget_cert_refusals();
    let s = state();
    if !s.listening.load(Ordering::SeqCst) {
        let want = if preferred_port == 0 { DEFAULT_PORT } else { preferred_port };
        // A listener closed by stop() may take a few milliseconds to disappear;
        // retry the preferred port once before falling back to an ephemeral one.
        let listener = TcpListener::bind(("127.0.0.1", want))
            .or_else(|_| {
                std::thread::sleep(Duration::from_millis(80));
                TcpListener::bind(("127.0.0.1", want))
            })
            .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))
            .map_err(|e| format!("could not start the local proxy: {e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        s.port.store(port, Ordering::SeqCst);
        s.listening.store(true, Ordering::SeqCst);
        spawn_listener(listener);
    }
    *lock(&s.driver) = "System HTTP proxy".to_string();
    let port = s.port.load(Ordering::SeqCst);
    // Start serving before the system proxy points at us, so the first request
    // never lands on a listener that is still rejecting connections.
    s.running.store(true, Ordering::SeqCst);
    if use_system_proxy {
        if let Err(err) = apply_system_proxy(port) {
            s.running.store(false, Ordering::SeqCst);
            clear_system_proxy();
            return Err(err);
        }
    } else {
        clear_system_proxy();
    }
    *lock(&s.error) = None;
    Ok(status())
}

pub fn stop() -> Status {
    let s = state();
    s.running.store(false, Ordering::SeqCst);
    // Close the loopback listener too: when protection is off there is no
    // reason to leave a port that any local process could talk to.
    s.listening.store(false, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(80));
    clear_system_proxy();
    status()
}

pub fn set_https_filtering(on: bool) -> Status {
    state().https_filtering.store(on, Ordering::SeqCst);
    status()
}

pub fn set_https_decrypt(on: bool) -> Status {
    state().https_decrypt.store(on, Ordering::SeqCst);
    status()
}

pub fn set_advanced_options(block_java: bool, block_flash: bool, capture_har: bool) -> Status {
    let s = state();
    s.block_java.store(block_java, Ordering::SeqCst);
    s.block_flash.store(block_flash, Ordering::SeqCst);
    let was_capturing = s.capture_har.swap(capture_har, Ordering::SeqCst);
    if was_capturing && !capture_har {
        save_har(s);
    } else if !was_capturing && capture_har {
        lock(&s.har_entries).clear();
        s.har_saved_at.store(0, Ordering::SeqCst);
    }
    status()
}

fn iso8601_from_millis(millis: u64) -> String {
    let seconds = millis / 1000;
    let days = (seconds / 86400) as i64;
    let day_seconds = seconds % 86400;
    // Howard Hinnant's civil-from-days algorithm.
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        day_seconds / 3600,
        (day_seconds % 3600) / 60,
        day_seconds % 60,
        millis % 1000
    )
}

fn har_headers(headers: &[(String, String)]) -> serde_json::Value {
    serde_json::Value::Array(
        headers
            .iter()
            .map(|(name, value)| {
                serde_json::json!({ "name": name, "value": value })
            })
            .collect(),
    )
}

#[allow(clippy::too_many_arguments)]
fn record_har(
    method: &str,
    url: &str,
    status: u16,
    request_headers: &[(String, String)],
    response_headers: &[(String, String)],
    bytes: u64,
    started_ms: u64,
    app: &str,
    server: &str,
) {
    let s = state();
    if !s.capture_har.load(Ordering::SeqCst) {
        return;
    }
    let elapsed = now_millis().saturating_sub(started_ms);
    let entry = serde_json::json!({
        "startedDateTime": iso8601_from_millis(started_ms),
        "time": elapsed,
        "request": {
            "method": method,
            "url": url,
            "httpVersion": "HTTP/1.1",
            "headers": har_headers(request_headers),
            "queryString": [],
            "cookies": [],
            "headersSize": -1,
            "bodySize": 0
        },
        "response": {
            "status": status,
            "statusText": "",
            "httpVersion": "HTTP/1.1",
            "headers": har_headers(response_headers),
            "cookies": [],
            "content": { "size": bytes, "mimeType": "" },
            "redirectURL": "",
            "headersSize": -1,
            "bodySize": bytes
        },
        "cache": {},
        "timings": { "send": 0, "wait": elapsed, "receive": 0 },
        "serverIPAddress": server,
        "connection": app,
        "_cleanNetApp": app
    });
    let mut entries = lock(&s.har_entries);
    if entries.len() >= 5000 {
        entries.remove(0);
    }
    entries.push(entry);
}

fn har_file() -> Option<PathBuf> {
    Some(paths::data_dir().join("har").join("cleannet.har"))
}

fn save_har(s: &BlockerState) {
    let entries = lock(&s.har_entries).clone();
    if entries.is_empty() {
        return;
    }
    let Some(path) = har_file() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let document = serde_json::json!({
        "log": {
            "version": "1.2",
            "creator": { "name": "CleanNet", "version": env!("CARGO_PKG_VERSION") },
            "entries": entries
        }
    });
    if let Ok(text) = serde_json::to_string_pretty(&document) {
        let _ = std::fs::write(path, text);
    }
}

fn save_har_if_due(s: &BlockerState) {
    if !s.capture_har.load(Ordering::SeqCst) {
        return;
    }
    let now = now_epoch();
    let last = s.har_saved_at.load(Ordering::Relaxed);
    if now.saturating_sub(last) < 10 {
        return;
    }
    if s.har_saved_at
        .compare_exchange(last, now, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        save_har(s);
    }
}

fn parse_response_head(bytes: &[u8]) -> Option<(u16, Vec<(String, String)>)> {
    let text = String::from_utf8_lossy(bytes);
    let head_end = text.find("\r\n\r\n")?;
    let mut lines = text[..head_end].split("\r\n");
    let status = lines.next()?.split_whitespace().nth(1)?.parse::<u16>().ok()?;
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_string(), value.trim().to_string()))
        .collect();
    Some((status, headers))
}

pub fn set_module_flags(ads: bool, trackers: bool, annoyances: bool, dns: bool, browsing: bool) -> Status {
    let s = state();
    s.module_ads.store(ads, Ordering::SeqCst);
    s.module_trackers.store(trackers, Ordering::SeqCst);
    s.module_annoyances.store(annoyances, Ordering::SeqCst);
    s.module_dns.store(dns, Ordering::SeqCst);
    s.module_browsing.store(browsing, Ordering::SeqCst);
    invalidate_page_cache();
    status()
}

pub fn set_system_proxy(on: bool) -> Result<Status, String> {
    let s = state();
    if on {
        if !s.running.load(Ordering::SeqCst) || !s.listening.load(Ordering::SeqCst) {
            return Err("Protection is not running.".to_string());
        }
        let port = s.port.load(Ordering::SeqCst);
        if port == 0 {
            return Err("Protection is not running yet.".to_string());
        }
        apply_system_proxy(port)?;
    } else {
        clear_system_proxy();
    }
    Ok(status())
}

pub fn configure(
    filters: Vec<i64>,
    rules: Vec<String>,
    allow: Vec<String>,
    dns_filters: bool,
    dns_rules: Vec<String>,
    custom: Vec<String>,
    strip_tracking: bool,
    extreme_tracking: bool,
    safe_search: bool,
    block_exe: bool,
    gambling_keywords: bool,
    popup_guard: bool,
) -> Result<Status, String> {
    let s = state();
    *lock(&s.error) = None;
    *lock(wanted_lists()) = (filters.clone(), dns_filters);
    s.popup_guard.store(popup_guard, Ordering::SeqCst);
    // The user's own rules may contain page-level rules (`example.com##.ad`,
    // from the editor or the extension's element picker). They are trusted.
    let mut user_cos = crate::cosmetic::Index::new();
    for rule in &rules {
        user_cos.add_rule(rule, 1, true);
    }
    *lock(&s.user_cosmetic) = Arc::new(user_cos);
    s.strip_tracking.store(strip_tracking, Ordering::SeqCst);
    s.extreme_tracking.store(extreme_tracking, Ordering::SeqCst);
    s.parental_safe_search.store(safe_search, Ordering::SeqCst);
    s.parental_block_exe.store(block_exe, Ordering::SeqCst);
    s.parental_gambling_keywords.store(gambling_keywords, Ordering::SeqCst);
    let (mut block, mut allow_rules, mut url_block_user, mut url_allow_user) = parse_user_rules(&rules);
    let (dns_block, dns_allow, dns_url_block, dns_url_allow) = parse_user_rules(&dns_rules);
    block.extend(dns_block);
    allow_rules.extend(dns_allow);
    merge_url_blocks(&mut url_block_user, dns_url_block);
    merge_url_allows(&mut url_allow_user, dns_url_allow);
    *lock(&s.user_block) = block;
    *lock(&s.user_block_any_tld) = rules.iter().filter_map(|r| any_tld_rule(r)).collect();
    *lock(&s.user_allow) = allow_rules;
    *lock(&s.user_url_block) = url_block_user;
    *lock(&s.user_url_allow) = url_allow_user;
    *lock(&s.allow) = allow
        .iter()
        .filter_map(|d| normalize_domain(d))
        .collect::<HashSet<_>>();

    let key = domain_cache_key(&filters, dns_filters, &custom);
    let cached = {
        let cache = lock(&s.domain_cache);
        cache.as_ref().and_then(|entry| {
            if entry.key == key {
                Some((
                    Arc::clone(&entry.domains),
                    Arc::clone(&entry.url_block),
                    Arc::clone(&entry.url_allow),
                    entry.security_count,
                    entry.error.clone(),
                    Arc::clone(&entry.third_party),
                    Arc::clone(&entry.redirects),
                    Arc::clone(&entry.cosmetic),
                ))
            } else {
                None
            }
        })
    };
    let (domains, url_block, url_allow, security_count, error, third_party, redirects, cosmetic) = match cached {
        Some(hit) => hit,
        None => {
            let built = build_domain_map(&filters, dns_filters, &custom);
            let domains = Arc::new(built.domains);
            let url_block = Arc::new(built.url_block);
            let url_allow = Arc::new(built.url_allow);
            let third_party = Arc::new(built.extras.third_party);
            let redirects = Arc::new(built.extras.redirects);
            let cosmetic = Arc::new(built.extras.cosmetic);
            *lock(&s.domain_cache) = Some(DomainCache {
                key,
                domains: Arc::clone(&domains),
                url_block: Arc::clone(&url_block),
                url_allow: Arc::clone(&url_allow),
                third_party: Arc::clone(&third_party),
                redirects: Arc::clone(&redirects),
                cosmetic: Arc::clone(&cosmetic),
                security_count: built.security_count,
                error: built.error.clone(),
            });
            (
                domains,
                url_block,
                url_allow,
                built.security_count,
                built.error,
                third_party,
                redirects,
                cosmetic,
            )
        }
    };
    if let Some(error) = error {
        *lock(&s.error) = Some(error);
    }
    s.domain_count.store(domains.len() as u64, Ordering::SeqCst);
    s.security_count.store(security_count as u64, Ordering::SeqCst);
    *lock(&s.domains) = domains;
    *lock(&s.url_block) = url_block;
    *lock(&s.url_allow) = url_allow;
    *lock(&s.third_party) = third_party;
    *lock(&s.redirects) = redirects;
    *lock(&s.cosmetic) = cosmetic;
    invalidate_page_cache();
    Ok(status())
}

/// The filters the UI last enabled, for background list updates.
fn wanted_lists() -> &'static Mutex<(Vec<i64>, bool)> {
    static W: OnceLock<Mutex<(Vec<i64>, bool)>> = OnceLock::new();
    W.get_or_init(|| Mutex::new((Vec::new(), false)))
}

/// Download lists that are missing in the background; the UI re-applies
/// its configuration when "cleannet-filters-updated" arrives.
fn request_filter_download(filters: Vec<i64>, dns: bool) {
    crate::filters::update_in_background(filters, dns, false, |report| {
        if !report.updated.is_empty() {
            invalidate_domain_cache();
            emit_event("cleannet-filters-updated", serde_json::json!(report));
        }
    });
}

/// Refresh expired lists for the current configuration (called hourly).
pub fn auto_update_filters() {
    let (filters, dns) = lock(wanted_lists()).clone();
    request_filter_download(filters, dns);
}

/// Update the filter lists now. `force` downloads every list again.
pub fn update_filters(force: bool) -> crate::filters::UpdateReport {
    let (filters, dns) = lock(wanted_lists()).clone();
    let report = crate::filters::update(&filters, dns, force);
    if !report.updated.is_empty() {
        invalidate_domain_cache();
    }
    report
}

/// Drop cached per-site page payloads after any setting that changes them.
fn invalidate_page_cache() {
    let s = state();
    lock(&s.host_cache).clear();
    *lock(&s.generic_css) = Arc::new((0, String::new()));
    s.rules_version.fetch_add(1, Ordering::SeqCst);
}

#[derive(Clone, Serialize)]
pub struct RulePage {
    pub title: String,
    pub version: String,
    pub total: usize,
    pub offset: usize,
    pub next: usize,
    pub lines: Vec<String>,
}

/// Read the filtering rules of one installed filter for the Filter Editor
/// preview: the DNS filter ("dns") or a standard filter by its database id.
pub fn filter_rules(
    source: &str,
    offset: usize,
    limit: usize,
    query: Option<String>,
) -> Result<RulePage, String> {
    if let Some(id) = source.strip_prefix("file:") {
        let text = read_custom_filter(id)?;
        let needle = query.unwrap_or_default().trim().to_lowercase();
        let limit = limit.clamp(1, 2000);
        let mut lines = Vec::new();
        let mut total = 0usize;
        for line in text.lines() {
            let rule = line.trim_end();
            if rule.is_empty() {
                continue;
            }
            if !needle.is_empty() && !rule.to_lowercase().contains(&needle) {
                continue;
            }
            if total >= offset && lines.len() < limit {
                lines.push(rule.to_string());
            }
            total += 1;
        }
        let next = offset + lines.len();
        return Ok(RulePage {
            title: "Custom filter".to_string(),
            version: "1.0.0".to_string(),
            total,
            offset,
            next,
            lines,
        });
    }
    let (db, filter_id) = if source == "dns" {
        (DNS_FILTER_DB, 1i64)
    } else {
        let id = source
            .parse::<i64>()
            .map_err(|_| "unknown filter".to_string())?;
        (FILTER_DB, id)
    };
    // CleanNet's own downloaded copy first, the AdGuard database otherwise.
    let own = if source == "dns" {
        crate::filters::dns_text().map(|t| {
            let v = crate::filters::list_state("dns").map(|s| s.version).unwrap_or_default();
            ("AdGuard DNS filter".to_string(), v, t)
        })
    } else {
        crate::filters::list_text(filter_id).map(|(t, _, _)| {
            let title = crate::filters::catalog()
                .and_then(|c| c.get(filter_id).map(|f| f.name.clone()))
                .unwrap_or_else(|| format!("Filter {filter_id}"));
            let v = crate::filters::list_state(&filter_id.to_string()).map(|s| s.version).unwrap_or_default();
            (title, v, t)
        })
    };
    let (title, version, text): (String, String, String) = match own {
        Some(found) => found,
        None => {
            let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
                | rusqlite::OpenFlags::SQLITE_OPEN_URI
                | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
            let conn = rusqlite::Connection::open_with_flags(db, flags)
                .map_err(|_| "this filter list has not been downloaded yet".to_string())?;
            let mut stmt = conn
                .prepare(
                    "SELECT f.title, f.version, r.rules_text
                     FROM filter f JOIN rules_list r ON r.filter_id = f.filter_id
                     WHERE f.filter_id = ?1",
                )
                .map_err(|e| format!("query filter rules: {e}"))?;
            stmt.query_row([filter_id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
                .map_err(|_| "this filter list has not been downloaded yet".to_string())?
        }
    };

    let needle = query.unwrap_or_default().trim().to_lowercase();
    let limit = limit.clamp(1, 2000);
    let mut lines = Vec::new();
    let mut total = 0usize;
    for line in text.lines() {
        let rule = line.trim_end();
        if rule.is_empty() {
            continue;
        }
        if !needle.is_empty() && !rule.to_lowercase().contains(&needle) {
            continue;
        }
        if total >= offset && lines.len() < limit {
            lines.push(rule.to_string());
        }
        total += 1;
    }
    let next = offset + lines.len();
    Ok(RulePage {
        title,
        version,
        total,
        offset,
        next,
        lines,
    })
}

/// Malicious/phishing URLs from the installed Security filter catalogue. The
/// Browse security module gates these at request time.
fn load_security_rules() -> Result<String, String> {
    let mut text = String::new();
    let ids = crate::filters::security_ids();
    let mut missing = Vec::new();
    for id in ids {
        match crate::filters::list_text(id) {
            Some((rules, _, _)) => {
                text.push_str(&rules);
                text.push('\n');
            }
            None => missing.push(id),
        }
    }
    if !missing.is_empty() {
        let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
            | rusqlite::OpenFlags::SQLITE_OPEN_URI
            | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
        if let Ok(conn) = rusqlite::Connection::open_with_flags(FILTER_DB, flags) {
            if let Ok(mut stmt) = conn.prepare(
                "SELECT r.rules_text FROM filter f JOIN rules_list r ON r.filter_id = f.filter_id
                 WHERE f.group_id = 5 AND r.rules_text IS NOT NULL AND f.filter_id = ?1",
            ) {
                for id in missing {
                    if let Ok(rules) = stmt.query_row([id], |row| row.get::<_, String>(0)) {
                        text.push_str(&rules);
                        text.push('\n');
                    }
                }
            }
        }
    }
    if text.is_empty() {
        return Err("the security lists have not been downloaded yet".to_string());
    }
    Ok(text)
}

fn merge_url_blocks(target: &mut UrlRuleMap, source: UrlRuleMap) {
    for (host, entries) in source {
        target.entry(host).or_default().extend(entries);
    }
}

fn merge_url_allows(target: &mut UrlAllowMap, source: UrlAllowMap) {
    for (host, entries) in source {
        target.entry(host).or_default().extend(entries);
    }
}

fn load_dns_domains() -> Result<(HashMap<String, u8>, HashSet<String>), String> {
    let mut texts: Vec<String> = Vec::new();
    if let Some(text) = crate::filters::dns_text() {
        texts.push(text);
    } else {
        let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
            | rusqlite::OpenFlags::SQLITE_OPEN_URI
            | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
        if let Ok(conn) = rusqlite::Connection::open_with_flags(DNS_FILTER_DB, flags) {
            if let Ok(mut stmt) = conn.prepare(
                "SELECT r.rules_text FROM filter f JOIN rules_list r ON r.filter_id = f.filter_id
                 WHERE f.filter_id > 0 AND f.is_enabled <> 0 AND r.rules_text IS NOT NULL",
            ) {
                if let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(0)) {
                    texts.extend(rows.flatten());
                }
            }
        }
    }
    if texts.is_empty() {
        return Err("the DNS filter has not been downloaded yet".to_string());
    }
    let mut map: HashMap<String, u8> = HashMap::new();
    let mut exceptions: HashSet<String> = HashSet::new();
    let mut url_block = HashMap::new();
    let mut url_allow = HashMap::new();
    for rules in texts {
        let mut extras = ParseExtras::default();
        parse_filter_text(&rules, 4, &mut map, &mut exceptions, &mut url_block, &mut url_allow, &mut extras);
        // DNS rules apply to every request regardless of who loaded it.
        for (d, c) in extras.third_party {
            map.entry(d).or_insert(c);
        }
    }
    Ok((map, exceptions))
}

fn parse_user_rules(rules: &[String]) -> (HashSet<String>, HashSet<String>, UrlRuleMap, UrlAllowMap) {
    let mut block = HashSet::new();
    let mut allow = HashSet::new();
    let mut url_block: UrlRuleMap = HashMap::new();
    let mut url_allow: UrlAllowMap = HashMap::new();
    for rule in rules {
        let text = rule.trim();
        if text.is_empty() || text.starts_with('!') {
            continue;
        }
        if let Some(rest) = text.strip_prefix("@@") {
            if let Some(d) = exception_rule_domain(rest) {
                allow.insert(d);
            } else if let Some((h, path)) = exception_url_rule(rest) {
                url_allow.entry(h).or_default().push(path);
            }
        } else if let Some(d) = block_rule_domain(text) {
            block.insert(d);
        } else if let Some((h, path)) = block_url_rule(text) {
            url_block.entry(h).or_default().push((path, 1));
        }
    }
    (block, allow, url_block, url_allow)
}

/// Filter group -> blocking category.
fn group_category(group_id: i64) -> u8 {
    match group_id {
        2 => 2u8, // Privacy: trackers
        4 => 3u8, // Annoyances
        _ => 1u8, // Ad blocking / language / other
    }
}

/// Rules of the enabled standard filters: CleanNet's own downloaded copy of
/// each list, or the installed AdGuard database for lists not downloaded yet.
/// Returns the parsed maps and the ids that are available nowhere.
fn load_db_domains(
    enabled: &[i64],
    extras: &mut ParseExtras,
) -> Result<(HashMap<String, u8>, HashSet<String>, UrlRuleMap, UrlAllowMap, Vec<i64>), String> {
    let mut map: HashMap<String, u8> = HashMap::new();
    let mut exceptions: HashSet<String> = HashSet::new();
    let mut url_block: UrlRuleMap = HashMap::new();
    let mut url_allow: UrlAllowMap = HashMap::new();
    let mut loaded = 0usize;
    let mut missing: Vec<i64> = Vec::new();
    for &id in enabled {
        if id <= 0 {
            continue;
        }
        match crate::filters::list_text(id) {
            Some((rules, group_id, trusted)) => {
                loaded += 1;
                extras.trusted = trusted;
                parse_filter_text(&rules, group_category(group_id), &mut map, &mut exceptions, &mut url_block, &mut url_allow, extras);
            }
            None => missing.push(id),
        }
    }
    let mut unavailable = Vec::new();
    if !missing.is_empty() {
        let mut from_db: HashSet<i64> = HashSet::new();
        let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
            | rusqlite::OpenFlags::SQLITE_OPEN_URI
            | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
        if let Ok(conn) = rusqlite::Connection::open_with_flags(FILTER_DB, flags) {
            if let Ok(mut stmt) = conn.prepare(
                "SELECT f.filter_id, f.group_id, f.is_trusted, r.rules_text
                 FROM filter f JOIN rules_list r ON r.filter_id = f.filter_id
                 WHERE r.rules_text IS NOT NULL AND f.filter_id = ?1",
            ) {
                for &id in &missing {
                    let row = stmt.query_row([id], |row| {
                        Ok((row.get::<_, i64>(1)?, row.get::<_, i64>(2).unwrap_or(0), row.get::<_, String>(3)?))
                    });
                    if let Ok((group_id, trusted, rules)) = row {
                        loaded += 1;
                        from_db.insert(id);
                        extras.trusted = trusted != 0;
                        parse_filter_text(&rules, group_category(group_id), &mut map, &mut exceptions, &mut url_block, &mut url_allow, extras);
                    }
                }
            }
        }
        unavailable = missing.into_iter().filter(|id| !from_db.contains(id)).collect();
    }
    if loaded == 0 {
        return Err("the filter lists have not been downloaded yet".to_string());
    }
    Ok((map, exceptions, url_block, url_allow, unavailable))
}

fn parse_filter_text(
    text: &str,
    category: u8,
    map: &mut HashMap<String, u8>,
    exceptions: &mut HashSet<String>,
    url_block: &mut UrlRuleMap,
    url_allow: &mut UrlAllowMap,
    extras: &mut ParseExtras,
) {
    // Page-level rules (element hiding, scriptlets, $elemhide exceptions,
    // $popup targets) go to the cosmetic index. DNS and security lists have
    // none worth applying in pages.
    if category != 4 && category != 5 {
        extras.cosmetic.add_text(text, category, extras.trusted);
    }
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty()
            || l.starts_with('!')
            || l.starts_with('[')
            || l.contains("##")
            || l.contains("#@#")
            || l.contains("#$#")
            || l.contains("#?#")
            || l.contains("#%#")
            || l.contains("$$")
        {
            continue;
        }
        if let Some(rest) = l.strip_prefix("@@") {
            if let Some(d) = exception_rule_domain(rest) {
                exceptions.insert(d);
            } else if let Some(d) = document_exception_domain(rest) {
                // `@@||site^$document`: the site is fully trusted.
                exceptions.insert(d);
            } else if let Some((h, path)) = exception_url_rule(rest) {
                url_allow.entry(h).or_default().push(path);
            } else if let Some((h, rule)) = parse_scoped_rule(rest, true, category) {
                // `@@||cdn.example/lib.js$domain=site.example`: an exception
                // for particular sites or resource types.
                extras.redirects.entry(h).or_default().push(rule);
            }
            continue;
        }
        let modifiers: Vec<String> = l
            .split_once('$')
            .map(|(_, m)| m.split(',').map(|p| p.trim().to_ascii_lowercase()).collect())
            .unwrap_or_default();
        // `$popup` only applies to pop-up windows opened to that address; it
        // is enforced in pages (runtime.js) and by the extension, never as a
        // block of the site itself.
        if modifiers.iter().any(|m| m == "popup") {
            continue;
        }
        // Redirects and rules limited to particular sites, types or
        // first-party requests are checked per request.
        let scoped = modifiers.iter().any(|m| {
            m.starts_with("redirect=")
                || m.starts_with("redirect-rule=")
                || m.starts_with("domain=")
                || m.starts_with("from=")
                || (m.starts_with('~') && m != "~third-party")
                || m == "~third-party"
                || m == "1p"
                || m == "first-party"
        });
        if scoped {
            if let Some((h, rule)) = parse_scoped_rule(l, false, category) {
                extras.redirects.entry(h).or_default().push(rule);
            }
            continue;
        }
        if modifiers.iter().any(|m| m == "third-party" || m == "3p") {
            // Blocked only when another site loads it: visiting the site
            // itself must keep working.
            let without: Vec<&str> = modifiers
                .iter()
                .map(|m| m.as_str())
                .filter(|m| *m != "third-party" && *m != "3p")
                .collect();
            let pattern = l.split_once('$').map(|(p, _)| p).unwrap_or(l);
            let rebuilt = if without.is_empty() {
                pattern.to_string()
            } else {
                format!("{pattern}${}", without.join(","))
            };
            if let Some(d) = block_rule_domain(&rebuilt) {
                match extras.third_party.get(&d) {
                    Some(&existing) if existing <= category => {}
                    _ => {
                        extras.third_party.insert(d, category);
                    }
                }
            } else if let Some((h, path)) = block_url_rule(&rebuilt) {
                url_block.entry(h).or_default().push((path, category));
            }
            continue;
        }
        if let Some(d) = block_rule_domain(l) {
            match map.get(&d) {
                Some(&existing) if existing <= category => {}
                _ => {
                    map.insert(d, category);
                }
            }
        } else if let Some((h, path)) = block_url_rule(l) {
            url_block.entry(h).or_default().push((path, category));
        }
    }
}

fn type_dests(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "script" => &["script"],
        "image" => &["image"],
        "stylesheet" | "css" => &["style"],
        "subdocument" | "frame" => &["iframe", "frame"],
        "media" => &["video", "audio", "track"],
        "xmlhttprequest" | "xhr" => &["empty"],
        "font" => &["font"],
        "object" => &["object", "embed"],
        "document" | "doc" => &["document"],
        "ping" | "beacon" => &["empty"],
        "websocket" => &["websocket"],
        "other" => &["empty", "manifest", "worker", "sharedworker", "serviceworker"],
        _ => return None,
    })
}

/// Parse `||host[/path]$modifiers` into a per-request rule. Rules whose
/// pattern needs a full URL matcher or that use modifiers CleanNet does not
/// implement are skipped (never widened into broader blocks).
fn parse_scoped_rule(rule: &str, exception: bool, category: u8) -> Option<(String, RedirectRule)> {
    let (pattern, mods) = rule.rsplit_once('$')?;
    let rest = pattern.strip_prefix("||")?;
    let host_end = rest.find(['/', '^']).unwrap_or(rest.len());
    let host = normalize_domain(&rest[..host_end])?;
    let mut path = rest[host_end..].trim_start_matches('^');
    path = path.trim_end_matches('|').trim_end_matches('*').trim_end_matches('^');
    if path.contains(['*', '^', '|', ' ']) || rest[..host_end].contains('*') {
        return None;
    }
    let path = path.to_ascii_lowercase();
    let mut out = RedirectRule {
        path,
        action: if exception { ScopedAction::Allow } else { ScopedAction::Block },
        category,
        dests: Vec::new(),
        not_dests: Vec::new(),
        domains: Vec::new(),
        not_domains: Vec::new(),
        third_party: None,
        important: false,
    };
    for m in mods.split(',') {
        let m = m.trim().to_ascii_lowercase();
        if m.is_empty() {
            continue;
        }
        if let Some(list) = m.strip_prefix("domain=").or_else(|| m.strip_prefix("from=")) {
            for d in list.split('|') {
                let (neg, d) = match d.strip_prefix('~') {
                    Some(d) => (true, d),
                    None => (false, d),
                };
                // `example.*` and regex domains need a matcher CleanNet lacks.
                if d.ends_with(".*") || d.starts_with('/') {
                    return None;
                }
                let d = normalize_domain(d)?;
                if neg {
                    out.not_domains.push(d);
                } else {
                    out.domains.push(d);
                }
            }
            continue;
        }
        if let Some(r) = m.strip_prefix("redirect=").or_else(|| m.strip_prefix("redirect-rule=")) {
            if exception {
                return None; // `@@...$redirect` disables redirects: not supported
            }
            let name = r.split(':').next().unwrap_or("").to_string();
            crate::redirects::resource(&name)?;
            out.action = ScopedAction::Redirect { resource: name, only_if_blocked: m.starts_with("redirect-rule=") };
            continue;
        }
        match m.as_str() {
            "third-party" | "3p" => out.third_party = Some(true),
            "~third-party" | "1p" | "first-party" | "~3p" => out.third_party = Some(false),
            "important" => out.important = true,
            "match-case" | "all" => {}
            _ => {
                if let Some(t) = m.strip_prefix('~').and_then(type_dests) {
                    out.not_dests.extend_from_slice(t);
                } else if let Some(t) = type_dests(&m) {
                    out.dests.extend_from_slice(t);
                } else {
                    return None;
                }
            }
        }
    }
    // A plain block of a whole host on every site belongs in the domain map,
    // which handles it already; only conditional rules are kept here.
    if out.action == ScopedAction::Block
        && out.path.is_empty()
        && out.domains.is_empty()
        && out.not_domains.is_empty()
        && out.dests.is_empty()
        && out.not_dests.is_empty()
        && out.third_party.is_none()
    {
        return None;
    }
    Some((host, out))
}

/// `||example.com^$document` (an exception for the whole site).
fn document_exception_domain(rule: &str) -> Option<String> {
    let (pattern, mods) = rule.split_once('$')?;
    let mods: Vec<String> = mods.split(',').map(|m| m.trim().to_ascii_lowercase()).collect();
    if !mods.iter().any(|m| m == "document" || m == "doc") {
        return None;
    }
    if mods.iter().any(|m| m.contains('=')) {
        return None;
    }
    exception_rule_domain(pattern)
}

fn parse_host_path_prefix(body: &str) -> Option<(String, String)> {
    let (host_part, path_part) = body.split_once('/')?;
    let host = normalize_domain(host_part.trim_end_matches('^').trim())?;
    let clean_path = path_part
        .trim_end_matches('*')
        .trim_end_matches('^')
        .trim_end_matches('|');
    if clean_path.is_empty() || clean_path.contains('*') || clean_path.contains(' ') {
        return None;
    }
    Some((host, format!("/{clean_path}").to_ascii_lowercase()))
}

fn block_url_rule(rule: &str) -> Option<(String, String)> {
    let r = rule.trim();
    let rest = r.strip_prefix("||")?;
    let (body, modifiers) = match rest.split_once('$') {
        Some((body, mods)) => (body, Some(mods)),
        None => (rest, None),
    };
    if let Some(mods) = modifiers {
        if !safe_blocking_modifiers(mods) {
            return None;
        }
    }
    if body.contains('?') || body.contains('#') {
        return None;
    }
    parse_host_path_prefix(body)
}

fn exception_url_rule(rule: &str) -> Option<(String, String)> {
    let r = rule.trim();
    let r = r.strip_prefix("@@").unwrap_or(r);
    let rest = r.strip_prefix("||")?;
    if rest.contains('$') || rest.contains('?') || rest.contains('#') {
        return None;
    }
    parse_host_path_prefix(rest)
}

fn safe_blocking_modifiers(mods: &str) -> bool {
    // Resource-type and third-party conditions still describe a blocking
    // rule. Anything that transforms/redirects requests, scopes a rule to
    // particular sites, or negates it must not become a global domain block.
    const ALLOWED: &[&str] = &[
        "script",
        "image",
        "stylesheet",
        "xmlhttprequest",
        "subdocument",
        "object",
        "media",
        "font",
        "websocket",
        "webrtc",
        "document",
        "important",
        "all",
        "match-case",
    ];
    mods.split(',').all(|part| {
        let p = part.trim().to_ascii_lowercase();
        !p.is_empty()
            && !p.contains('=')
            && !p.starts_with('~')
            && ALLOWED.contains(&p.as_str())
    })
}

fn block_rule_domain(rule: &str) -> Option<String> {
    let r = rule.trim();
    if r.is_empty() || r.starts_with('!') || r.starts_with('[') {
        return None;
    }
    if let Some(rest) = r.strip_prefix("||") {
        let (body, modifiers) = match rest.split_once('$') {
            Some((body, mods)) => (body, Some(mods)),
            None => (rest, None),
        };
        // Domain-only rule: no path, wildcard, query, anchor or comment.
        if body.contains('/')
            || body.contains('?')
            || body.contains('|')
            || body.contains('#')
            || body.contains('*')
            || body.contains(' ')
        {
            return None;
        }
        if let Some(mods) = modifiers {
            if !safe_blocking_modifiers(mods) {
                return None;
            }
        }
        return normalize_domain(body.trim_end_matches('^').trim());
    }
    // URL/path rules are too broad to turn into a whole-domain block.
    if r.starts_with("|http://")
        || r.starts_with("|https://")
        || r.starts_with("http://")
        || r.starts_with("https://")
    {
        return None;
    }
    // Hosts files: "0.0.0.0 ads.example", tabs and IPv6 sinks too.
    let mut words = r.split_whitespace();
    if let (Some(ip), Some(token)) = (words.next(), words.next()) {
        if matches!(ip, "0.0.0.0" | "127.0.0.1" | "::" | "::1" | "0") {
            if token.parse::<std::net::IpAddr>().is_ok() || matches!(token, "localhost" | "localhost.localdomain" | "local" | "broadcasthost") {
                return None;
            }
            return normalize_domain(token);
        }
    }
    // Wildcard domain lists: "*.ads.example".
    if let Some(rest) = r.strip_prefix("*.") {
        if !rest.contains(['*', '/', '$', '^', '|', ' ']) {
            return normalize_domain(rest);
        }
    }
    if r.contains('$')
        || r.contains('/')
        || r.contains('^')
        || r.contains('|')
        || r.contains(' ')
    {
        return None;
    }
    normalize_domain(r)
}

fn exception_rule_domain(rule: &str) -> Option<String> {
    let r = rule.trim();
    let rest = r.strip_prefix("||")?;
    if rest.contains('$')
        || rest.contains('/')
        || rest.contains('?')
        || rest.contains('|')
        || rest.contains('*')
        || rest.contains(' ')
    {
        return None;
    }
    normalize_domain(rest.trim_end_matches('^').trim())
}

fn normalize_domain(raw: &str) -> Option<String> {
    let mut host = raw.trim().trim_start_matches('.').trim_end_matches('.').to_ascii_lowercase();
    if let Some((_, rest)) = host.split_once(':') {
        if rest.chars().all(|c| c.is_ascii_digit()) {
            host = host.split(':').next().unwrap_or("").to_string();
        }
    }
    if host.len() < 4 || host.len() > 253 || !host.contains('.') {
        return None;
    }
    if host.contains('*')
        || host.contains('/')
        || host.contains(':')
        || host.contains('^')
        || host.contains('$')
        || host.contains('|')
        || host.contains('?')
        || host.contains('#')
    {
        return None;
    }
    if !host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
    {
        return None;
    }
    if host.parse::<std::net::IpAddr>().is_ok() {
        return None;
    }
    let tld = host.rsplit('.').next().unwrap_or("");
    if tld.len() < 2 {
        return None;
    }
    Some(host)
}

fn spawn_listener(listener: TcpListener) {
    let _ = listener.set_nonblocking(true);
    std::thread::spawn(move || {
        while state().listening.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    // The listener is nonblocking so the accept loop can notice
                    // a port change; accepted sockets must be blocking for the
                    // request parser and the CONNECT tunnel.
                    let _ = stream.set_nonblocking(false);
                    if !state().running.load(Ordering::SeqCst) {
                        let _ = stream.shutdown(Shutdown::Both);
                        continue;
                    }
                    std::thread::spawn(move || {
                        let _ = handle_client(stream);
                    });
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(40));
                }
                Err(_) => break,
            }
        }
        drop(listener);
    });
}

pub fn rebind(preferred: u16) -> Result<Status, String> {
    let s = state();
    let want = if preferred < 1024 { DEFAULT_PORT } else { preferred };
    if !s.running.load(Ordering::SeqCst) || !s.listening.load(Ordering::SeqCst) {
        // Do not open a listener while protection is off; start() binds it.
        s.port.store(want, Ordering::SeqCst);
        return Ok(status());
    }
    let current = s.port.load(Ordering::SeqCst);
    if s.listening.load(Ordering::SeqCst) && want == current {
        return Ok(status());
    }
    // Bind the new port before closing the old one so a failure leaves the
    // working proxy untouched.
    let listener = TcpListener::bind(("127.0.0.1", want))
        .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))
        .map_err(|e| format!("could not bind the local proxy: {e}"))?;
    let actual = listener.local_addr().map_err(|e| e.to_string())?.port();
    s.listening.store(false, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(180));
    s.port.store(actual, Ordering::SeqCst);
    s.listening.store(true, Ordering::SeqCst);
    spawn_listener(listener);
    if s.system_proxy.load(Ordering::SeqCst) {
        apply_system_proxy(actual)?;
    }
    Ok(status())
}

fn handle_client(mut client: TcpStream) -> std::io::Result<()> {
    let started_ms = now_millis();
    client.set_read_timeout(Some(Duration::from_secs(20)))?;
    client.set_write_timeout(Some(Duration::from_secs(20)))?;
    let mut buf: Vec<u8> = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let header_end;
    loop {
        let n = client.read(&mut chunk)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_header_end(&buf) {
            header_end = pos;
            break;
        }
        if buf.len() > MAX_HEADER {
            return respond(&mut client, 431, "Request Header Fields Too Large");
        }
    }

    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return respond(&mut client, 400, "Bad Request");
    }
    let method = parts[0].to_ascii_uppercase();
    let target = parts[1];
    let mut headers: HashMap<String, String> = HashMap::new();
    let mut header_list: Vec<(String, String)> = Vec::new();
    for line in lines {
        if let Some((key, value)) = line.split_once(':') {
            let value = value.trim().to_string();
            // The map serves lookups (Host, Content-Length); the ordered list
            // preserves duplicate header fields and the browser's own name
            // case when forwarding (see `build_forwarded_request`).
            headers.insert(key.trim().to_ascii_lowercase(), value.clone());
            header_list.push((key.trim().to_string(), value));
        }
    }

    let is_connect = method == "CONNECT";
    let (host, host_port) = if is_connect {
        (host_of_authority(target), target.to_string())
    } else if target.starts_with("http://") {
        let rest = &target[7..];
        let authority = rest.split('/').next().unwrap_or(rest);
        (host_of_authority(authority), authority.to_string())
    } else {
        let host_header = headers.get("host").cloned().unwrap_or_default();
        (host_of_authority(&host_header), host_header.clone())
    };
    let host_clean = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string();
    if host_clean.is_empty() {
        return respond(&mut client, 400, "Missing Host");
    }

    // Requests addressed to CleanNet itself (the extension's local API).
    // Anything else aimed at our own loopback port would loop forever.
    if !is_connect && is_loopback_host(&host_clean.to_ascii_lowercase()) {
        let own_port = state().port.load(Ordering::SeqCst);
        let (_, req_port) = split_authority(&host_port, 80);
        if req_port == own_port {
            let path_only = if target.starts_with("http://") {
                strip_scheme_authority(target)
            } else {
                target.to_string()
            };
            if path_only.starts_with("/cleannet/") {
                let mut body = buf[header_end + 4..].to_vec();
                let want = headers
                    .get("content-length")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(0)
                    .min(64 * 1024);
                let mut tmp = [0u8; 4096];
                while body.len() < want {
                    let n = client.read(&mut tmp)?;
                    if n == 0 {
                        break;
                    }
                    body.extend_from_slice(&tmp[..n]);
                }
                body.truncate(want);
                return handle_local_api(&mut client, &method, &path_only, &headers, &body);
            }
            return respond(&mut client, 404, "Not Found");
        }
    }

    let app = client_app_name(&client);
    let request_url = if is_connect {
        format!("https://{host_port}/")
    } else if target.starts_with("http://") {
        target.to_string()
    } else {
        format!("http://{host_port}{target}")
    };
    bump_request(&app);
    let category = if is_connect {
        if state().https_filtering.load(Ordering::SeqCst) {
            classify(&host_clean)
        } else {
            None
        }
    } else {
        classify(&host_clean)
    };
    if let Some(cat) = category {
        if is_connect {
            let (_, up_port) = split_authority(&host_port, 443);
            if up_port == 443 && host_clean.parse::<std::net::IpAddr>().is_err() && decrypts_host(&host_clean) && trusts_our_ca(&headers, &app, &host_clean) {
                // Answer the blocked site's requests locally with stand-ins.
                return handle_blocked_tls(client, host_clean, cat, app);
            }
        }
        bump_blocked(cat, &app, &host_clean);
        push_recent(&host_clean, cat, &app);
        record_har(&method, &request_url, 403, &header_list, &[], 0, started_ms, &app, &host_clean);
        if !is_connect {
            let ctx = crate::page::request_ctx(&headers, &host_clean, &method);
            let response = blocked_response(&ctx, &host_clean, cat, None, false);
            client.write_all(&response)?;
            let _ = client.flush();
            let _ = client.shutdown(Shutdown::Both);
            return Ok(());
        }
        return respond(&mut client, 403, "Blocked by CleanNet");
    }

    if is_connect {
        let (up_host, up_port) = split_authority(&host_port, 443);
        let s = state();
        let should_decrypt = s.https_filtering.load(Ordering::SeqCst)
            && s.https_decrypt.load(Ordering::SeqCst)
            && up_port == 443
            && host_clean.parse::<std::net::IpAddr>().is_err()
            && !is_allowlisted(&host_clean)
            && trusts_our_ca(&headers, &app, &host_clean)
            && crate::certs::is_ca_installed();
        if should_decrypt {
            return handle_https_mitm(
                client,
                up_host,
                up_port,
                host_clean,
                app,
                started_ms,
                request_url,
                header_list,
            );
        }
        let mut upstream = match connect_upstream(&up_host, up_port) {
            Ok(s) => s,
            Err(_) => {
                record_har(&method, &request_url, 502, &header_list, &[], 0, started_ms, &app, &host_clean);
                return respond(&mut client, 502, "Bad Gateway");
            }
        };
        client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")?;
        client.flush()?;
        record_har(&method, &request_url, 200, &header_list, &[], 0, started_ms, &app, &host_clean);
        // A tunnel is long-lived: an idle HTTPS/HTTP2/WebSocket connection can
        // legitimately stay quiet for minutes. The request-parsing timeouts
        // must not follow the sockets into the tunnel.
        let _ = client.set_read_timeout(None);
        let _ = client.set_write_timeout(None);
        let _ = upstream.set_read_timeout(None);
        let _ = upstream.set_write_timeout(None);
        let mut client_reader = client.try_clone()?;
        let mut upstream_writer = upstream.try_clone()?;
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut client_reader, &mut upstream_writer);
            let _ = upstream_writer.shutdown(Shutdown::Write);
        });
        let _ = std::io::copy(&mut upstream, &mut client);
        let _ = client.shutdown(Shutdown::Both);
        return Ok(());
    }

    let (up_host, up_port, mut path) = if target.starts_with("http://") {
        let rest = &target[7..];
        let (authority, path) = match rest.find('/') {
            Some(pos) => (&rest[..pos], &rest[pos..]),
            None => (rest, "/"),
        };
        let (host, port) = split_authority(authority, 80);
        (host, port, path.to_string())
    } else if target.starts_with('/') {
        let (host, port) = split_authority(&host_port, 80);
        (host, port, target.to_string())
    } else {
        return respond(&mut client, 501, "Not Implemented");
    };
    // The shared page stylesheet linked from injected pages.
    if let Some(response) = (method == "GET").then(|| local_page_file(&path, &host_clean, "http", false)).flatten() {
        client.write_all(&response)?;
        let _ = client.flush();
        return Ok(());
    }
    let http_ctx = crate::page::request_ctx(&headers, &host_clean, &method);
    if let Some(blocked) = filter_request_target(&host_clean, &mut path, &http_ctx) {
        let cat = blocked.category;
        bump_blocked(cat, &app, &host_clean);
        push_recent(&host_clean, cat, &app);
        record_har(&method, &request_url, 403, &header_list, &[], 0, started_ms, &app, &host_clean);
        let response = blocked_response(&http_ctx, &host_clean, cat, blocked.resource.as_deref(), false);
        client.write_all(&response)?;
        let _ = client.flush();
        let _ = client.shutdown(Shutdown::Both);
        return Ok(());
    }

    let mut upstream = match connect_upstream(&up_host, up_port) {
        Ok(s) => s,
        Err(_) => {
            record_har(&method, &request_url, 502, &header_list, &[], 0, started_ms, &app, &host_clean);
            return respond(&mut client, 502, "Bad Gateway");
        }
    };
    // Plain-HTTP pages get the same page rules as decrypted HTTPS pages.
    let injection = wants_injection(&host_clean, &http_ctx);
    if injection.is_some() {
        for (k, v) in header_list.iter_mut() {
            if k.eq_ignore_ascii_case("accept-encoding") {
                *v = "identity".to_string();
            }
        }
    }
    let request = build_forwarded_request(&method, &path, &header_list, false, false);
    if upstream.write_all(&request).is_err() {
        record_har(&method, &request_url, 502, &header_list, &[], 0, started_ms, &app, &host_clean);
        return respond(&mut client, 502, "Bad Gateway");
    }
    let _ = upstream.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = client.set_write_timeout(Some(Duration::from_secs(60)));
    let body_start = header_end + 4;
    if body_start < buf.len() {
        upstream.write_all(&buf[body_start..])?;
    }
    let content_len = headers
        .get("content-length")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let already = buf.len().saturating_sub(body_start) as u64;
    if content_len > already {
        let mut remaining = content_len - already;
        let mut tmp = [0u8; 8192];
        while remaining > 0 {
            let n = client.read(&mut tmp)?;
            if n == 0 {
                break;
            }
            upstream.write_all(&tmp[..n])?;
            remaining = remaining.saturating_sub(n as u64);
        }
    }
    if let Some(entry) = injection {
        let mut carry = Vec::new();
        let Some((head_bytes, leftover)) = read_http_head(&mut upstream, &mut carry)? else {
            return respond(&mut client, 502, "Bad Gateway");
        };
        let (status, resp_headers) = parse_response_head_slice(&head_bytes).unwrap_or((200, Vec::new()));
        let no_body = method == "HEAD" || (100..200).contains(&status) || status == 204 || status == 304;
        let chunked = resp_headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked"));
        let len = resp_headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, v)| v.parse::<u64>().ok());
        let bytes = if status == 200 && !no_body && is_html_response(&resp_headers) {
            let inj = &entry.injection;
            let (html, ext) = page_injection(inj, "http", &host_clean, &path, &http_ctx);
            let ext_ref = ext.as_ref().map(|(n, u)| (n.as_str(), u.as_str()));
            client.write_all(&rewrite_injected_head(&head_bytes, html.len(), inj, &host_clean, "http", ext_ref))?;
            forward_with_injection(&mut upstream, &mut client, &leftover, if chunked { None } else { len }, chunked, &mut carry, &html)?.0
        } else {
            client.write_all(&head_bytes)?;
            client.write_all(b"\r\n\r\n")?;
            if no_body {
                0
            } else {
                forward_http_body(&mut upstream, &mut client, &leftover, if chunked { None } else { len }, chunked, &mut carry)?.0
            }
        };
        let _ = client.flush();
        record_har(&method, &request_url, status, &header_list, &resp_headers, bytes, started_ms, &app, &up_host);
        return Ok(());
    }
    // Stream the response straight through instead of buffering it whole:
    // a large download through the proxy must not grow memory with its size.
    let mut response_status: u16 = 0;
    let mut response_headers: Vec<(String, String)> = Vec::new();
    let mut response_bytes: u64 = 0;
    let mut head_buf: Vec<u8> = Vec::new();
    let mut tmp = [0u8; 16384];
    loop {
        match upstream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                response_bytes += n as u64;
                if response_status == 0 && head_buf.len() < MAX_HEADER {
                    head_buf.extend_from_slice(&tmp[..n]);
                    if let Some((status, parsed_headers)) = parse_response_head(&head_buf) {
                        response_status = status;
                        response_headers = parsed_headers;
                    }
                }
                if client.write_all(&tmp[..n]).is_err() {
                    break;
                }
            }
            Err(err)
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.kind() == std::io::ErrorKind::TimedOut =>
            {
                break;
            }
            Err(_) => break,
        }
    }
    record_har(
        &method,
        &request_url,
        response_status,
        &header_list,
        &response_headers,
        response_bytes,
        started_ms,
        &app,
        &up_host,
    );
    let _ = client.flush();
    Ok(())
}

#[derive(Debug)]
struct ConnectCertResolver {
    fallback_host: String,
}

impl rustls::server::ResolvesServerCert for ConnectCertResolver {
    fn resolve(&self, client_hello: rustls::server::ClientHello<'_>) -> Option<Arc<rustls::sign::CertifiedKey>> {
        let host = client_hello
            .server_name()
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.fallback_host);
        crate::certs::leaf_certified_key(host).ok()
    }
}

fn upstream_tls_config() -> Arc<rustls::ClientConfig> {
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    Arc::clone(CONFIG.get_or_init(|| {
        crate::certs::install_tls_provider();
        let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let mut cfg = rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
        Arc::new(cfg)
    }))
}

fn server_tls_config(fallback_host: &str) -> Arc<rustls::ServerConfig> {
    let mut cfg = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(ConnectCertResolver {
            fallback_host: fallback_host.to_string(),
        }));
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    Arc::new(cfg)
}

#[allow(clippy::too_many_arguments)]
fn handle_https_mitm(
    mut client: TcpStream,
    up_host: String,
    up_port: u16,
    host_clean: String,
    app: String,
    started_ms: u64,
    connect_url: String,
    connect_headers: Vec<(String, String)>,
) -> std::io::Result<()> {
    crate::certs::install_tls_provider();
    let server_name = match rustls_pki_types::ServerName::try_from(host_clean.clone()) {
        Ok(name) => name,
        Err(_) => return respond(&mut client, 400, "Invalid Host"),
    };
    let mut upstream = match connect_upstream(&up_host, up_port) {
        Ok(s) => s,
        Err(_) => {
            record_har(&"CONNECT", &connect_url, 502, &connect_headers, &[], 0, started_ms, &app, &host_clean);
            return respond(&mut client, 502, "Bad Gateway");
        }
    };
    let mut up_conn = match rustls::ClientConnection::new(upstream_tls_config(), server_name) {
        Ok(c) => c,
        Err(_) => return respond(&mut client, 502, "TLS Setup Failed"),
    };
    while up_conn.is_handshaking() {
        if up_conn.complete_io(&mut upstream).is_err() {
            record_har(&"CONNECT", &connect_url, 502, &connect_headers, &[], 0, started_ms, &app, &host_clean);
            return respond(&mut client, 502, "Upstream TLS Handshake Failed");
        }
    }

    client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")?;
    client.flush()?;

    let mut down_conn = match rustls::ServerConnection::new(server_tls_config(&host_clean)) {
        Ok(c) => c,
        Err(_) => return Ok(()),
    };
    if !accept_client_tls(&mut down_conn, &mut client, &app, &host_clean) {
        return Ok(());
    }

    let _ = client.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = client.set_write_timeout(Some(Duration::from_secs(60)));
    let _ = upstream.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = upstream.set_write_timeout(Some(Duration::from_secs(60)));

    let mut down_tls = rustls::StreamOwned::new(down_conn, client);
    let mut up_tls = rustls::StreamOwned::new(up_conn, upstream);
    let mut down_carry: Vec<u8> = Vec::new();
    let mut up_carry: Vec<u8> = Vec::new();

    loop {
        let req_started = now_millis();
        let Some((head_bytes, leftover)) = read_http_head(&mut down_tls, &mut down_carry)? else {
            break;
        };
        let head = String::from_utf8_lossy(&head_bytes).to_string();
        let mut lines = head.split("\r\n");
        let request_line = lines.next().unwrap_or("");
        let parts: Vec<&str> = request_line.split_whitespace().collect();
        if parts.len() < 2 {
            let _ = respond_stream(&mut down_tls, 400, "Bad Request");
            break;
        }
        let method = parts[0].to_ascii_uppercase();
        let raw_target = parts[1];
        let mut path = strip_scheme_authority(raw_target);
        let mut headers: HashMap<String, String> = HashMap::new();
        let mut header_list: Vec<(String, String)> = Vec::new();
        for line in lines {
            if let Some((key, value)) = line.split_once(':') {
                let value = value.trim().to_string();
                headers.insert(key.trim().to_ascii_lowercase(), value.clone());
                header_list.push((key.trim().to_string(), value));
            }
        }
        let req_host = headers
            .get("host")
            .map(|h| host_of_authority(h))
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| host_clean.clone());
        let req_url = format!("https://{req_host}{path}");
        bump_request(&app);

        // The shared generic stylesheet referenced by injected pages.
        if let Some(response) = (method == "GET").then(|| local_page_file(&path, &req_host, "https", true)).flatten() {
            if down_tls.write_all(&response).is_err() {
                break;
            }
            let _ = down_tls.flush();
            if !leftover.is_empty() {
                down_carry.splice(0..0, leftover);
            }
            continue;
        }

        let ctx = crate::page::request_ctx(&headers, &req_host, &method);
        if let Some(blocked) = filter_request_target(&req_host, &mut path, &ctx) {
            let cat = blocked.category;
            bump_blocked(cat, &app, &req_host);
            push_recent(&req_host, cat, &app);
            let has_body = headers.get("content-length").map(|v| v.trim() != "0").unwrap_or(false)
                || headers.contains_key("transfer-encoding");
            let keep = !has_body
                && !headers
                    .get("connection")
                    .map(|v| v.to_ascii_lowercase().contains("close"))
                    .unwrap_or(false);
            let response = blocked_response(&ctx, &req_host, cat, blocked.resource.as_deref(), keep);
            let status = if response.starts_with(b"HTTP/1.1 200") { 200 } else { 403 };
            record_har(&method, &req_url, status, &header_list, &[], 0, req_started, &app, &req_host);
            if response.is_empty() {
                break; // close without an answer: a network error in the page
            }
            if down_tls.write_all(&response).is_err() {
                break;
            }
            let _ = down_tls.flush();
            if !keep {
                break;
            }
            if !leftover.is_empty() {
                down_carry.splice(0..0, leftover);
            }
            continue;
        }

        // Pages get the cosmetic rules, scriptlets and popup guard injected.
        // Ask for an uncompressed document so it can be edited in flight.
        let injection = wants_injection(&req_host, &ctx);
        if injection.is_some() {
            for (k, v) in header_list.iter_mut() {
                if k.eq_ignore_ascii_case("accept-encoding") {
                    *v = "identity".to_string();
                }
            }
        }

        let is_upgrade = headers
            .get("upgrade")
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
            || headers
                .get("connection")
                .map(|v| v.to_ascii_lowercase().contains("upgrade"))
                .unwrap_or(false);
        let client_wants_close = headers
            .get("connection")
            .map(|v| v.to_ascii_lowercase().contains("close"))
            .unwrap_or(false);

        let forwarded = build_forwarded_request(&method, &path, &header_list, !client_wants_close, is_upgrade);
        if up_tls.write_all(&forwarded).is_err() {
            record_har(&method, &req_url, 502, &header_list, &[], 0, req_started, &app, &req_host);
            let _ = respond_stream(&mut down_tls, 502, "Bad Gateway");
            break;
        }

        let req_chunked = headers
            .get("transfer-encoding")
            .map(|v| v.to_ascii_lowercase().contains("chunked"))
            .unwrap_or(false);
        let req_len = headers
            .get("content-length")
            .and_then(|v| v.parse::<u64>().ok());
        if req_chunked || req_len.unwrap_or(0) > 0 {
            let _ = forward_http_body(&mut down_tls, &mut up_tls, &leftover, req_len, req_chunked, &mut down_carry)?;
        } else if !leftover.is_empty() && is_upgrade {
            up_tls.write_all(&leftover)?;
        }
        up_tls.flush()?;

        if is_upgrade {
            return relay_tls_streams(down_tls, up_tls, &up_carry);
        }

        let Some((resp_head_bytes, resp_leftover)) = read_http_head(&mut up_tls, &mut up_carry)? else {
            break;
        };
        let (resp_status, resp_headers) = parse_response_head_slice(&resp_head_bytes).unwrap_or((200, Vec::new()));
        let no_body = method == "HEAD"
            || (100..200).contains(&resp_status)
            || resp_status == 204
            || resp_status == 304;
        let inject = injection
            .as_ref()
            .filter(|_| resp_status == 200 && !no_body && is_html_response(&resp_headers));
        if let Some(entry) = inject {
            let inj = &entry.injection;
            let (html, ext) = page_injection(inj, "https", &req_host, &path, &ctx);
            let ext_ref = ext.as_ref().map(|(n, u)| (n.as_str(), u.as_str()));
            let head = rewrite_injected_head(&resp_head_bytes, html.len(), inj, &req_host, "https", ext_ref);
            if down_tls.write_all(&head).is_err() {
                break;
            }
            let resp_chunked = resp_headers
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked"));
            let resp_len = resp_headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, v)| v.parse::<u64>().ok());
            let resp_close = resp_headers
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case("connection") && v.to_ascii_lowercase().contains("close"));
            let (bytes, eof_closed) = forward_with_injection(
                &mut up_tls,
                &mut down_tls,
                &resp_leftover,
                if resp_chunked { None } else { resp_len },
                resp_chunked,
                &mut up_carry,
                &html,
            )?;
            let _ = down_tls.flush();
            record_har(&method, &req_url, resp_status, &header_list, &resp_headers, bytes, req_started, &app, &req_host);
            if client_wants_close || resp_close || eof_closed || (!resp_chunked && resp_len.is_none()) {
                break;
            }
            continue;
        }
        // HTML a script fetched (not a page load) must not be stored: the
        // browser would later show that unfiltered copy as the page itself.
        let resp_head_bytes = if resp_status == 200
            && !ctx.is_document
            && resp_headers.iter().any(|(k, v)| {
                k.eq_ignore_ascii_case("content-type") && v.to_ascii_lowercase().contains("text/html")
            })
        {
            uncacheable_head(&resp_head_bytes)
        } else {
            resp_head_bytes
        };
        if down_tls.write_all(&resp_head_bytes).is_err() || down_tls.write_all(b"\r\n\r\n").is_err() {
            break;
        }

        let resp_chunked = resp_headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked"));
        let resp_len = resp_headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, v)| v.parse::<u64>().ok());
        let resp_close = resp_headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("connection") && v.to_ascii_lowercase().contains("close"));

        let (bytes, eof_closed) = if no_body {
            if !resp_leftover.is_empty() {
                up_carry.splice(0..0, resp_leftover);
            }
            (0u64, false)
        } else {
            forward_http_body(
                &mut up_tls,
                &mut down_tls,
                &resp_leftover,
                resp_len,
                resp_chunked,
                &mut up_carry,
            )?
        };
        let _ = down_tls.flush();
        record_har(
            &method,
            &req_url,
            resp_status,
            &header_list,
            &resp_headers,
            bytes,
            req_started,
            &app,
            &req_host,
        );
        if client_wants_close || resp_close || eof_closed {
            break;
        }
    }
    Ok(())
}

fn strip_scheme_authority(target: &str) -> String {
    if let Some(rest) = target
        .strip_prefix("https://")
        .or_else(|| target.strip_prefix("http://"))
    {
        return rest
            .find('/')
            .map(|pos| rest[pos..].to_string())
            .unwrap_or_else(|| "/".to_string());
    }
    if target.starts_with('/') {
        target.to_string()
    } else {
        format!("/{target}")
    }
}

fn read_http_head<R: Read>(
    stream: &mut R,
    carry: &mut Vec<u8>,
) -> std::io::Result<Option<(Vec<u8>, Vec<u8>)>> {
    let mut buf = std::mem::take(carry);
    let mut tmp = [0u8; 4096];
    loop {
        if let Some(end) = find_header_end(&buf) {
            let leftover = buf[end + 4..].to_vec();
            buf.truncate(end);
            return Ok(Some((buf, leftover)));
        }
        if buf.len() > MAX_HEADER {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "HTTP header too large",
            ));
        }
        match stream.read(&mut tmp) {
            Ok(0) => {
                if buf.is_empty() {
                    return Ok(None);
                }
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "truncated HTTP header",
                ));
            }
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
            Err(err)
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.kind() == std::io::ErrorKind::TimedOut =>
            {
                if buf.is_empty() {
                    return Ok(None);
                }
                return Err(err);
            }
            Err(err) => return Err(err),
        }
    }
}

fn parse_response_head_slice(head_bytes: &[u8]) -> Option<(u16, Vec<(String, String)>)> {
    let text = String::from_utf8_lossy(head_bytes);
    let mut lines = text.split("\r\n");
    let status = lines.next()?.split_whitespace().nth(1)?.parse::<u16>().ok()?;
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_string(), value.trim().to_string()))
        .collect();
    Some((status, headers))
}

fn read_line_crlf<R: Read>(
    reader: &mut R,
    buf: &mut Vec<u8>,
) -> std::io::Result<Option<String>> {
    let mut byte = [0u8; 1];
    loop {
        if let Some(pos) = buf.windows(2).position(|w| w == b"\r\n") {
            let line = String::from_utf8_lossy(&buf[..pos]).to_string();
            buf.drain(..pos + 2);
            return Ok(Some(line));
        }
        if buf.len() > 8192 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "chunk header too large",
            ));
        }
        match reader.read(&mut byte) {
            Ok(0) => return Ok(None),
            Ok(n) => buf.extend_from_slice(&byte[..n]),
            Err(err) => return Err(err),
        }
    }
}

fn forward_http_body<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    initial: &[u8],
    content_len: Option<u64>,
    is_chunked: bool,
    carry_out: &mut Vec<u8>,
) -> std::io::Result<(u64, bool)> {
    if is_chunked {
        let mut buf = initial.to_vec();
        let mut total = 0u64;
        loop {
            let Some(size_line) = read_line_crlf(reader, &mut buf)? else {
                return Ok((total, true));
            };
            writer.write_all(size_line.as_bytes())?;
            writer.write_all(b"\r\n")?;
            let hex_part = size_line.split(';').next().unwrap_or("").trim();
            let chunk_size = usize::from_str_radix(hex_part, 16).map_err(|_| {
                std::io::Error::new(std::io::ErrorKind::InvalidData, "invalid chunk size")
            })?;
            if chunk_size == 0 {
                // Forward trailing headers up to the empty line.
                loop {
                    let Some(trailer) = read_line_crlf(reader, &mut buf)? else {
                        return Ok((total, true));
                    };
                    writer.write_all(trailer.as_bytes())?;
                    writer.write_all(b"\r\n")?;
                    if trailer.is_empty() {
                        break;
                    }
                }
                *carry_out = buf;
                return Ok((total, false));
            }
            let need_with_crlf = chunk_size + 2;
            while buf.len() < need_with_crlf {
                let mut tmp = [0u8; 16384];
                let n = reader.read(&mut tmp)?;
                if n == 0 {
                    if !buf.is_empty() {
                        writer.write_all(&buf)?;
                        total += buf.len() as u64;
                    }
                    return Ok((total, true));
                }
                buf.extend_from_slice(&tmp[..n]);
            }
            writer.write_all(&buf[..need_with_crlf])?;
            total += chunk_size as u64;
            buf.drain(..need_with_crlf);
        }
    }

    if let Some(len) = content_len {
        let mut total = 0u64;
        let from_initial = initial.len().min(len as usize);
        if from_initial > 0 {
            writer.write_all(&initial[..from_initial])?;
            total += from_initial as u64;
        }
        if initial.len() > from_initial {
            *carry_out = initial[from_initial..].to_vec();
        }
        let mut remaining = len - total;
        let mut tmp = [0u8; 16384];
        while remaining > 0 {
            let take = tmp.len().min(remaining as usize);
            let n = reader.read(&mut tmp[..take])?;
            if n == 0 {
                return Ok((total, true));
            }
            writer.write_all(&tmp[..n])?;
            total += n as u64;
            remaining -= n as u64;
        }
        return Ok((total, false));
    }

    let mut total = 0u64;
    if !initial.is_empty() {
        writer.write_all(initial)?;
        total += initial.len() as u64;
    }
    let mut tmp = [0u8; 16384];
    loop {
        match reader.read(&mut tmp) {
            Ok(0) => return Ok((total, true)),
            Ok(n) => {
                writer.write_all(&tmp[..n])?;
                total += n as u64;
            }
            Err(err)
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.kind() == std::io::ErrorKind::TimedOut =>
            {
                return Ok((total, true));
            }
            Err(err) => return Err(err),
        }
    }
}

fn relay_tls_streams(
    mut down_tls: rustls::StreamOwned<rustls::ServerConnection, TcpStream>,
    mut up_tls: rustls::StreamOwned<rustls::ClientConnection, TcpStream>,
    up_initial: &[u8],
) -> std::io::Result<()> {
    if !up_initial.is_empty() {
        down_tls.write_all(up_initial)?;
        down_tls.flush()?;
    }
    let _ = down_tls.sock.set_nonblocking(true);
    let _ = up_tls.sock.set_nonblocking(true);
    let mut buf = [0u8; 16384];
    loop {
        let mut progressed = false;
        match down_tls.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let _ = up_tls.sock.set_nonblocking(false);
                up_tls.write_all(&buf[..n])?;
                up_tls.flush()?;
                let _ = up_tls.sock.set_nonblocking(true);
                progressed = true;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => break,
        }
        match up_tls.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let _ = down_tls.sock.set_nonblocking(false);
                down_tls.write_all(&buf[..n])?;
                down_tls.flush()?;
                let _ = down_tls.sock.set_nonblocking(true);
                progressed = true;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => break,
        }
        if !progressed {
            std::thread::sleep(Duration::from_millis(8));
        }
    }
    Ok(())
}

fn filter_request_target(host_clean: &str, path: &mut String, ctx: &crate::page::ReqCtx) -> Option<Blocked> {
    // "Don't filter this site": requests made by an allowlisted page are not
    // filtered, as in AdGuard. User/Parental block rules still apply.
    if let Some(page) = ctx.page_host.as_deref() {
        if is_allowlisted(page) {
            let norm = normalize_domain(host_clean)?;
            if parental_hit(&norm) {
                return Some(Blocked { category: 6, resource: None });
            }
            if user_rule_hit(&norm) && !is_allowlisted(&norm) {
                return Some(Blocked { category: 1, resource: None });
            }
            return None;
        }
    }
    let lower = path.to_ascii_lowercase();
    let hit = scoped_lookup(host_clean, &lower, ctx);
    if let Some((category, _)) = hit.important_block {
        return Some(Blocked { category, resource: hit.stand_in() });
    }
    if hit.allow {
        // A filter exception for this site/type: only the user's own rules
        // (and Parental control) still block.
        let norm = normalize_domain(host_clean)?;
        let s = state();
        if parental_hit(&norm) {
            return Some(Blocked { category: 6, resource: None });
        }
        if !is_allowlisted(&norm)
            && (user_rule_hit(&norm)
                || url_block_matches(&lock(&s.user_url_block), &norm, &lower).is_some())
        {
            return Some(Blocked { category: 1, resource: None });
        }
        return filter_request_rest(host_clean, path).map(|category| Blocked { category, resource: None });
    }
    if let Some(cat) = classify_url(host_clean, path).or_else(|| third_party_block(host_clean, ctx)) {
        return Some(Blocked { category: cat, resource: hit.stand_in() });
    }
    if let Some((category, resource)) = hit.block {
        return Some(Blocked { category, resource });
    }
    filter_request_rest(host_clean, path).map(|category| Blocked { category, resource: None })
}

fn filter_request_rest(host_clean: &str, path: &mut String) -> Option<u8> {
    if state().strip_tracking.load(Ordering::SeqCst) {
        *path = strip_tracking_path(path);
    }
    if state().parental_safe_search.load(Ordering::SeqCst) {
        *path = apply_safe_search(path, host_clean);
    }
    let lower_path = path.to_ascii_lowercase();
    let base_path = lower_path.split('?').next().unwrap_or("");
    let blocks_java = state().block_java.load(Ordering::SeqCst) && base_path.ends_with(".jar");
    let blocks_flash = state().block_flash.load(Ordering::SeqCst) && base_path.ends_with(".swf");
    if blocks_java || blocks_flash {
        return Some(1);
    }
    if state().parental_block_exe.load(Ordering::SeqCst) && is_executable_download(path) {
        return Some(1);
    }
    None
}

fn build_forwarded_request(
    method: &str,
    path: &str,
    header_list: &[(String, String)],
    keep_alive: bool,
    is_upgrade: bool,
) -> Vec<u8> {
    let privacy = lock(&state().privacy).clone();
    let mut request = format!("{method} {path} HTTP/1.1\r\n");
    let mut saw_dnt = false;
    let mut saw_gpc = false;
    let mut saw_forwarded = false;
    // Names go upstream in the case the browser sent them: bot checks such
    // as Cloudflare's challenge a "Chrome" that sends `user-agent:` in
    // lowercase over HTTP/1.1, which no real browser does.
    for (name, value) in header_list {
        let lower = name.to_ascii_lowercase();
        let key = lower.as_str();
        if matches!(
            key,
            "proxy-connection"
                | "proxy-authorization"
                | "proxy-authenticate"
                | "te"
                | "trailer"
        ) {
            continue;
        }
        if !is_upgrade && matches!(key, "connection" | "keep-alive" | "upgrade") {
            continue;
        }
        if privacy.remove_client_data && key == "x-client-data" {
            continue;
        }
        if privacy.block_etag && key == "if-none-match" {
            continue;
        }
        if privacy.block_auth && key == "authorization" {
            continue;
        }
        if state().extreme_tracking.load(Ordering::SeqCst) && key == "cookie" {
            continue;
        }
        if privacy.hide_referer && key == "referer" {
            continue;
        }
        if privacy.hide_user_agent && key == "user-agent" {
            continue;
        }
        if key == "dnt" {
            saw_dnt = true;
        }
        if key == "sec-gpc" {
            saw_gpc = true;
        }
        if key == "x-forwarded-for" {
            saw_forwarded = true;
        }
        request.push_str(name);
        request.push_str(": ");
        request.push_str(value);
        request.push_str("\r\n");
    }
    if privacy.dnt {
        if !saw_dnt {
            request.push_str("DNT: 1\r\n");
        }
        if !saw_gpc {
            request.push_str("Sec-GPC: 1\r\n");
        }
    }
    if privacy.hide_referer && !privacy.referer.trim().is_empty() && privacy.referer != "Default" {
        request.push_str("Referer: ");
        request.push_str(privacy.referer.trim());
        request.push_str("\r\n");
    }
    if privacy.hide_user_agent && !privacy.user_agent.trim().is_empty() && privacy.user_agent != "Default" {
        request.push_str("User-Agent: ");
        request.push_str(privacy.user_agent.trim());
        request.push_str("\r\n");
    }
    if privacy.mask_ip && !privacy.ip.trim().is_empty() && !saw_forwarded {
        request.push_str("X-Forwarded-For: ");
        request.push_str(privacy.ip.trim());
        request.push_str("\r\n");
    }
    if !is_upgrade {
        request.push_str(if keep_alive {
            "Connection: keep-alive\r\n"
        } else {
            "Connection: close\r\n"
        });
    }
    request.push_str("\r\n");
    request.into_bytes()
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn host_of_authority(authority: &str) -> String {
    let trimmed = authority.trim();
    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            return rest[..end].to_string();
        }
    }
    trimmed.split(':').next().unwrap_or("").to_string()
}

fn split_authority(authority: &str, default_port: u16) -> (String, u16) {
    let trimmed = authority.trim();
    if trimmed.starts_with('[') {
        if let Some(end) = trimmed.find(']') {
            let host = trimmed[1..end].to_string();
            let port = trimmed[end + 1..]
                .strip_prefix(':')
                .and_then(|p| p.parse::<u16>().ok())
                .unwrap_or(default_port);
            return (host, port);
        }
    }
    match trimmed.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) && !port.is_empty() => {
            (host.to_string(), port.parse::<u16>().unwrap_or(default_port))
        }
        _ => (trimmed.to_string(), default_port),
    }
}

fn connect_upstream(host: &str, port: u16) -> std::io::Result<TcpStream> {
    let addrs = crate::dns::resolve(parental_rewrite(host).unwrap_or(host), port)?;
    let mut last = std::io::Error::new(std::io::ErrorKind::Other, "no address");
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, Duration::from_secs(10)) {
            Ok(stream) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(300)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(300)));
                return Ok(stream);
            }
            Err(err) => last = err,
        }
    }
    Err(last)
}

fn is_allowlisted(host: &str) -> bool {
    let s = state();
    let Some(host) = normalize_domain(host) else {
        return false;
    };
    matches_set(&lock(&s.allow), &host) || matches_set(&lock(&s.user_allow), &host) || is_paused(&host)
}

// ---- CleanNet Assistant: the shield button injected into filtered pages ----
//
// The page loads `/__cleannet__/assistant-<loader>.js` (a one-time token in
// the injected tag); that script carries a second token, kept in a closure,
// which authorizes `/__cleannet__/act/<token>/<action>` requests. Actions
// only ever affect the host the token was issued for.

static ASSISTANT_ON: AtomicBool = AtomicBool::new(true);
const ASSISTANT_PATH: &str = "/__cleannet__/assistant-";
const ASSISTANT_ACT_PATH: &str = "/__cleannet__/act/";
const LOADER_TTL: Duration = Duration::from_secs(120);
const ACTION_TTL: Duration = Duration::from_secs(24 * 3600);

struct AssistantToken {
    host: String,
    issued: std::time::Instant,
    loader: bool,
}

fn assistant_tokens() -> &'static Mutex<HashMap<String, AssistantToken>> {
    static T: OnceLock<Mutex<HashMap<String, AssistantToken>>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Sites paused with "Don't filter for 30 seconds", with when they resume.
fn paused_sites() -> &'static Mutex<HashMap<String, std::time::Instant>> {
    static P: OnceLock<Mutex<HashMap<String, std::time::Instant>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(HashMap::new()))
}

fn is_paused(host: &str) -> bool {
    let mut map = lock(paused_sites());
    if map.is_empty() {
        return false;
    }
    let now = std::time::Instant::now();
    map.retain(|_, until| *until > now);
    let mut name = host;
    loop {
        if map.contains_key(name) {
            return true;
        }
        match name.split_once('.') {
            Some((_, rest)) if !rest.is_empty() => name = rest,
            _ => return false,
        }
    }
}

/// Stop filtering `host` for `seconds` (at most 10 minutes).
pub fn pause_site(host: &str, seconds: u64) -> Result<String, (u16, String)> {
    let host = site_key(host).ok_or((400, "invalid host".to_string()))?;
    if user_rule_hit(&host) || parental_hit(&host) {
        return Err((403, "This site is blocked by a CleanNet user rule or Parental control.".to_string()));
    }
    let until = std::time::Instant::now() + Duration::from_secs(seconds.clamp(1, 600));
    lock(paused_sites()).insert(host.clone(), until);
    invalidate_page_cache();
    Ok(host)
}

/// The name a site is allowlisted or paused under: its host without "www.".
fn site_key(host: &str) -> Option<String> {
    let host = normalize_domain(host)?;
    Some(host.strip_prefix("www.").filter(|h| h.contains('.')).map(str::to_string).unwrap_or(host))
}

pub fn set_assistant(on: bool) {
    ASSISTANT_ON.store(on, Ordering::SeqCst);
}

fn issue_assistant_token(host: &str, loader: bool) -> String {
    let token = crate::page::random_token();
    let mut map = lock(assistant_tokens());
    if map.len() >= 4096 {
        let now = std::time::Instant::now();
        map.retain(|_, t| now.duration_since(t.issued) < if t.loader { LOADER_TTL } else { ACTION_TTL });
        if map.len() >= 4096 {
            map.clear();
        }
    }
    map.insert(
        token.clone(),
        AssistantToken { host: host.to_ascii_lowercase(), issued: std::time::Instant::now(), loader },
    );
    token
}

/// Check a token for `host`. Loader tokens are used up by the check.
fn take_assistant_token(token: &str, host: &str, loader: bool) -> bool {
    let mut map = lock(assistant_tokens());
    let Some(t) = map.get(token) else {
        return false;
    };
    let ttl = if t.loader { LOADER_TTL } else { ACTION_TTL };
    let ok = t.loader == loader && t.host.eq_ignore_ascii_case(host) && t.issued.elapsed() < ttl;
    if t.loader || t.issued.elapsed() >= ttl {
        map.remove(token);
    }
    ok
}

/// The script tag source for the assistant on a page of `host`, if shown.
fn assistant_loader(host: &str) -> Option<String> {
    if !ASSISTANT_ON.load(Ordering::SeqCst) {
        return None;
    }
    Some(format!("{ASSISTANT_PATH}{}.js", issue_assistant_token(host, true)))
}

fn assistant_script(path: &str, host: &str, scheme: &str) -> String {
    let token = path.strip_prefix(ASSISTANT_PATH).and_then(|t| t.strip_suffix(".js")).unwrap_or("");
    if token.is_empty() || !take_assistant_token(token, host, true) {
        return String::new();
    }
    let action = issue_assistant_token(host, false);
    let base = format!("{scheme}://{host}{ASSISTANT_ACT_PATH}{action}/");
    // Captured before any page script runs, so the page cannot wrap fetch to
    // read the token.
    format!(
        "{}\n;(function(){{var f=window.fetch,w=window,ap=Reflect.apply,e=encodeURIComponent,b={};cleannetAssistant({{source:\"app\",host:{},filtering:true,act:function(n,v){{return ap(f,w,[b+n+(v==null?\"\":\"?v=\"+e(String(v))),{{credentials:\"omit\",cache:\"no-store\"}}]).then(function(r){{return r.json();}});}}}});}})();\n",
        crate::page::ASSISTANT_JS,
        crate::page::script_json(&serde_json::json!(base)),
        crate::page::script_json(&serde_json::json!(host)),
    )
}

/// Handle `/__cleannet__/act/<token>/<action>?v=<value>` from the assistant.
fn assistant_action(path: &str, host: &str) -> (u16, serde_json::Value) {
    let rest = path.strip_prefix(ASSISTANT_ACT_PATH).unwrap_or("");
    let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
    let Some((token, action)) = rest.split_once('/') else {
        return (404, serde_json::json!({ "ok": false, "error": "not found" }));
    };
    if !take_assistant_token(token, host, false) {
        return (403, serde_json::json!({ "ok": false, "error": "This page is out of date. Reload it and try again." }));
    }
    let value = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("v="))
        .map(percent_decode)
        .unwrap_or_default();
    let fail = |(code, error): (u16, String)| (code, serde_json::json!({ "ok": false, "error": error }));
    match action {
        "filter" => {
            let filter = value != "false";
            match set_site_allowed(host, !filter) {
                Ok(site) => (200, serde_json::json!({ "ok": true, "site": site, "filtering": filter })),
                Err(e) => fail(e),
            }
        }
        "pause" => {
            let secs = value.parse::<u64>().unwrap_or(30);
            match pause_site(host, secs) {
                Ok(site) => (200, serde_json::json!({ "ok": true, "site": site, "seconds": secs.clamp(1, 600) })),
                Err(e) => fail(e),
            }
        }
        "rule" => {
            let selector = value.trim();
            let valid = !selector.is_empty()
                && selector.len() < 1024
                && !selector.contains(['\n', '\r', '{', '}'])
                && !selector.contains("</")
                && !selector.contains("#@#")
                && !selector.contains("##");
            if !valid {
                return fail((400, "CleanNet cannot use a rule for that element.".to_string()));
            }
            match add_picked_rule(&format!("{}##{selector}", host.to_ascii_lowercase())) {
                Ok(rule) => (200, serde_json::json!({ "ok": true, "rule": rule, "message": "Blocked. Saved to CleanNet's User rules." })),
                Err(e) => fail(e),
            }
        }
        _ => (404, serde_json::json!({ "ok": false, "error": "unknown action" })),
    }
}

/// Add an element-hiding rule picked in the browser to the user rules.
fn add_picked_rule(rule: &str) -> Result<String, (u16, String)> {
    let rule = rule.trim().to_string();
    // Only page-level hiding rules for one site come from a picker.
    let valid = rule.len() < 2048
        && !rule.contains(['\n', '\r'])
        && rule.contains("##")
        && !rule.starts_with("##")
        && !rule.contains("</");
    if !valid {
        return Err((400, "invalid rule".to_string()));
    }
    let s = state();
    {
        let mut user = (**lock(&s.user_cosmetic)).clone();
        user.add_rule(&rule, 1, true);
        *lock(&s.user_cosmetic) = Arc::new(user);
    }
    invalidate_page_cache();
    emit_event("cleannet-ext-rule", serde_json::json!({ "rule": rule }));
    Ok(rule)
}

/// Turn filtering off (`allow`) or back on for a site, as "Do not filter this
/// website" does. Sites blocked by a user rule or Parental control cannot be
/// allowed from the browser.
fn set_site_allowed(host: &str, allow: bool) -> Result<String, (u16, String)> {
    let s = state();
    let host = site_key(host).ok_or((400, "invalid host".to_string()))?;
    if allow && (user_rule_hit(&host) || parental_hit(&host)) {
        return Err((403, "This site is blocked by a CleanNet user rule or Parental control.".to_string()));
    }
    {
        let mut set = lock(&s.allow);
        if allow {
            set.insert(host.clone());
        } else {
            set.remove(&host);
            set.remove(&format!("www.{host}"));
        }
    }
    if !allow {
        lock(paused_sites()).remove(&host);
    }
    invalidate_page_cache();
    emit_event("cleannet-ext-allowlist", serde_json::json!({ "host": host, "allow": allow }));
    Ok(host)
}

fn url_allow_matches(map: &UrlAllowMap, host: &str, lower_path: &str) -> bool {
    let mut name = host;
    loop {
        if let Some(prefixes) = map.get(name) {
            if prefixes.iter().any(|p| lower_path.starts_with(p.as_str())) {
                return true;
            }
        }
        match name.split_once('.') {
            Some((_, rest)) if !rest.is_empty() => name = rest,
            _ => return false,
        }
    }
}

fn url_block_matches(map: &UrlRuleMap, host: &str, lower_path: &str) -> Option<u8> {
    let mut name = host;
    loop {
        if let Some(entries) = map.get(name) {
            for (prefix, cat) in entries {
                if lower_path.starts_with(prefix.as_str()) {
                    return Some(*cat);
                }
            }
        }
        match name.split_once('.') {
            Some((_, rest)) if !rest.is_empty() => name = rest,
            _ => return None,
        }
    }
}

fn classify_url(host: &str, path: &str) -> Option<u8> {
    let s = state();
    let Some(norm_host) = normalize_domain(host) else {
        return None;
    };
    if is_allowlisted(&norm_host) {
        return None;
    }
    let lower_path = path.to_ascii_lowercase();
    if url_allow_matches(&lock(&s.user_url_allow), &norm_host, &lower_path)
        || url_allow_matches(&lock(&s.url_allow), &norm_host, &lower_path)
    {
        return None;
    }
    if let Some(cat) = url_block_matches(&lock(&s.user_url_block), &norm_host, &lower_path) {
        return Some(cat);
    }
    if let Some(cat) = classify(&norm_host) {
        return Some(cat);
    }
    let url_block = lock(&s.url_block);
    if let Some(cat) = url_block_matches(&url_block, &norm_host, &lower_path) {
        return module_enabled(cat).then_some(cat);
    }
    None
}

fn classify(host: &str) -> Option<u8> {
    let s = state();
    let host = match normalize_domain(host) {
        Some(h) => h,
        None => return None,
    };
    // Parental control's adult list comes first: the general allowlist and
    // filter exceptions cannot lift it, only the Parental allowlist.
    if parental_hit(&host) {
        return Some(6);
    }
    if matches_set(&lock(&s.allow), &host) || matches_set(&lock(&s.user_allow), &host) {
        return None;
    }
    if user_rule_hit(&host) {
        // User rules (including parental blocklist entries passed as rules)
        // stay enforced even when the ad-blocking module is switched off.
        return Some(1);
    }
    if s.strip_tracking.load(Ordering::SeqCst) && module_enabled(2) {
        // High and Extreme add hostname heuristics on top of the explicit
        // lists so ad/tracker subdomains missing from a list are still caught.
        if labels_match(&host, HIGH_AD_LABELS) {
            return Some(2);
        }
        if s.extreme_tracking.load(Ordering::SeqCst) && labels_match(&host, EXTREME_TRACKER_LABELS) {
            return Some(2);
        }
    }
    if s.parental_gambling_keywords.load(Ordering::SeqCst) && gambling_host(&host) {
        return Some(6);
    }
    let domains = lock(&s.domains);
    let mut name = host.as_str();
    loop {
        if let Some(&cat) = domains.get(name) {
            return module_enabled(cat).then_some(cat);
        }
        match name.split_once('.') {
            Some((_, rest)) if !rest.is_empty() => name = rest,
            _ => break,
        }
    }
    None
}

fn labels_match(host: &str, labels: &[&str]) -> bool {
    host.split('.').any(|label| {
        let label = label.to_ascii_lowercase();
        labels.iter().any(|key| {
            if label == *key {
                return true;
            }
            let Some(rest) = label.strip_prefix(key) else {
                return false;
            };
            rest.starts_with('-')
                || rest
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_digit())
                    .unwrap_or(false)
        })
    })
}

fn gambling_host(host: &str) -> bool {
    // Match keywords at label or hyphen-separated token boundaries instead of
    // anywhere in the string, so ordinary words such as "abetting" do not
    // trigger a parental block. Brand prefixes (pokerstars, rummycircle) and
    // exact labels (teen-patti) still match.
    const KEYWORDS: &[&str] = &[
        "teenpatti", "teen-patti", "rummy", "poker", "casino", "gambling",
        "betting", "satta", "matka", "lottery", "jackpot", "1xbet", "bet365",
    ];
    host.split('.').any(|label| {
        let label = label.to_ascii_lowercase();
        KEYWORDS.iter().any(|key| {
            label == *key
                || label.starts_with(&format!("{key}-"))
                || label.ends_with(&format!("-{key}"))
        }) || label
            .split('-')
            .filter(|token| !token.is_empty())
            .any(|token| KEYWORDS.iter().any(|key| token.starts_with(key)))
    })
}

fn module_enabled(category: u8) -> bool {
    let s = state();
    match category {
        1 => s.module_ads.load(Ordering::SeqCst),
        2 => s.module_trackers.load(Ordering::SeqCst),
        3 => s.module_annoyances.load(Ordering::SeqCst),
        4 => s.module_dns.load(Ordering::SeqCst),
        5 => s.module_browsing.load(Ordering::SeqCst),
        _ => true,
    }
}

/// `name.*` or `||name.*^`: block `name` under any top-level domain
/// (`pornhub.*` covers pornhub.com, pornhub.org, pornhub.co.uk, ...).
fn any_tld_rule(rule: &str) -> Option<String> {
    let r = rule.trim().to_ascii_lowercase();
    let r = r.strip_prefix("||").unwrap_or(&r);
    let r = r.strip_suffix('^').unwrap_or(r);
    let name = r.strip_suffix(".*")?;
    let name = name.strip_prefix("www.").unwrap_or(name);
    let ok = !name.is_empty()
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.contains("..")
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    ok.then(|| name.to_string())
}

/// Second-level labels used under country domains (example.co.uk).
const CC_SECOND_LEVEL: &[&str] = &["co", "com", "net", "org", "ac", "gov", "edu", "or", "ne", "go", "gen", "biz", "info"];

/// Does `host` (or a parent of it) equal `name.<tld>`? The suffix after the
/// name must be one label (`.org`) or a country pair (`.co.uk`), so
/// `pornhub.*` never matches `pornhub.example.com`.
fn any_tld_hit(names: &HashSet<String>, host: &str) -> bool {
    if names.is_empty() {
        return false;
    }
    let labels: Vec<&str> = host.split('.').collect();
    names.iter().any(|name| {
        let nl: Vec<&str> = name.split('.').collect();
        (0..labels.len()).any(|i| {
            let end = i + nl.len();
            if end >= labels.len() || labels[i..end] != nl[..] {
                return false;
            }
            match labels.len() - end {
                1 => true,
                2 => CC_SECOND_LEVEL.contains(&labels[end]) && labels[end + 1].len() == 2,
                _ => false,
            }
        })
    })
}

/// Blocked by the user's own rules or the Parental blocklist.
fn user_rule_hit(host: &str) -> bool {
    let s = state();
    matches_set(&lock(&s.user_block), host) || any_tld_hit(&lock(&s.user_block_any_tld), host)
}

/// Domains, `name.*` names and downloaded lists that block together.
#[derive(Default)]
struct BlockLayer {
    domains: HashSet<String>,
    names: HashSet<String>,
    lists: Vec<Arc<HashSet<String>>>,
}

impl BlockLayer {
    fn from_entries(entries: &[String]) -> BlockLayer {
        let mut layer = BlockLayer::default();
        for e in entries {
            if let Some(name) = any_tld_rule(e) {
                layer.names.insert(name);
            } else if let Some(d) = normalize_domain(e.trim().trim_start_matches("||").trim_end_matches('^')) {
                layer.domains.insert(d);
            }
        }
        layer
    }

    fn is_empty(&self) -> bool {
        self.domains.is_empty() && self.names.is_empty() && self.lists.is_empty()
    }

    fn hit(&self, host: &str) -> bool {
        matches_set(&self.domains, host) || any_tld_hit(&self.names, host) || self.lists.iter().any(|l| matches_set(l, host))
    }
}

#[derive(Default)]
struct ParentalRules {
    /// Blocked at all times.
    always: BlockLayer,
    /// Blocked except during recreation time.
    recreation: BlockLayer,
    /// Recreation time per weekday (Monday = 0): minutes from midnight,
    /// [start, end).
    schedule: [Option<(u16, u16)>; 7],
    /// The Parental allowlist: never blocked by the layers above.
    allow: HashSet<String>,
}

/// What Parental control blocks (`set_parental`).
#[derive(Clone, Debug, Default)]
pub struct ParentalConfig {
    /// Domains or `name.*` entries blocked at all times.
    pub always: Vec<String>,
    /// Stored filter ids (downloaded lists) blocked at all times.
    pub always_lists: Vec<String>,
    /// Domains or `name.*` entries allowed during recreation time.
    pub recreation: Vec<String>,
    /// Stored filter ids allowed during recreation time.
    pub recreation_lists: Vec<String>,
    /// Recreation time per weekday, Monday first: (start, end) minutes.
    pub schedule: [Option<(u16, u16)>; 7],
    /// The Parental allowlist.
    pub allow: Vec<String>,
    /// YouTube Restricted Mode (restrict.youtube.com).
    pub youtube_restricted: bool,
    /// Re-apply the system proxy if it is switched off outside CleanNet.
    pub guard_proxy: bool,
}

/// Blocked by Parental control right now (and not on the Parental allowlist).
fn parental_hit(host: &str) -> bool {
    let rules = Arc::clone(&lock(&state().parental));
    if matches_set(&rules.allow, host) {
        return false;
    }
    if rules.always.hit(host) {
        return true;
    }
    !rules.recreation.is_empty() && rules.recreation.hit(host) && !in_recreation_time(&rules.schedule)
}

/// Is the local time inside today's recreation window?
fn in_recreation_time(schedule: &[Option<(u16, u16)>; 7]) -> bool {
    local_weekday_minute().is_some_and(|(weekday, minute)| window_open(schedule, weekday, minute))
}

fn window_open(schedule: &[Option<(u16, u16)>; 7], weekday: usize, minute: u16) -> bool {
    matches!(schedule.get(weekday), Some(Some((start, end))) if minute >= *start && minute < *end)
}

/// Local (weekday with Monday = 0, minutes since midnight).
fn local_weekday_minute() -> Option<(usize, u16)> {
    let now = time::OffsetDateTime::now_local().ok()?;
    Some((now.weekday().number_days_from_monday() as usize, now.hour() as u16 * 60 + now.minute() as u16))
}

/// A stored Parental list as a domain set, parsed again only when the file changed.
fn parental_list(id: &str) -> Result<Arc<HashSet<String>>, String> {
    let path = custom_filter_file(id).ok_or("bad list id")?;
    let modified = std::fs::metadata(&path).and_then(|m| m.modified()).map_err(|_| "not downloaded yet".to_string())?;
    if let Some((t, set)) = lock(&state().parental_lists).get(id) {
        if *t == modified {
            return Ok(Arc::clone(set));
        }
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("read list: {e}"))?;
    let set: HashSet<String> = text.lines().filter_map(block_rule_domain).collect();
    if set.is_empty() {
        return Err("the list is empty".to_string());
    }
    let set = Arc::new(set);
    lock(&state().parental_lists).insert(id.to_string(), (modified, Arc::clone(&set)));
    Ok(set)
}

/// Apply Parental control's blocking. Returns each list id with the number
/// of domains it blocks, or why it could not be loaded (the rest still apply).
pub fn set_parental(cfg: &ParentalConfig) -> Vec<(String, Result<usize, String>)> {
    let s = state();
    let mut report = Vec::new();
    let mut load = |ids: &[String]| -> Vec<Arc<HashSet<String>>> {
        let mut out = Vec::new();
        for id in ids {
            let r = parental_list(id);
            report.push((id.clone(), r.as_ref().map(|l| l.len()).map_err(|e| e.clone())));
            if let Ok(l) = r {
                out.push(l);
            }
        }
        out
    };
    let mut always = BlockLayer::from_entries(&cfg.always);
    always.lists = load(&cfg.always_lists);
    let mut recreation = BlockLayer::from_entries(&cfg.recreation);
    recreation.lists = load(&cfg.recreation_lists);
    // Drop parsed lists that are no longer used.
    {
        let used: HashSet<&String> = cfg.always_lists.iter().chain(cfg.recreation_lists.iter()).collect();
        lock(&s.parental_lists).retain(|id, _| used.contains(id));
    }
    *lock(&s.parental) = Arc::new(ParentalRules {
        always,
        recreation,
        schedule: cfg.schedule,
        allow: cfg.allow.iter().filter_map(|d| normalize_domain(d)).collect(),
    });
    s.parental_youtube_restricted.store(cfg.youtube_restricted, Ordering::SeqCst);
    s.parental_guard_proxy.store(cfg.guard_proxy, Ordering::SeqCst);
    report
}

/// Parental control's bypass guard: while CleanNet has the system proxy
/// applied, put it back if Windows settings or another program removed or
/// replaced it. Returns true when it had to. (Turning the proxy off inside
/// CleanNet clears `system_proxy`, so that is left alone.)
pub fn guard_system_proxy() -> bool {
    let s = state();
    if !s.parental_guard_proxy.load(Ordering::SeqCst)
        || !s.system_proxy.load(Ordering::SeqCst)
        || !s.running.load(Ordering::SeqCst)
        || !s.listening.load(Ordering::SeqCst)
    {
        return false;
    }
    let port = s.port.load(Ordering::SeqCst);
    if port == 0 {
        return false;
    }
    #[cfg(windows)]
    {
        let own = format!("127.0.0.1:{port}");
        let intact = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(INTERNET_SETTINGS, KEY_READ)
            .map(|key| {
                key.get_value::<u32, _>("ProxyEnable").ok() == Some(1)
                    && key.get_value::<String, _>("ProxyServer").ok().as_deref() == Some(own.as_str())
                    && key.get_value::<String, _>("AutoConfigURL").is_err()
            })
            .unwrap_or(true);
        if intact {
            return false;
        }
        apply_system_proxy(port).is_ok()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Where Parental control sends a connection instead (SafeSearch and
/// YouTube Restricted Mode over HTTPS): the browser still talks TLS to the
/// original name, which these Google/Microsoft/DuckDuckGo hosts serve.
fn parental_rewrite(host: &str) -> Option<&'static str> {
    let s = state();
    rewrite_for(host, s.parental_safe_search.load(Ordering::SeqCst), s.parental_youtube_restricted.load(Ordering::SeqCst))
}

fn rewrite_for(host: &str, safe_search: bool, youtube_restricted: bool) -> Option<&'static str> {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if safe_search {
        let bare = host.strip_prefix("www.").unwrap_or(&host);
        let google = bare.strip_prefix("images.").unwrap_or(bare);
        if google.strip_prefix("google.").is_some_and(is_public_suffix_like) {
            return Some("forcesafesearch.google.com");
        }
        if matches!(host.as_str(), "bing.com" | "www.bing.com") {
            return Some("strict.bing.com");
        }
        if matches!(host.as_str(), "duckduckgo.com" | "www.duckduckgo.com" | "start.duckduckgo.com" | "html.duckduckgo.com") {
            return Some("safe.duckduckgo.com");
        }
    }
    if youtube_restricted
        && matches!(
            host.as_str(),
            "youtube.com" | "www.youtube.com" | "m.youtube.com" | "youtubei.googleapis.com" | "youtube.googleapis.com" | "www.youtube-nocookie.com"
        )
    {
        return Some("restrict.youtube.com");
    }
    None
}

/// `com`, `org`, `co.uk`, `com.au`: a top-level domain or a country pair.
fn is_public_suffix_like(rest: &str) -> bool {
    let labels: Vec<&str> = rest.split('.').collect();
    let alpha = |l: &str| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphabetic());
    match labels.as_slice() {
        [tld] => alpha(tld),
        [sld, cc] => CC_SECOND_LEVEL.contains(sld) && cc.len() == 2 && alpha(cc),
        _ => false,
    }
}

/// Is the stored filter `list_id` missing or older than `max_age`?
pub fn filter_list_stale(list_id: &str, max_age: Duration) -> bool {
    let Some(path) = custom_filter_file(list_id) else { return true };
    match std::fs::metadata(path).and_then(|m| m.modified()) {
        Ok(t) => SystemTime::now().duration_since(t).map(|age| age > max_age).unwrap_or(false),
        Err(_) => true,
    }
}

fn matches_set(set: &HashSet<String>, host: &str) -> bool {
    let mut name = host;
    loop {
        if set.contains(name) {
            return true;
        }
        match name.split_once('.') {
            Some((_, rest)) if !rest.is_empty() => name = rest,
            _ => return false,
        }
    }
}

fn category_name(category: u8) -> &'static str {
    match category {
        2 => "trackers",
        3 => "annoyances",
        4 => "dns",
        5 => "security",
        _ => "ads",
    }
}

fn app_category(name: &str) -> &'static str {
    let name = name.to_ascii_lowercase();
    const BROWSERS: &[&str] = &[
        "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe",
        "vivaldi.exe", "iexplore.exe", "chromium.exe", "yandex.exe",
        "waterfox.exe", "librewolf.exe", "tor.exe", "browser.exe",
        // Linux
        "chrome", "chromium", "chromium-browser", "msedge", "firefox", "firefox-bin",
        "firefox-esr", "brave", "opera", "vivaldi-bin", "waterfox", "librewolf",
        "zen", "zen-bin", "floorp", "epiphany", "falkon", "konqueror",
    ];
    const SYSTEM: &[&str] = &[
        "system", "idle", "svchost.exe", "services.exe", "lsass.exe",
        "wininit.exe", "csrss.exe", "smss.exe", "winlogon.exe", "explorer.exe",
        "runtimebroker.exe", "searchprotocolhost.exe", "searchfilterhost.exe",
        "dllhost.exe", "taskhostw.exe", "sihost.exe", "ctfmon.exe",
        "backgroundtaskhost.exe", "useroobebroker.exe", "fontdrvhost.exe",
        "dwm.exe", "securityhealthservice.exe", "securityhealthsystray.exe",
        // Linux
        "gnome-shell", "gnome-software", "gnome-control-center", "gnome-calendar",
        "goa-daemon", "gvfsd-http", "gvfsd-dav", "evolution-source-registry",
        "evolution-calendar-factory", "evolution-addressbook-factory",
        "update-manager", "update-notifier", "software-properties-gtk", "snap",
        "snapd", "snap-store", "snapd-desktop-integration", "packagekitd", "fwupdmgr",
        "flatpak", "plasmashell", "plasma-discover", "kded5", "kded6", "kioworker",
        "xdg-desktop-portal",
    ];
    if BROWSERS.contains(&name.as_str()) {
        "Browsers"
    } else if SYSTEM.contains(&name.as_str()) {
        "System apps"
    } else {
        "Other"
    }
}

#[cfg(windows)]
fn process_name(pid: u32) -> Option<String> {
    win_proc::process_name(pid)
}

#[cfg(target_os = "linux")]
fn process_name(pid: u32) -> Option<String> {
    linux_proc::process_name(pid)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn process_name(_pid: u32) -> Option<String> {
    None
}

/// Local ports in use and the processes that own them. `_known` are the owners
/// found last time.
fn snapshot_ports(_known: &HashMap<u16, u32>) -> HashMap<u16, u32> {
    #[cfg(windows)]
    return win_proc::snapshot_ports();
    #[cfg(target_os = "linux")]
    return linux_proc::snapshot_ports(state().port.load(Ordering::SeqCst), _known);
    #[cfg(not(any(windows, target_os = "linux")))]
    HashMap::new()
}

fn owner_pid(port: u16) -> Option<u32> {
    let s = state();
    let now = now_millis();
    let mut cache = lock(&s.owner_cache);
    if now.saturating_sub(cache.at) > 750 {
        cache.ports = snapshot_ports(&cache.ports);
        cache.at = now;
    }
    if let Some(pid) = cache.ports.get(&port) {
        return Some(*pid);
    }
    // A new connection can appear between snapshots. Refresh once on a miss
    // so the first request from a newly started app is still attributed.
    cache.ports = snapshot_ports(&cache.ports);
    cache.at = now;
    cache.ports.get(&port).copied()
}

fn client_app_name(client: &TcpStream) -> String {
    let port = client.peer_addr().map(|address| address.port()).unwrap_or(0);
    if port > 0 {
        if let Some(pid) = owner_pid(port) {
            if let Some(name) = process_name(pid) {
                if !name.eq_ignore_ascii_case("cleannet.exe") && name != "cleannet" {
                    return name;
                }
            }
        }
    }
    "Unknown".to_string()
}

fn bump_request(app: &str) {
    let s = state();
    lock(&s.counts).requests += 1;
    let mut apps = lock(&s.apps);
    let entry = apps
        .entry(app.to_string())
        .or_insert_with(|| AppStat::new(app));
    entry.requests += 1;
}

fn bump_blocked(category: u8, app: &str, domain: &str) {
    let s = state();
    {
        let mut counts = lock(&s.counts);
        match category {
            1 => counts.ads += 1,
            2 => counts.trackers += 1,
            3 => counts.annoyances += 1,
            4 => counts.dns += 1,
            _ => {}
        }
    }
    {
        let mut apps = lock(&s.apps);
        let entry = apps
            .entry(app.to_string())
            .or_insert_with(|| AppStat::new(app));
        match category {
            1 => entry.ads += 1,
            2 => entry.trackers += 1,
            3 => entry.annoyances += 1,
            4 => entry.dns += 1,
            _ => {}
        }
    }
    let mut domains = lock(&s.top_domains);
    if let Some(entry) = domains.get_mut(domain) {
        entry.count += 1;
    } else if domains.len() < 2000 {
        domains.insert(
            domain.to_string(),
            DomainCount {
                category: category_name(category).to_string(),
                count: 1,
            },
        );
    }
}

fn push_recent(domain: &str, category: u8, app: &str) {
    let s = state();
    let item = Activity {
        domain: domain.to_string(),
        category: category_name(category).to_string(),
        at: now_epoch(),
        app: app.to_string(),
    };
    let mut recent = lock(&s.recent);
    recent.push_front(item);
    while recent.len() > RECENT_LIMIT {
        recent.pop_back();
    }
}

fn is_executable_download(path: &str) -> bool {
    let file = path
        .split('?')
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase();
    [".exe", ".msi", ".msix", ".dmg", ".pkg"]
        .iter()
        .any(|ext| file.ends_with(ext))
}

/// Safe-search enforcement for plain HTTP search requests. HTTPS search is
/// tunneled without decryption, so the browser's own SafeSearch setting is
/// still needed there.
fn apply_safe_search(path: &str, host: &str) -> String {
    let h = host.to_ascii_lowercase();
    let (key, value, needs_search_path) = if h.contains("google.") {
        ("safe", "active", true)
    } else if h.contains("bing.com") {
        ("adlt", "strict", true)
    } else if h.contains("duckduckgo.com") {
        ("kp", "1", false)
    } else if h.contains("search.yahoo.com") {
        ("vm", "r", true)
    } else if h.contains("yandex.") {
        ("family", "1", false)
    } else {
        return path.to_string();
    };
    if needs_search_path && !path.contains("/search") {
        return path.to_string();
    }
    let (base, query) = path.split_once('?').unwrap_or((path, ""));
    let mut parts: Vec<String> = query
        .split('&')
        .filter(|p| !p.is_empty() && !p.starts_with(&format!("{key}=")))
        .map(|p| p.to_string())
        .collect();
    parts.push(format!("{key}={value}"));
    format!("{base}?{}", parts.join("&"))
}

fn strip_tracking_path(path: &str) -> String {
    const TRACKING: &[&str] = &[
        "utm_source",
        "utm_medium",
        "utm_campaign",
        "utm_term",
        "utm_content",
        "utm_id",
        "utm_source_platform",
        "gclid",
        "dclid",
        "fbclid",
        "msclkid",
        "yclid",
        "twclid",
        "igshid",
        "mc_eid",
        "mc_cid",
        "_openstat",
        "wickedid",
        "oly_anon_id",
        "oly_enc_id",
        "vero_id",
        "s_cid",
        "elqTrackId",
    ];
    let Some((base, query)) = path.split_once('?') else {
        return path.to_string();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|part| {
            let key = part.split('=').next().unwrap_or("").to_ascii_lowercase();
            !TRACKING.iter().any(|t| t.eq_ignore_ascii_case(&key))
        })
        .collect();
    if kept.is_empty() {
        base.to_string()
    } else {
        format!("{base}?{}", kept.join("&"))
    }
}

fn respond_stream<W: Write>(stream: &mut W, code: u16, reason: &str) -> std::io::Result<()> {
    let body = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>{reason}</title><body style=\"font-family:Segoe UI,sans-serif;background:#1f1f1f;color:#e4e4e4;padding:40px\"><h1>{reason}</h1><p>CleanNet blocked this request.</p></body>"
    );
    let response = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes())?;
    stream.flush()?;
    Ok(())
}

fn respond(client: &mut TcpStream, code: u16, reason: &str) -> std::io::Result<()> {
    respond_stream(client, code, reason)?;
    let _ = client.shutdown(Shutdown::Both);
    Ok(())
}

// ---- Page-level filtering: per-site rules, redirects, injection ----

/// Result of filtering one request: the category that blocked it and the
/// stand-in resource to answer with, if any.
struct Blocked {
    category: u8,
    resource: Option<String>,
}

fn cosmetic_module_enabled(category: u8) -> bool {
    module_enabled(category)
}

const GENERIC_CSS_PATH: &str = "/__cleannet__/generic-";

/// The shared generic stylesheet and its version (rules_version at build).
fn shared_generic_css() -> Arc<(u64, String)> {
    let s = state();
    let version = s.rules_version.load(Ordering::SeqCst);
    {
        let cached = lock(&s.generic_css);
        if cached.0 == version {
            return Arc::clone(&cached);
        }
    }
    let filt = Arc::clone(&lock(&s.cosmetic));
    let user = Arc::clone(&lock(&s.user_cosmetic));
    let css = crate::cosmetic::shared_generic_css(&[&filt, &user], &cosmetic_module_enabled);
    let built = Arc::new((version, css));
    *lock(&s.generic_css) = Arc::clone(&built);
    built
}

fn popup_domains() -> Vec<String> {
    let s = state();
    let filt = Arc::clone(&lock(&s.cosmetic));
    let user = Arc::clone(&lock(&s.user_cosmetic));
    let mut out: Vec<String> = filt
        .popup_domains()
        .iter()
        .chain(user.popup_domains().iter())
        .cloned()
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Per-host payload and ready-made injection, cached until rules change.
fn host_payload(host: &str) -> Arc<HostInjection> {
    let s = state();
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if let Some(hit) = lock(&s.host_cache).get(&host) {
        return Arc::clone(hit);
    }
    let filt = Arc::clone(&lock(&s.cosmetic));
    let user = Arc::clone(&lock(&s.user_cosmetic));
    let mut payload = crate::cosmetic::payload_for(&[&filt, &user], &host, &cosmetic_module_enabled);
    let generic = shared_generic_css();
    let popup_on = s.popup_guard.load(Ordering::SeqCst) && !payload.disabled;
    let cfg = serde_json::json!({
        "scriptlets": payload
            .scriptlets
            .iter()
            .map(|(name, args)| {
                let mut v = vec![name.clone()];
                v.extend(args.iter().cloned());
                v
            })
            .collect::<Vec<_>>(),
        "extended": payload.extended,
        "popup": { "enabled": popup_on, "domains": if popup_on { popup_domains() } else { Vec::new() } },
    });
    // Share the generic stylesheet through a cached same-origin URL unless
    // this host has exceptions that change it.
    let mut inline_css = payload.specific_css.clone();
    let generic_href = if payload.generic_css.is_empty() {
        None
    } else if payload.generic_css == generic.1 {
        Some(format!("{GENERIC_CSS_PATH}{}.css", generic.0))
    } else {
        inline_css.push_str(&payload.generic_css);
        None
    };
    let injection = crate::page::build_injection(&inline_css, &cfg, &payload.js, generic_href.as_deref());
    if payload.generic_css == generic.1 {
        payload.generic_css = String::new(); // shared: do not keep a copy per host
    }
    let entry = Arc::new(HostInjection { payload, injection });
    let mut cache = lock(&s.host_cache);
    if cache.len() >= 256 {
        cache.clear();
    }
    cache.insert(host, Arc::clone(&entry));
    entry
}

fn third_party_block(host: &str, ctx: &crate::page::ReqCtx) -> Option<u8> {
    if ctx.third_party != Some(true) {
        return None;
    }
    let norm = normalize_domain(host)?;
    if is_allowlisted(&norm) {
        return None;
    }
    let map = Arc::clone(&lock(&state().third_party));
    let mut name = norm.as_str();
    loop {
        if let Some(&cat) = map.get(name) {
            return module_enabled(cat).then_some(cat);
        }
        match name.split_once('.') {
            Some((_, rest)) if !rest.is_empty() => name = rest,
            _ => return None,
        }
    }
}

#[derive(Default, Debug)]
struct ScopedHit {
    /// A filter exception matched (`@@...$domain=`).
    allow: bool,
    important_block: Option<(u8, Option<String>)>,
    block: Option<(u8, Option<String>)>,
    /// `$redirect-rule` stand-in for a request another rule blocks.
    redirect_if_blocked: Option<String>,
}

fn host_within(host: &str, domain: &str) -> bool {
    host == domain
        || (host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

fn scoped_rule_applies(r: &RedirectRule, lower_path: &str, base_path: &str, ctx: &crate::page::ReqCtx) -> bool {
    if !r.path.is_empty() && !lower_path.starts_with(&r.path) && !base_path.starts_with(&r.path) {
        return false;
    }
    let dest = ctx.dest.as_str();
    if !r.dests.is_empty() && !r.dests.contains(&dest) {
        return false;
    }
    if !r.not_dests.is_empty() && (dest.is_empty() || r.not_dests.contains(&dest)) {
        return false;
    }
    if let Some(tp) = r.third_party {
        if ctx.third_party != Some(tp) {
            return false;
        }
    }
    let page = ctx.page_host.as_deref();
    if !r.domains.is_empty() {
        match page {
            Some(p) if r.domains.iter().any(|d| host_within(p, d)) => {}
            _ => return false,
        }
    }
    if let Some(p) = page {
        if r.not_domains.iter().any(|d| host_within(p, d)) {
            return false;
        }
    }
    true
}

/// Per-request rules for a request (redirects, site-scoped blocks and
/// exceptions).
fn scoped_lookup(host: &str, lower_path: &str, ctx: &crate::page::ReqCtx) -> ScopedHit {
    let mut hit = ScopedHit::default();
    let map = Arc::clone(&lock(&state().redirects));
    if map.is_empty() {
        return hit;
    }
    let Some(norm) = normalize_domain(host) else { return hit };
    if is_allowlisted(&norm) {
        return hit;
    }
    let base_path = lower_path.split(['?', '#']).next().unwrap_or("");
    let mut name = norm.as_str();
    loop {
        if let Some(rules) = map.get(name) {
            for r in rules {
                if !scoped_rule_applies(r, lower_path, base_path, ctx) {
                    continue;
                }
                match &r.action {
                    ScopedAction::Allow => hit.allow = true,
                    _ if !module_enabled(r.category) => {}
                    ScopedAction::Block => {
                        let slot = if r.important { &mut hit.important_block } else { &mut hit.block };
                        if slot.is_none() {
                            *slot = Some((r.category, None));
                        }
                    }
                    ScopedAction::Redirect { resource, only_if_blocked: true } => {
                        if hit.redirect_if_blocked.is_none() {
                            hit.redirect_if_blocked = Some(resource.clone());
                        }
                    }
                    ScopedAction::Redirect { resource, only_if_blocked: false } => {
                        let slot = if r.important { &mut hit.important_block } else { &mut hit.block };
                        match slot {
                            Some((_, res @ None)) => *res = Some(resource.clone()),
                            None => *slot = Some((r.category, Some(resource.clone()))),
                            _ => {}
                        }
                    }
                }
            }
        }
        match name.split_once('.') {
            Some((_, rest)) if !rest.is_empty() => name = rest,
            _ => return hit,
        }
    }
}

impl ScopedHit {
    /// The stand-in to serve when the request is blocked by any rule.
    fn stand_in(&self) -> Option<String> {
        self.redirect_if_blocked
            .clone()
            .or_else(|| self.important_block.as_ref().and_then(|b| b.1.clone()))
            .or_else(|| self.block.as_ref().and_then(|b| b.1.clone()))
    }
}

/// The HTTP response for a blocked request. Pages get the block page;
/// scripts, frames, styles and images get a harmless stand-in so the page
/// around them keeps working; anything else gets an empty 403.
/// The answer to a blocked request. Empty means "send nothing and close the
/// connection": the browser then reports a network error, exactly as when an
/// ad blocker cancels the request, so pages (and ad-block tests) see it as
/// blocked. Only `$redirect` rules get a stand-in resource, and frames get a
/// blank page instead of the browser's error screen.
/// The page shown in place of a blocked document (see `block_page`).
const BLOCK_PAGE: &str = include_str!("block_page.html");

/// Fill the block page for `host`, blocked under `category`: what was
/// blocked, why, and what can be done. Parental blocks give no tips for
/// lifting them.
fn block_page(host: &str, category: u8) -> String {
    let h = html_escape(host);
    let (tone, title, lead, reason, help): (&str, &str, String, &str, &str) = match category {
        6 => {
            let rules = Arc::clone(&lock(&state().parental));
            let recreation_only = !rules.always.hit(host) && rules.recreation.hit(host);
            (
                "parental",
                "This site is blocked by parental control",
                format!("The parental control settings on this computer don’t allow <b>{h}</b>."),
                if recreation_only { "Parental control: allowed only during recreation time" } else { "Parental control" },
                "<p>Parental control decides which websites can be opened on this computer.</p>\
                 <p>If you think this site should be allowed, ask the person who manages parental control here.</p>",
            )
        }
        5 => (
            "danger",
            "This site may be dangerous",
            format!("CleanNet blocked <b>{h}</b> because it is known for malware, phishing or scams. Visiting it could put your device or accounts at risk."),
            "Browsing security: known dangerous site",
            "<p>Going back is the safe choice.</p><ul>\
             <li>Don’t enter passwords or payment details on a site you reached from an unexpected link.</li>\
             <li>If you trust this site completely, add it to the allowlist: in CleanNet, open <b>Settings</b>, then <b>Network</b>.</li></ul>",
        ),
        _ if user_rule_hit(host) => (
            "",
            "You blocked this site",
            format!("<b>{h}</b> is on your blocklist, so CleanNet stopped it before it loaded."),
            "Your blocking rules",
            "<p>To open it again, remove it from your rules: in CleanNet, open <b>Protection</b>, then <b>Ad blocking</b>, then <b>User rules</b>.</p>",
        ),
        cat => (
            "",
            "This site is blocked",
            format!("<b>{h}</b> is on a filter list you have turned on, so CleanNet stopped it before it loaded."),
            match cat {
                2 => "Tracking protection",
                3 => "Annoyance blocking",
                4 => "DNS protection",
                _ => "Ad blocking",
            },
            "<p>If this site should load:</p><ul>\
             <li>Add it to the allowlist: in CleanNet, open <b>Settings</b>, then <b>Network</b>.</li>\
             <li>Or, in the CleanNet Shield browser extension, choose <b>Don’t filter this site</b>.</li></ul>",
        ),
    };
    // HOST last: the host is escaped, and the other values are fixed text.
    BLOCK_PAGE
        .replace("{{TONE}}", tone)
        .replace("{{TITLE}}", title)
        .replace("{{LEAD}}", &lead)
        .replace("{{REASON}}", reason)
        .replace("{{HELP}}", help)
        .replace("{{HOST}}", &h)
}

fn blocked_response(ctx: &crate::page::ReqCtx, host: &str, category: u8, resource: Option<&str>, keep_alive: bool) -> Vec<u8> {
    let conn = if keep_alive { "keep-alive" } else { "close" };
    let is_document = ctx.dest == "document" || (ctx.dest.is_empty() && ctx.is_document);
    let stand_in = resource.and_then(crate::redirects::resource).or_else(|| {
        matches!(ctx.dest.as_str(), "iframe" | "frame")
            .then(|| crate::redirects::quiet_resource_for_dest(&ctx.dest))
            .flatten()
    });
    if let Some(res) = stand_in {
        let mut out = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nX-CleanNet: blocked\r\nConnection: {conn}\r\n\r\n",
            res.content_type,
            res.body.len()
        )
        .into_bytes();
        out.extend_from_slice(res.body);
        return out;
    }
    if is_document || ctx.is_document {
        let body = block_page(host, category);
        return format!(
            "HTTP/1.1 403 Forbidden\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: {conn}\r\n\r\n{body}",
            body.len()
        )
        .into_bytes();
    }
    Vec::new()
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Should this decrypted document get the page runtime?
fn wants_injection(host: &str, ctx: &crate::page::ReqCtx) -> Option<Arc<HostInjection>> {
    if !ctx.is_document {
        return None;
    }
    if let Some(page) = &ctx.page_host {
        if is_allowlisted(page) {
            return None;
        }
    }
    let entry = host_payload(host);
    if entry.payload.disabled {
        return None;
    }
    Some(entry)
}

/// Response headers for an injected document: fixed Content-Length and a
/// CSP that admits exactly the injected script and stylesheet.
/// The page's injection plus, when userscripts match the page, a tag that
/// loads their bundle. Returns the HTML and the CSP allowance it needs.
fn page_injection(inj: &crate::page::Injection, scheme: &str, host: &str, path: &str, ctx: &crate::page::ReqCtx) -> (Vec<u8>, Option<(String, String)>) {
    let is_frame = matches!(ctx.dest.as_str(), "iframe" | "frame");
    let url = format!("{scheme}://{host}{path}");
    let bundle = crate::userscripts::bundle_path_for(&url, is_frame);
    let assistant = if is_frame { None } else { assistant_loader(host) };
    if bundle.is_none() && assistant.is_none() {
        return (inj.html.clone(), None);
    }
    let nonce = crate::page::random_nonce();
    let mut html = inj.html.clone();
    for src in bundle.iter().chain(assistant.iter()) {
        html.extend_from_slice(format!("<script nonce=\"{nonce}\" src=\"{src}\"></script>").as_bytes());
    }
    (html, Some((nonce, format!("{scheme}://{host}/__cleannet__/"))))
}

/// Serve CleanNet's own same-origin files (the shared page stylesheet and
/// userscript bundles). Returns None for other paths.
fn local_page_file(path: &str, host: &str, scheme: &str, keep_alive: bool) -> Option<Vec<u8>> {
    let conn = if keep_alive { "keep-alive" } else { "close" };
    if path.starts_with(ASSISTANT_PATH) {
        let body = assistant_script(path, host, scheme);
        let mut out = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/javascript; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: {conn}\r\n\r\n",
            body.len()
        )
        .into_bytes();
        out.extend_from_slice(body.as_bytes());
        return Some(out);
    }
    if path.starts_with(ASSISTANT_ACT_PATH) {
        let (code, value) = assistant_action(path, host);
        let body = value.to_string();
        let reason = match code {
            200 => "OK",
            400 => "Bad Request",
            403 => "Forbidden",
            _ => "Not Found",
        };
        let mut out = format!(
            "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: {conn}\r\n\r\n",
            body.len()
        )
        .into_bytes();
        out.extend_from_slice(body.as_bytes());
        return Some(out);
    }
    if path.starts_with(GENERIC_CSS_PATH) {
        let generic = shared_generic_css();
        let mut out = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/css; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: public, max-age=604800, immutable\r\nAccess-Control-Allow-Origin: *\r\nConnection: {conn}\r\n\r\n",
            generic.1.len()
        )
        .into_bytes();
        out.extend_from_slice(generic.1.as_bytes());
        return Some(out);
    }
    if path.starts_with(crate::userscripts::BUNDLE_PATH) {
        let body = crate::userscripts::bundle(path).map(|b| b.to_string()).unwrap_or_default();
        let cache = if body.is_empty() { "no-store" } else { "public, max-age=86400" };
        let mut out = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/javascript; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: {cache}\r\nX-Content-Type-Options: nosniff\r\nConnection: {conn}\r\n\r\n",
            body.len()
        )
        .into_bytes();
        out.extend_from_slice(body.as_bytes());
        return Some(out);
    }
    None
}

/// A response head with caching turned off (`Cache-Control: no-store`, no
/// validators). The head excludes the blank line that ends it.
fn uncacheable_head(head: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(head);
    let mut out = String::with_capacity(text.len() + 32);
    for (i, line) in text.split("\r\n").enumerate() {
        if i > 0 {
            let name = line.split(':').next().unwrap_or("").trim().to_ascii_lowercase();
            if matches!(name.as_str(), "cache-control" | "etag" | "last-modified" | "expires" | "age" | "pragma") {
                continue;
            }
            out.push_str("\r\n");
        }
        out.push_str(line);
    }
    out.push_str("\r\nCache-Control: no-store");
    out.into_bytes()
}

fn rewrite_injected_head(head: &[u8], extra_len: usize, inj: &crate::page::Injection, host: &str, scheme: &str, script_ext: Option<(&str, &str)>) -> Vec<u8> {
    let text = String::from_utf8_lossy(head);
    let style_url = format!("{scheme}://{host}/__cleannet__/");
    let mut out = String::with_capacity(text.len() + 256);
    let mut saw_cache_control = false;
    for (i, line) in text.split("\r\n").enumerate() {
        if i == 0 {
            out.push_str(line);
            out.push_str("\r\n");
            continue;
        }
        let Some((name, value)) = line.split_once(':') else {
            out.push_str(line);
            out.push_str("\r\n");
            continue;
        };
        let lname = name.trim().to_ascii_lowercase();
        match lname.as_str() {
            "content-length" => {
                let len = value.trim().parse::<usize>().unwrap_or(0) + extra_len;
                out.push_str(&format!("{name}: {len}\r\n"));
            }
            // The injected page carries this moment's rules and one-time
            // tokens: the browser must fetch it again rather than reuse
            // (or revalidate) a stored copy.
            "content-md5" | "digest" | "repr-digest" | "content-digest" | "etag" | "last-modified" | "expires" | "age" => {}
            "cache-control" => {
                out.push_str("Cache-Control: no-store\r\n");
                saw_cache_control = true;
            }
            "content-security-policy" => {
                let patched = crate::page::patch_csp(value.trim(), &inj.script_hash, &inj.style_hash, &style_url, script_ext);
                out.push_str(&format!("{name}: {patched}\r\n"));
            }
            _ => {
                out.push_str(line);
                out.push_str("\r\n");
            }
        }
    }
    if !saw_cache_control {
        out.push_str("Cache-Control: no-store\r\n");
    }
    out.push_str("\r\n");
    out.into_bytes()
}

fn is_html_response(headers: &[(String, String)]) -> bool {
    let ct = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| v.to_ascii_lowercase())
        .unwrap_or_default();
    let encoding_ok = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-encoding"))
        .map(|(_, v)| {
            let v = v.trim().to_ascii_lowercase();
            v.is_empty() || v == "identity"
        })
        .unwrap_or(true);
    encoding_ok && (ct.starts_with("text/html") || ct.starts_with("application/xhtml+xml"))
}

fn write_chunk<W: Write>(writer: &mut W, data: &[u8]) -> std::io::Result<()> {
    if data.is_empty() {
        return Ok(());
    }
    writer.write_all(format!("{:x}\r\n", data.len()).as_bytes())?;
    writer.write_all(data)?;
    writer.write_all(b"\r\n")
}

fn spliced(buf: &[u8], pos: usize, inj: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(buf.len() + inj.len());
    out.extend_from_slice(&buf[..pos]);
    out.extend_from_slice(inj);
    out.extend_from_slice(&buf[pos..]);
    out
}

/// Forward an HTML body, inserting `inj` after `<head>` (or the nearest safe
/// spot) and streaming the rest unchanged. Only the first part of the
/// document is buffered.
fn forward_with_injection<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    initial: &[u8],
    content_len: Option<u64>,
    is_chunked: bool,
    carry_out: &mut Vec<u8>,
    inj: &[u8],
) -> std::io::Result<(u64, bool)> {
    let mut tmp = [0u8; 16384];
    if is_chunked {
        let mut raw = initial.to_vec();
        let mut decoded: Vec<u8> = Vec::new();
        loop {
            let Some(size_line) = read_line_crlf(reader, &mut raw)? else {
                let pos = crate::page::injection_point(&decoded, true).unwrap_or(0);
                write_chunk(writer, &spliced(&decoded, pos, inj))?;
                return Ok((decoded.len() as u64, true));
            };
            let hex = size_line.split(';').next().unwrap_or("").trim().to_string();
            let size = usize::from_str_radix(&hex, 16)
                .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "invalid chunk size"))?;
            if size == 0 {
                let pos = crate::page::injection_point(&decoded, true).unwrap_or(0);
                write_chunk(writer, &spliced(&decoded, pos, inj))?;
                writer.write_all(b"0\r\n")?;
                loop {
                    let Some(trailer) = read_line_crlf(reader, &mut raw)? else {
                        return Ok((decoded.len() as u64, true));
                    };
                    writer.write_all(trailer.as_bytes())?;
                    writer.write_all(b"\r\n")?;
                    if trailer.is_empty() {
                        break;
                    }
                }
                *carry_out = raw;
                return Ok((decoded.len() as u64, false));
            }
            while raw.len() < size + 2 {
                let n = reader.read(&mut tmp)?;
                if n == 0 {
                    decoded.extend_from_slice(&raw[..raw.len().min(size)]);
                    let pos = crate::page::injection_point(&decoded, true).unwrap_or(0);
                    write_chunk(writer, &spliced(&decoded, pos, inj))?;
                    return Ok((decoded.len() as u64, true));
                }
                raw.extend_from_slice(&tmp[..n]);
            }
            decoded.extend_from_slice(&raw[..size]);
            raw.drain(..size + 2);
            if let Some(pos) = crate::page::injection_point(&decoded, false) {
                write_chunk(writer, &spliced(&decoded, pos, inj))?;
                let head_len = decoded.len() as u64;
                let (rest, eof) = forward_http_body(reader, writer, &raw, None, true, carry_out)?;
                return Ok((head_len + rest, eof));
            }
        }
    }

    // Length-delimited or close-delimited body.
    let mut buf: Vec<u8> = Vec::new();
    let limit = content_len.map(|l| l as usize);
    let take = limit.map(|l| l.min(initial.len())).unwrap_or(initial.len());
    buf.extend_from_slice(&initial[..take]);
    if take < initial.len() {
        *carry_out = initial[take..].to_vec();
    }
    let mut eof = false;
    let pos = loop {
        let complete = eof || limit.map(|l| buf.len() >= l).unwrap_or(false);
        if let Some(pos) = crate::page::injection_point(&buf, complete) {
            break pos;
        }
        let want = limit.map(|l| (l - buf.len()).min(tmp.len())).unwrap_or(tmp.len());
        let n = reader.read(&mut tmp[..want])?;
        if n == 0 {
            eof = true;
            continue;
        }
        buf.extend_from_slice(&tmp[..n]);
    };
    writer.write_all(&spliced(&buf, pos, inj))?;
    let sent = buf.len() as u64;
    if eof {
        return Ok((sent, true));
    }
    match limit {
        Some(l) => {
            let remaining = (l - buf.len()) as u64;
            if remaining == 0 {
                return Ok((sent, false));
            }
            let (rest, eof) = forward_http_body(reader, writer, &[], Some(remaining), false, carry_out)?;
            Ok((sent + rest, eof))
        }
        None => {
            let (rest, eof) = forward_http_body(reader, writer, &[], None, false, carry_out)?;
            Ok((sent + rest, eof))
        }
    }
}

/// A CONNECT to a blocked domain when HTTPS decryption is available: finish
/// the TLS handshake locally (no upstream connection is ever made) and answer
/// each request with a stand-in, so a blocked ad script "loads" as a no-op
/// instead of failing, which is what trips anti-adblock walls.
fn handle_blocked_tls(
    mut client: TcpStream,
    host: String,
    category: u8,
    app: String,
) -> std::io::Result<()> {
    crate::certs::install_tls_provider();
    client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")?;
    client.flush()?;
    let mut down_conn = match rustls::ServerConnection::new(server_tls_config(&host)) {
        Ok(c) => c,
        Err(_) => return Ok(()),
    };
    if !accept_client_tls(&mut down_conn, &mut client, &app, &host) {
        return Ok(());
    }
    let _ = client.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = client.set_write_timeout(Some(Duration::from_secs(15)));
    let mut tls = rustls::StreamOwned::new(down_conn, client);
    let mut carry: Vec<u8> = Vec::new();
    loop {
        let started = now_millis();
        let Some((head_bytes, leftover)) = read_http_head(&mut tls, &mut carry)? else {
            break;
        };
        let head = String::from_utf8_lossy(&head_bytes).to_string();
        let mut lines = head.split("\r\n");
        let request_line = lines.next().unwrap_or("");
        let parts: Vec<&str> = request_line.split_whitespace().collect();
        if parts.len() < 2 {
            break;
        }
        let method = parts[0].to_ascii_uppercase();
        let path = strip_scheme_authority(parts[1]);
        let mut headers: HashMap<String, String> = HashMap::new();
        let mut header_list: Vec<(String, String)> = Vec::new();
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                let k = k.trim().to_ascii_lowercase();
                headers.insert(k.clone(), v.trim().to_string());
                header_list.push((k, v.trim().to_string()));
            }
        }
        let has_body = headers.get("content-length").map(|v| v.trim() != "0").unwrap_or(false)
            || headers.contains_key("transfer-encoding");
        let ctx = crate::page::request_ctx(&headers, &host, &method);
        let lower = path.to_ascii_lowercase();
        let resource = scoped_lookup(&host, &lower, &ctx).stand_in();
        bump_request(&app);
        bump_blocked(category, &app, &host);
        push_recent(&host, category, &app);
        let url = format!("https://{host}{path}");
        let response = blocked_response(&ctx, &host, category, resource.as_deref(), !has_body);
        let status = if response.starts_with(b"HTTP/1.1 200") { 200 } else { 403 };
        record_har(&method, &url, status, &header_list, &[], 0, started, &app, &host);
        if response.is_empty() {
            break; // close without an answer: a network error in the page
        }
        if tls.write_all(&response).is_err() {
            break;
        }
        let _ = tls.flush();
        if has_body || !leftover.is_empty() && method != "GET" {
            break;
        }
        if !leftover.is_empty() {
            carry.splice(0..0, leftover);
        }
    }
    Ok(())
}

// ---- Local API for the CleanNet Shield extension ----
//
// The extension talks to the desktop app on http://127.0.0.1:<port>/cleannet/
// to get each site's page rules (so it hides ads exactly like the proxy does,
// even without HTTPS decryption) and to send "block this element" and "don't
// filter this site" back to the app, like AdGuard's Browser Assistant.
// Web pages cannot use it: every call needs a custom header (which forces a
// CORS preflight that is refused) and a non-web Origin.

type EventSink = Box<dyn Fn(&str, serde_json::Value) + Send + Sync>;
static EVENT_SINK: OnceLock<EventSink> = OnceLock::new();

pub fn set_event_sink(sink: EventSink) {
    let _ = EVENT_SINK.set(sink);
}

fn emit_event(name: &str, value: serde_json::Value) {
    if let Some(sink) = EVENT_SINK.get() {
        sink(name, value);
    }
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

fn api_authorized(method: &str, headers: &HashMap<String, String>) -> bool {
    if method == "OPTIONS" {
        return false;
    }
    if headers.get("x-cleannet-client").map(|v| v.trim()) != Some("shield") {
        return false;
    }
    match headers.get("origin") {
        None => true,
        Some(o) => {
            let o = o.trim().to_ascii_lowercase();
            o.starts_with("chrome-extension://")
                || o.starts_with("moz-extension://")
                || o.starts_with("extension://")
                || o.starts_with("safari-web-extension://")
        }
    }
}

fn query_param(target: &str, key: &str) -> Option<String> {
    let query = target.split_once('?')?.1;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return Some(percent_decode(v));
        }
    }
    None
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(b) => {
                        out.push(b);
                        i += 3;
                        continue;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn api_json(client: &mut TcpStream, code: u16, value: &serde_json::Value) -> std::io::Result<()> {
    let body = serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string());
    let reason = if code == 200 { "OK" } else if code == 403 { "Forbidden" } else if code == 404 { "Not Found" } else { "Bad Request" };
    let response = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    client.write_all(response.as_bytes())?;
    client.flush()?;
    let _ = client.shutdown(Shutdown::Both);
    Ok(())
}

/// Whether the client behind a CONNECT can be expected to accept CleanNet's
/// certificate. On Linux it goes into the browsers' store, which curl, git, pip,
/// npm and other tools don't read, so they get a plain tunnel (domain blocking
/// still applies) instead of a certificate error.
///
/// Any other program that refuses the certificate is remembered and left alone
/// from its next connection on (see `CertRefusals`).
fn trusts_our_ca(headers: &HashMap<String, String>, app: &str, host: &str) -> bool {
    (!cfg!(target_os = "linux") || is_browser(headers)) && !lock(cert_refusals()).refuses(app, host)
}

/// Programs that refused CleanNet's certificate: their own certificate store
/// doesn't have it (Firefox, sandboxed browsers, many runtimes) or they pin a
/// site's certificate. Kept until protection restarts or the certificate changes.
#[derive(Default)]
struct CertRefusals {
    /// Apps that have accepted the certificate at least once.
    accepts: HashSet<String>,
    /// Apps that never accepted it.
    apps: HashSet<String>,
    /// Single sites, for apps that accept it elsewhere.
    sites: HashSet<(String, String)>,
}

impl CertRefusals {
    fn refuses(&self, app: &str, host: &str) -> bool {
        self.apps.contains(app) || self.sites.contains(&(app.to_string(), host.to_string()))
    }

    fn record(&mut self, app: &str, host: &str, accepted: bool) {
        if accepted {
            if !self.accepts.contains(app) {
                self.accepts.insert(app.to_string());
            }
            self.apps.remove(app);
        } else if app == "Unknown" || self.accepts.contains(app) {
            self.sites.insert((app.to_string(), host.to_string()));
        } else {
            self.apps.insert(app.to_string());
        }
    }
}

fn cert_refusals() -> &'static Mutex<CertRefusals> {
    static REFUSALS: OnceLock<Mutex<CertRefusals>> = OnceLock::new();
    REFUSALS.get_or_init(Default::default)
}

/// Try every program again (the certificate or the protection state changed).
pub(crate) fn forget_cert_refusals() {
    #[allow(unused_mut)]
    let mut fresh = CertRefusals::default();
    // Firefox reads only its own store; don't make its first page fail to find
    // out that the certificate isn't there.
    #[cfg(target_os = "linux")]
    if !crate::certs::firefox_has_ca() {
        fresh.apps.extend(["firefox", "firefox-bin", "firefox-esr"].map(String::from));
    }
    *lock(cert_refusals()) = fresh;
}

/// Finish the TLS handshake with the client and note whether it accepted
/// CleanNet's certificate. False when the connection is unusable.
fn accept_client_tls(conn: &mut rustls::ServerConnection, client: &mut TcpStream, app: &str, host: &str) -> bool {
    while conn.is_handshaking() {
        if let Err(e) = conn.complete_io(client) {
            if refused_certificate(&e) {
                lock(cert_refusals()).record(app, host, false);
            }
            return false;
        }
    }
    lock(cert_refusals()).record(app, host, true);
    true
}

fn refused_certificate(e: &std::io::Error) -> bool {
    use rustls::AlertDescription as A;
    matches!(
        e.get_ref().and_then(|e| e.downcast_ref::<rustls::Error>()),
        Some(rustls::Error::AlertReceived(A::UnknownCA | A::BadCertificate | A::CertificateUnknown))
    )
}

/// Browsers name themselves in the CONNECT request; tools send their own name
/// or none.
fn is_browser(headers: &HashMap<String, String>) -> bool {
    headers.get("user-agent").is_some_and(|ua| ua.starts_with("Mozilla/"))
}

fn decrypts_host(host: &str) -> bool {
    let s = state();
    s.running.load(Ordering::SeqCst)
        && s.https_filtering.load(Ordering::SeqCst)
        && s.https_decrypt.load(Ordering::SeqCst)
        && !is_allowlisted(host)
        && crate::certs::is_ca_installed()
}

fn handle_local_api(
    client: &mut TcpStream,
    method: &str,
    target: &str,
    headers: &HashMap<String, String>,
    body: &[u8],
) -> std::io::Result<()> {
    if !api_authorized(method, headers) {
        return api_json(client, 403, &serde_json::json!({ "error": "forbidden" }));
    }
    let s = state();
    let path = target.split('?').next().unwrap_or("");
    let version = s.rules_version.load(Ordering::SeqCst);
    match (method, path) {
        ("GET", "/cleannet/v1/hello") => api_json(
            client,
            200,
            &serde_json::json!({
                "app": "CleanNet",
                "version": env!("CARGO_PKG_VERSION"),
                "running": s.running.load(Ordering::SeqCst),
                "systemProxy": s.system_proxy.load(Ordering::SeqCst),
                "httpsDecrypt": s.https_decrypt.load(Ordering::SeqCst) && crate::certs::is_ca_installed(),
                "adBlocking": s.module_ads.load(Ordering::SeqCst),
                "rulesVersion": version,
                "stats": { "ads": lock(&s.counts).ads, "trackers": lock(&s.counts).trackers },
            }),
        ),
        ("GET", "/cleannet/v1/page") => {
            let host = query_param(target, "host").unwrap_or_default().to_ascii_lowercase();
            let Some(host) = normalize_domain(&host).or_else(|| (!host.is_empty()).then_some(host)) else {
                return api_json(client, 400, &serde_json::json!({ "error": "host required" }));
            };
            let allowlisted = is_allowlisted(&host);
            if allowlisted {
                return api_json(
                    client,
                    200,
                    &serde_json::json!({ "rulesVersion": version, "host": host, "allowlisted": true, "disabled": true }),
                );
            }
            let entry = host_payload(&host);
            let p = &entry.payload;
            let generic = if p.generic_hidden {
                serde_json::json!("none")
            } else if p.generic_css.is_empty() {
                serde_json::json!("shared")
            } else {
                serde_json::json!("inline")
            };
            api_json(
                client,
                200,
                &serde_json::json!({
                    "rulesVersion": version,
                    "host": host,
                    "allowlisted": false,
                    "disabled": p.disabled,
                    "css": p.specific_css,
                    "generic": generic,
                    "genericCss": p.generic_css,
                    "extended": p.extended,
                    "scriptlets": p.scriptlets.iter().map(|(n, a)| {
                        let mut v = vec![n.clone()];
                        v.extend(a.iter().cloned());
                        v
                    }).collect::<Vec<_>>(),
                    "popup": s.popup_guard.load(Ordering::SeqCst) && !p.disabled,
                    "proxyInjects": decrypts_host(&host),
                }),
            )
        }
        ("GET", "/cleannet/v1/generic") => {
            let generic = shared_generic_css();
            api_json(client, 200, &serde_json::json!({ "rulesVersion": generic.0, "css": generic.1 }))
        }
        ("GET", "/cleannet/v1/popups") => api_json(
            client,
            200,
            &serde_json::json!({ "rulesVersion": version, "domains": popup_domains() }),
        ),
        ("POST", "/cleannet/v1/rule") => {
            let value: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
            let rule = value.get("rule").and_then(|r| r.as_str()).unwrap_or("");
            match add_picked_rule(rule) {
                Ok(rule) => api_json(client, 200, &serde_json::json!({ "ok": true, "rule": rule })),
                Err((code, error)) => api_json(client, code, &serde_json::json!({ "error": error })),
            }
        }
        ("POST", "/cleannet/v1/allowlist") => {
            let value: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
            let host = value.get("host").and_then(|h| h.as_str()).unwrap_or("");
            let allow = value.get("allow").and_then(|a| a.as_bool()).unwrap_or(true);
            match set_site_allowed(host, allow) {
                Ok(host) => api_json(client, 200, &serde_json::json!({ "ok": true, "host": host, "allow": allow })),
                Err((code, error)) => api_json(client, code, &serde_json::json!({ "error": error })),
            }
        }
        ("POST", "/cleannet/v1/pause") => {
            let value: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
            let host = value.get("host").and_then(|h| h.as_str()).unwrap_or("");
            let secs = value.get("seconds").and_then(|v| v.as_u64()).unwrap_or(30);
            match pause_site(host, secs) {
                Ok(host) => api_json(client, 200, &serde_json::json!({ "ok": true, "host": host, "seconds": secs.clamp(1, 600) })),
                Err((code, error)) => api_json(client, code, &serde_json::json!({ "error": error })),
            }
        }
        _ => api_json(client, 404, &serde_json::json!({ "error": "not found" })),
    }
}

// ---- Windows system proxy ----

#[cfg(windows)]
const INTERNET_SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";

#[derive(Clone, Serialize, Deserialize)]
struct ProxyBackup {
    enable: Option<u32>,
    server: Option<String>,
    #[serde(rename = "override")]
    override_value: Option<String>,
    autoconfig: Option<String>,
    own_server: String,
}

fn backup_file() -> Option<PathBuf> {
    Some(paths::data_dir().join("proxy_backup.json"))
}

/// A backup written by the app before the CleanNet rename, so a crash during
/// that build can still be recovered after the upgrade.
#[cfg(windows)]
fn legacy_backup_file() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|p| PathBuf::from(p).join("KillAds").join("proxy_backup.json"))
}

#[cfg(not(windows))]
fn legacy_backup_file() -> Option<PathBuf> {
    None
}

fn save_backup(backup: &ProxyBackup) {
    if let Some(path) = backup_file() {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(backup) {
            let _ = std::fs::write(path, text);
        }
    }
}

fn read_backup() -> Option<ProxyBackup> {
    if let Some(path) = backup_file() {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(backup) = serde_json::from_str(&text) {
                return Some(backup);
            }
        }
    }
    let path = legacy_backup_file()?;
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn remove_backup() {
    if let Some(path) = backup_file() {
        let _ = std::fs::remove_file(path);
    }
    if let Some(path) = legacy_backup_file() {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(windows)]
fn snapshot_proxy(own_server: &str) -> Result<ProxyBackup, String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey_with_flags(INTERNET_SETTINGS, KEY_READ | KEY_WRITE)
        .map_err(|e| format!("cannot open Internet Settings: {e}"))?;
    Ok(ProxyBackup {
        enable: key.get_value("ProxyEnable").ok(),
        server: key.get_value("ProxyServer").ok(),
        override_value: key.get_value("ProxyOverride").ok(),
        autoconfig: key.get_value("AutoConfigURL").ok(),
        own_server: own_server.to_string(),
    })
}

#[cfg(windows)]
fn apply_system_proxy(port: u16) -> Result<(), String> {
    let s = state();
    let own_server = format!("127.0.0.1:{port}");
    if lock(&s.backup).is_none() {
        // Refuse to change the system proxy unless the previous configuration
        // can be restored afterwards.
        let backup = snapshot_proxy(&own_server)
            .map_err(|e| format!("cannot back up the current proxy settings: {e}"))?;
        save_backup(&backup);
        *lock(&s.backup) = Some(backup);
    } else if let Some(backup) = lock(&s.backup).as_mut() {
        // The proxy may have been rebound to a different port; crash recovery
        // compares ProxyServer with own_server, so keep it current.
        if backup.own_server != own_server {
            backup.own_server = own_server.clone();
            save_backup(backup);
        }
    }
    let result = (|| -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags(INTERNET_SETTINGS, KEY_READ | KEY_WRITE)
            .map_err(|e| format!("cannot open Internet Settings: {e}"))?;
        key.set_value("ProxyEnable", &1u32)
            .map_err(|e| format!("cannot set ProxyEnable: {e}"))?;
        key.set_value("ProxyServer", &own_server)
            .map_err(|e| format!("cannot set ProxyServer: {e}"))?;
        key.set_value("ProxyOverride", &"<local>")
            .map_err(|e| format!("cannot set ProxyOverride: {e}"))?;
        let _ = key.delete_value("AutoConfigURL");
        Ok(())
    })();
    if let Err(err) = result {
        // Roll back a partially applied change instead of leaving the user
        // with a half-written proxy configuration.
        if let Some(backup) = lock(&s.backup).take() {
            restore_proxy_values(&backup);
            remove_backup();
            notify_wininet();
        }
        return Err(err);
    }
    s.system_proxy.store(true, Ordering::SeqCst);
    notify_wininet();
    Ok(())
}

// ---- macOS system proxy ----

#[cfg(target_os = "macos")]
#[derive(Clone, Default, Serialize, Deserialize)]
struct MacProxyState {
    enabled: bool,
    server: String,
    port: u16,
}

#[cfg(target_os = "macos")]
#[derive(Default, Serialize, Deserialize)]
struct MacProxyBackup {
    web: HashMap<String, MacProxyState>,
    secure: HashMap<String, MacProxyState>,
    bypass: HashMap<String, Vec<String>>,
}

#[cfg(target_os = "macos")]
fn mac_proxy_file() -> PathBuf {
    paths::data_dir().join("proxy_backup_macos.json")
}

#[cfg(target_os = "macos")]
fn networksetup(args: &[&str]) -> Result<String, String> {
    let output = std::process::Command::new("networksetup")
        .args(args)
        .output()
        .map_err(|e| format!("networksetup is unavailable: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

#[cfg(target_os = "macos")]
fn mac_services() -> Result<Vec<String>, String> {
    let text = networksetup(&["-listallnetworkservices"])?;
    let services: Vec<String> = text
        .lines()
        .skip(1)
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('*'))
        .map(ToOwned::to_owned)
        .collect();
    if services.is_empty() {
        return Err("macOS did not report an active network service.".to_string());
    }
    Ok(services)
}

#[cfg(target_os = "macos")]
fn parse_mac_proxy(text: &str) -> MacProxyState {
    let mut state = MacProxyState::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        match key.trim() {
            "Enabled" => state.enabled = value.eq_ignore_ascii_case("yes"),
            "Server" => state.server = value.to_string(),
            "Port" => state.port = value.parse().unwrap_or(0),
            _ => {}
        }
    }
    state
}

#[cfg(target_os = "macos")]
fn mac_proxy(service: &str, secure: bool) -> Result<MacProxyState, String> {
    let flag = if secure { "-getsecurewebproxy" } else { "-getwebproxy" };
    Ok(parse_mac_proxy(&networksetup(&[flag, service])?))
}

#[cfg(target_os = "macos")]
fn set_mac_proxy(service: &str, secure: bool, host: &str, port: u16) -> Result<(), String> {
    let flag = if secure { "-setsecurewebproxy" } else { "-setwebproxy" };
    networksetup(&[flag, service, host, &port.to_string()])?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn set_mac_proxy_state(service: &str, secure: bool, on: bool) {
    let flag = if secure {
        "-setsecurewebproxystate"
    } else {
        "-setwebproxystate"
    };
    let _ = networksetup(&[flag, service, if on { "on" } else { "off" }]);
}

#[cfg(target_os = "macos")]
fn restore_mac_backup(backup: &MacProxyBackup) {
    for (service, state) in &backup.web {
        if state.enabled {
            let _ = set_mac_proxy(service, false, &state.server, state.port);
            set_mac_proxy_state(service, false, true);
        } else {
            set_mac_proxy_state(service, false, false);
        }
    }
    for (service, state) in &backup.secure {
        if state.enabled {
            let _ = set_mac_proxy(service, true, &state.server, state.port);
            set_mac_proxy_state(service, true, true);
        } else {
            set_mac_proxy_state(service, true, false);
        }
    }
    for (service, domains) in &backup.bypass {
        if domains.is_empty() {
            let _ = networksetup(&["-setproxybypassdomains", service, "Empty"]);
        } else {
            let mut args = vec!["-setproxybypassdomains", service.as_str()];
            args.extend(domains.iter().map(String::as_str));
            let _ = networksetup(&args);
        }
    }
}

#[cfg(target_os = "macos")]
fn apply_system_proxy(port: u16) -> Result<(), String> {
    let services = mac_services()?;
    let mut backup = MacProxyBackup::default();
    for service in &services {
        backup.web.insert(service.clone(), mac_proxy(service, false)?);
        backup.secure.insert(service.clone(), mac_proxy(service, true)?);
        let text = networksetup(&["-getproxybypassdomains", service]).unwrap_or_default();
        let domains: Vec<String> = if text.contains("There aren't any") {
            Vec::new()
        } else {
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(ToOwned::to_owned)
                .collect()
        };
        backup.bypass.insert(service.clone(), domains);
    }
    let path = mac_proxy_file();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(&backup) {
        let _ = std::fs::write(&path, text);
    }
    for service in &services {
        if let Err(err) = set_mac_proxy(service, false, "127.0.0.1", port)
            .and_then(|_| {
                set_mac_proxy_state(service, false, true);
                set_mac_proxy(service, true, "127.0.0.1", port)
            })
            .and_then(|_| {
                set_mac_proxy_state(service, true, true);
                Ok(())
            })
        {
            restore_mac_backup(&backup);
            let _ = std::fs::remove_file(&path);
            return Err(err);
        }
        // Keep loopback traffic away from the proxy.
        let _ = networksetup(&[
            "-setproxybypassdomains",
            service,
            "127.0.0.1",
            "localhost",
            "::1",
        ]);
    }
    state().system_proxy.store(true, Ordering::SeqCst);
    Ok(())
}

#[cfg(target_os = "macos")]
fn clear_system_proxy() {
    let path = mac_proxy_file();
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(backup) = serde_json::from_str::<MacProxyBackup>(&text) {
            let services = mac_services().unwrap_or_default();
            let ours = services.iter().any(|service| {
                mac_proxy(service, false)
                    .map(|state| state.server == "127.0.0.1")
                    .unwrap_or(false)
            });
            if ours {
                restore_mac_backup(&backup);
            }
        }
    }
    let _ = std::fs::remove_file(&path);
    state().system_proxy.store(false, Ordering::SeqCst);
}

// ---- Linux (GNOME) system proxy ----

#[cfg(all(unix, not(target_os = "macos")))]
#[derive(Serialize, Deserialize)]
struct LinuxProxyBackup {
    mode: String,
    http_host: String,
    http_port: String,
    https_host: String,
    https_port: String,
    ignore_hosts: String,
}

#[cfg(all(unix, not(target_os = "macos")))]
fn linux_proxy_file() -> PathBuf {
    paths::data_dir().join("proxy_backup_linux.json")
}

#[cfg(all(unix, not(target_os = "macos")))]
fn gsettings_get(schema: &str, key: &str) -> Result<String, String> {
    let output = std::process::Command::new("gsettings")
        .args(["get", schema, key])
        .output()
        .map_err(|e| format!("gsettings is unavailable: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn gsettings_set(schema: &str, key: &str, value: &str) -> Result<(), String> {
    let output = std::process::Command::new("gsettings")
        .args(["set", schema, key, value])
        .output()
        .map_err(|e| format!("gsettings is unavailable: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn linux_proxy_state() -> Result<LinuxProxyBackup, String> {
    Ok(LinuxProxyBackup {
        mode: gsettings_get("org.gnome.system.proxy", "mode")?,
        http_host: gsettings_get("org.gnome.system.proxy.http", "host")?,
        http_port: gsettings_get("org.gnome.system.proxy.http", "port")?,
        https_host: gsettings_get("org.gnome.system.proxy.https", "host")?,
        https_port: gsettings_get("org.gnome.system.proxy.https", "port")?,
        ignore_hosts: gsettings_get("org.gnome.system.proxy", "ignore-hosts")?,
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn restore_linux_proxy(backup: &LinuxProxyBackup) {
    let _ = gsettings_set("org.gnome.system.proxy.http", "host", &backup.http_host);
    let _ = gsettings_set("org.gnome.system.proxy.http", "port", &backup.http_port);
    let _ = gsettings_set("org.gnome.system.proxy.https", "host", &backup.https_host);
    let _ = gsettings_set("org.gnome.system.proxy.https", "port", &backup.https_port);
    let _ = gsettings_set("org.gnome.system.proxy", "ignore-hosts", &backup.ignore_hosts);
    let _ = gsettings_set("org.gnome.system.proxy", "mode", &backup.mode);
}

#[cfg(all(unix, not(target_os = "macos")))]
fn apply_system_proxy(port: u16) -> Result<(), String> {
    let backup = linux_proxy_state()?;
    let path = linux_proxy_file();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(&backup) {
        let _ = std::fs::write(&path, text);
    }
    let result = gsettings_set("org.gnome.system.proxy", "mode", "'manual'")
        .and_then(|_| gsettings_set("org.gnome.system.proxy.http", "host", "'127.0.0.1'"))
        .and_then(|_| {
            gsettings_set(
                "org.gnome.system.proxy.http",
                "port",
                &port.to_string(),
            )
        })
        .and_then(|_| gsettings_set("org.gnome.system.proxy.https", "host", "'127.0.0.1'"))
        .and_then(|_| {
            gsettings_set(
                "org.gnome.system.proxy.https",
                "port",
                &port.to_string(),
            )
        })
        .and_then(|_| {
            gsettings_set(
                "org.gnome.system.proxy",
                "ignore-hosts",
                "['localhost', '127.0.0.1', '::1']",
            )
        });
    if let Err(err) = result {
        restore_linux_proxy(&backup);
        let _ = std::fs::remove_file(&path);
        return Err(format!(
            "Could not apply the GNOME system proxy ({err}). Turn off \"Use system proxy\" and point apps at 127.0.0.1:{port} manually."
        ));
    }
    state().system_proxy.store(true, Ordering::SeqCst);
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn clear_system_proxy() {
    let path = linux_proxy_file();
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(backup) = serde_json::from_str::<LinuxProxyBackup>(&text) {
            let ours = gsettings_get("org.gnome.system.proxy.http", "host")
                .map(|host| host.contains("127.0.0.1"))
                .unwrap_or(false);
            if ours {
                restore_linux_proxy(&backup);
            }
        }
    }
    let _ = std::fs::remove_file(&path);
    state().system_proxy.store(false, Ordering::SeqCst);
}

#[cfg(windows)]
fn clear_system_proxy() {
    let s = state();
    let backup = lock(&s.backup).take().or_else(read_backup);
    if let Some(backup) = backup {
        // Do not clobber a proxy configuration the user (or another tool)
        // changed while CleanNet was running; restore only our own setting.
        let current = read_current_proxy_server();
        if current.as_deref() == Some(backup.own_server.as_str()) {
            restore_proxy_values(&backup);
        }
        remove_backup();
        notify_wininet();
    } else {
        // A crash can leave our proxy in the registry without a backup file.
        // Clear it only when the value is exactly our loopback address.
        let port = s.port.load(Ordering::SeqCst);
        if port != 0 {
            let own = format!("127.0.0.1:{port}");
            if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey_with_flags(INTERNET_SETTINGS, KEY_READ | KEY_WRITE)
            {
                let current: Option<String> = key.get_value("ProxyServer").ok();
                if current.as_deref() == Some(own.as_str()) {
                    let _ = key.set_value("ProxyEnable", &0u32);
                    let _ = key.delete_value("ProxyServer");
                    notify_wininet();
                }
            }
        }
    }
    s.system_proxy.store(false, Ordering::SeqCst);
}

#[cfg(windows)]
fn restore_proxy_values(backup: &ProxyBackup) {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(key) = hkcu.open_subkey_with_flags(INTERNET_SETTINGS, KEY_READ | KEY_WRITE) else {
        return;
    };
    match backup.enable {
        Some(value) => {
            let _ = key.set_value("ProxyEnable", &value);
        }
        None => {
            let _ = key.set_value("ProxyEnable", &0u32);
        }
    }
    match &backup.server {
        Some(value) => {
            let _ = key.set_value("ProxyServer", value);
        }
        None => {
            let _ = key.delete_value("ProxyServer");
        }
    }
    match &backup.override_value {
        Some(value) => {
            let _ = key.set_value("ProxyOverride", value);
        }
        None => {
            let _ = key.delete_value("ProxyOverride");
        }
    }
    match &backup.autoconfig {
        Some(value) => {
            let _ = key.set_value("AutoConfigURL", value);
        }
        None => {
            let _ = key.delete_value("AutoConfigURL");
        }
    }
}

fn custom_filter_dir() -> Option<PathBuf> {
    Some(paths::data_dir().join("filters"))
}

fn safe_filter_id(id: &str) -> Option<String> {
    let clean: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if clean.is_empty() || clean.len() > 64 {
        None
    } else {
        Some(clean)
    }
}

fn custom_filter_file(id: &str) -> Option<PathBuf> {
    let id = safe_filter_id(id)?;
    Some(custom_filter_dir()?.join(format!("{id}.txt")))
}

pub fn read_custom_filter(id: &str) -> Result<String, String> {
    let path = custom_filter_file(id).ok_or_else(|| "bad filter id".to_string())?;
    std::fs::read_to_string(path).map_err(|e| format!("read custom filter: {e}"))
}

fn count_filter_rules(text: &str) -> usize {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('!') && !l.starts_with('#'))
        .count()
}

/// Resolve the Windows-bundled curl client explicitly so a stray curl.exe
/// earlier in PATH cannot be executed instead.
pub fn curl_exe() -> std::ffi::OsString {
    #[cfg(windows)]
    {
        if let Some(root) = std::env::var_os("SystemRoot") {
            let path = PathBuf::from(root).join("System32").join("curl.exe");
            if path.is_file() {
                return path.into_os_string();
            }
        }
        return std::ffi::OsString::from("curl.exe");
    }
    #[cfg(not(windows))]
    {
        std::ffi::OsString::from("curl")
    }
}

fn save_custom_text(id: &str, text: &str) -> Result<usize, String> {
    let path = custom_filter_file(id).ok_or_else(|| "bad filter id".to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("create filter folder: {e}"))?;
    }
    std::fs::write(path, text).map_err(|e| format!("save custom filter: {e}"))?;
    invalidate_domain_cache();
    Ok(count_filter_rules(text))
}

pub fn save_custom_filter(id: &str, text: &str) -> Result<usize, String> {
    if text.trim().is_empty() {
        return Err("the filter is empty".to_string());
    }
    // An imported file has no address, so its `!#include` lines are skipped.
    let text = crate::listfmt::preprocess(text, None, &mut |_: &str| Err("no address".to_string()));
    save_custom_text(id, &text)
}

pub fn delete_custom_filter(id: &str) -> Result<(), String> {
    let Some(path) = custom_filter_file(id) else {
        return Ok(());
    };
    if path.exists() {
        std::fs::remove_file(path).map_err(|e| format!("delete custom filter: {e}"))?;
        invalidate_domain_cache();
    }
    Ok(())
}

/// Download a blocking list with the Windows curl client and store it next to
/// the other custom filters. HTTPS is required end to end so a network
/// attacker cannot inject rules into the list.
pub fn download_filter(id: &str, url: &str) -> Result<usize, String> {
    let url = url.trim();
    let text = fetch_list_text(url)?;
    // Resolve `!#if` blocks and same-site `!#include` files now, so the
    // stored copy holds every rule the list's authors meant to ship.
    let text = crate::listfmt::preprocess(&text, Some(url), &mut |u: &str| fetch_list_text(u));
    save_custom_text(id, &text)
}

/// Download one filter list over HTTPS (redirects included).
fn fetch_list_text(url: &str) -> Result<String, String> {
    if !url.starts_with("https://") {
        return Err("enter an https:// address".to_string());
    }
    let output = crate::system::background_command(curl_exe())
        .args([
            "--fail",
            "--location",
            "--silent",
            "--show-error",
            "--compressed",
            "--max-time",
            "90",
            "--max-filesize",
            "41943040",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            url,
        ])
        .output()
        .map_err(|e| format!("could not run curl: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "download failed".to_string()
        } else {
            err
        });
    }
    let text = String::from_utf8_lossy(&output.stdout).to_string();
    if text.trim().is_empty() {
        return Err("the downloaded list was empty".to_string());
    }
    let head = text.trim_start().chars().take(200).collect::<String>().to_ascii_lowercase();
    if head.starts_with("<!doctype") || head.starts_with("<html") {
        return Err("that address returned a web page, not a filter list".to_string());
    }
    Ok(text)
}

#[derive(Serialize)]
pub struct CustomFilterInfo {
    pub title: Option<String>,
    pub version: Option<String>,
    /// Update interval in seconds, from the list's `! Expires:` header.
    pub expires: Option<u64>,
    pub rules: usize,
}

/// Header details of a stored custom list.
pub fn custom_filter_info(id: &str) -> Result<CustomFilterInfo, String> {
    let text = read_custom_filter(id)?;
    Ok(CustomFilterInfo {
        title: crate::listfmt::title(&text),
        version: crate::listfmt::version(&text),
        expires: crate::listfmt::expires(&text),
        rules: count_filter_rules(&text),
    })
}

#[derive(Clone, Serialize)]
pub struct FilterInfo {
    pub filter_id: i64,
    pub title: String,
    pub version: String,
    pub rules: i64,
    pub updated: i64,
    pub database: String,
}

/// Metadata of CleanNet's own downloaded lists.
fn own_filter_info() -> Vec<FilterInfo> {
    let cat = crate::filters::catalog().unwrap_or_default();
    let mut out = Vec::new();
    for f in &cat.filters {
        if let Some(ls) = crate::filters::list_state(&f.filter_id.to_string()) {
            out.push(FilterInfo {
                filter_id: f.filter_id,
                title: f.name.clone(),
                version: ls.version,
                rules: ls.rules as i64,
                updated: ls.downloaded as i64,
                database: "standard".to_string(),
            });
        }
    }
    if let Some(ls) = crate::filters::list_state("dns") {
        out.push(FilterInfo {
            filter_id: 1,
            title: "AdGuard DNS filter".to_string(),
            version: ls.version,
            rules: ls.rules as i64,
            updated: ls.downloaded as i64,
            database: "dns".to_string(),
        });
    }
    out
}

/// Current metadata of the downloaded lists (and, for lists CleanNet has not
/// downloaded, an installed AdGuard database).
pub fn filter_catalog() -> Result<Vec<FilterInfo>, String> {
    let mut out = own_filter_info();
    let have: HashSet<(i64, String)> = out.iter().map(|f| (f.filter_id, f.database.clone())).collect();
    for (db, database) in [(FILTER_DB, "standard"), (DNS_FILTER_DB, "dns")] {
        let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
            | rusqlite::OpenFlags::SQLITE_OPEN_URI
            | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let Ok(conn) = rusqlite::Connection::open_with_flags(db, flags) else {
            continue;
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT f.filter_id, f.title, f.version, COALESCE(r.rules_count, 0), f.last_update_time
             FROM filter f LEFT JOIN rules_list r ON r.filter_id = f.filter_id
             WHERE f.is_installed <> 0",
        ) else {
            continue;
        };
        let Ok(rows) = stmt.query_map([], |row| {
            Ok(FilterInfo {
                filter_id: row.get(0)?,
                title: row.get(1)?,
                version: row.get(2)?,
                rules: row.get(3)?,
                updated: row.get(4)?,
                database: database.to_string(),
            })
        }) else {
            continue;
        };
        for row in rows.flatten() {
            if !have.contains(&(row.filter_id, row.database.clone())) {
                out.push(row);
            }
        }
    }
    Ok(out)
}

#[derive(Clone, Serialize)]
pub struct AvailableFilter {
    pub filter_id: i64,
    pub title: String,
    pub description: String,
    pub group_id: i64,
    pub group_name: String,
    pub version: String,
    pub rules: i64,
    pub has_rules: bool,
    pub installed: bool,
    pub trusted: bool,
    pub updated: i64,
    pub download_url: String,
}

/// Every filter in the local catalogue, installed or not, for the Filters
/// picker. Filters whose rules are already downloaded can be enabled directly;
/// the rest are fetched from their download URL.
pub fn available_filters() -> Result<Vec<AvailableFilter>, String> {
    if let Some(cat) = crate::filters::catalog() {
        let mut list: Vec<&crate::filters::CatalogFilter> = cat
            .filters
            .iter()
            .filter(|f| !f.deprecated && f.filter_id > 0)
            .collect();
        list.sort_by_key(|f| (f.group_id, f.display_number, f.filter_id));
        return Ok(list
            .into_iter()
            .map(|f| {
                let ls = crate::filters::list_state(&f.filter_id.to_string());
                AvailableFilter {
                    filter_id: f.filter_id,
                    title: f.name.clone(),
                    description: f.description.clone(),
                    group_id: f.group_id,
                    group_name: cat.group_name(f.group_id),
                    version: ls.as_ref().map(|l| l.version.clone()).unwrap_or_else(|| f.version.clone()),
                    rules: ls.as_ref().map(|l| l.rules as i64).unwrap_or(0),
                    // Every catalogue list can be enabled: CleanNet downloads it.
                    has_rules: true,
                    installed: ls.is_some(),
                    trusted: f.trust_level == "full",
                    updated: ls.as_ref().map(|l| l.downloaded as i64).unwrap_or(0),
                    download_url: f.download_url.clone(),
                }
            })
            .collect());
    }
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
        | rusqlite::OpenFlags::SQLITE_OPEN_URI
        | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = rusqlite::Connection::open_with_flags(FILTER_DB, flags)
        .map_err(|e| format!("open filter database: {e}"))?;
    let mut stmt = conn
        .prepare(
            "SELECT f.filter_id, COALESCE(f.title, ''), COALESCE(f.description, ''), f.group_id,
                    COALESCE(g.name, 'Other'), COALESCE(f.version, ''),
                    COALESCE(r.rules_count, 0),
                    CASE WHEN r.filter_id IS NULL THEN 0 ELSE 1 END,
                    f.is_installed, f.is_trusted, f.last_update_time,
                    COALESCE(f.download_url, '')
             FROM filter f
             LEFT JOIN filter_group g ON g.group_id = f.group_id
             LEFT JOIN rules_list r ON r.filter_id = f.filter_id
             WHERE f.filter_id > 0
             ORDER BY f.group_id, f.display_number, f.filter_id",
        )
        .map_err(|e| format!("query filter catalogue: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok(AvailableFilter {
                filter_id: row.get(0)?,
                title: row.get(1)?,
                description: row.get(2)?,
                group_id: row.get(3)?,
                group_name: row.get(4)?,
                version: row.get(5)?,
                rules: row.get(6)?,
                has_rules: row.get::<_, i64>(7)? != 0,
                installed: row.get::<_, i64>(8)? != 0,
                trusted: row.get::<_, i64>(9)? != 0,
                updated: row.get(10)?,
                download_url: row.get(11)?,
            })
        })
        .map_err(|e| format!("read filter catalogue: {e}"))?;
    Ok(rows.flatten().collect())
}

pub fn set_privacy_options(options: PrivacyOptions) -> Status {
    *lock(&state().privacy) = options;
    status()
}

#[cfg(windows)]
fn read_current_proxy_server() -> Option<String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu.open_subkey_with_flags(INTERNET_SETTINGS, KEY_READ).ok()?;
    key.get_value("ProxyServer").ok()
}

/// Restore a proxy left behind by an earlier crash, but only when the current
/// proxy is the one CleanNet wrote. Called before the window is created.
#[cfg(windows)]
pub fn recover_stale_proxy() {
    let Some(backup) = read_backup() else { return };
    let current = read_current_proxy_server();
    if current.as_deref() == Some(backup.own_server.as_str()) {
        restore_proxy_values(&backup);
        notify_wininet();
    }
    remove_backup();
}

#[cfg(not(windows))]
pub fn recover_stale_proxy() {
    // A saved backup means the previous session ended without restoring the
    // system proxy (crash or forced exit).
    clear_system_proxy();
}

/// Called when the app exits or the window closes.
pub fn shutdown() {
    let s = state();
    s.running.store(false, Ordering::SeqCst);
    save_statistics(s);
    save_har(s);
    #[cfg(windows)]
    if s.backup.lock().map(|b| b.is_some()).unwrap_or(false) || read_backup().is_some() {
        clear_system_proxy();
    }
    #[cfg(not(windows))]
    clear_system_proxy();
}

#[cfg(windows)]
fn notify_wininet() {
    #[link(name = "wininet")]
    extern "system" {
        fn InternetSetOptionW(
            handle: *mut core::ffi::c_void,
            option: u32,
            buffer: *mut core::ffi::c_void,
            length: u32,
        ) -> i32;
    }
    const INTERNET_OPTION_SETTINGS_CHANGED: u32 = 39;
    const INTERNET_OPTION_REFRESH: u32 = 37;
    unsafe {
        InternetSetOptionW(
            std::ptr::null_mut(),
            INTERNET_OPTION_SETTINGS_CHANGED,
            std::ptr::null_mut(),
            0,
        );
        InternetSetOptionW(
            std::ptr::null_mut(),
            INTERNET_OPTION_REFRESH,
            std::ptr::null_mut(),
            0,
        );
    }
}

#[cfg(not(windows))]
fn notify_wininet() {}

/// Client side of the connections to the proxy in a /proc/net/tcp table, as
/// (socket inode, client port).
#[cfg(any(target_os = "linux", test))]
fn proxy_clients(table: &str, proxy_port: u16) -> Vec<(u64, u16)> {
    let port = |address: &str| u16::from_str_radix(address.rsplit(':').next()?, 16).ok();
    table
        .lines()
        .skip(1)
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            let (local, remote, inode) = (port(f.get(1)?)?, port(f.get(2)?)?, f.get(9)?.parse().ok()?);
            (remote == proxy_port && inode != 0).then_some((inode, local))
        })
        .collect()
}

/// Linux connection owners: /proc/net/tcp gives the client socket's inode and
/// /proc/<pid>/fd the process holding it. Only this user's processes are
/// readable; the others stay "Unknown".
#[cfg(target_os = "linux")]
mod linux_proc {
    use std::collections::{HashMap, HashSet};

    pub fn snapshot_ports(proxy_port: u16, known: &HashMap<u16, u32>) -> HashMap<u16, u32> {
        let mut ports = HashMap::new();
        let mut wanted: HashMap<u64, u16> = ["/proc/net/tcp", "/proc/net/tcp6"]
            .iter()
            .filter_map(|table| std::fs::read_to_string(table).ok())
            .flat_map(|table| super::proxy_clients(&table, proxy_port))
            .collect();
        // Recent owners first: usually the browser again, which saves reading
        // every other process.
        let recent: HashSet<u32> = known.values().copied().collect();
        let others = std::fs::read_dir("/proc")
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
            .filter(|pid| !recent.contains(pid));
        for pid in recent.iter().copied().chain(others) {
            if wanted.is_empty() {
                break;
            }
            let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else { continue };
            for fd in fds.flatten() {
                let Ok(link) = std::fs::read_link(fd.path()) else { continue };
                let inode = link
                    .to_str()
                    .and_then(|l| l.strip_prefix("socket:[")?.strip_suffix(']')?.parse::<u64>().ok());
                if let Some(port) = inode.and_then(|i| wanted.remove(&i)) {
                    ports.insert(port, pid);
                }
            }
        }
        ports
    }

    pub fn process_name(pid: u32) -> Option<String> {
        let exe = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
        let name = exe.file_name()?.to_str()?;
        // An app updated while it runs reads "name (deleted)".
        Some(name.strip_suffix(" (deleted)").unwrap_or(name).to_string())
    }
}

/// Windows TCP owner lookup: maps the client's local port (its side of the
/// connection to the proxy) to the owning process, then to the executable name.
#[cfg(windows)]
mod win_proc {
    use std::collections::HashMap;
    use std::ffi::c_void;

    type Handle = isize;

    #[repr(C)]
    struct MibTcpRowOwnerPid {
        state: u32,
        local_addr: u32,
        local_port: u32,
        remote_addr: u32,
        remote_port: u32,
        pid: u32,
    }

    #[link(name = "iphlpapi")]
    extern "system" {
        fn GetExtendedTcpTable(
            table: *mut c_void,
            size: *mut u32,
            order: i32,
            af: u32,
            table_class: u32,
            reserved: u32,
        ) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn CloseHandle(handle: Handle) -> i32;
        fn QueryFullProcessImageNameW(
            process: Handle,
            flags: u32,
            name: *mut u16,
            size: *mut u32,
        ) -> i32;
    }

    const AF_INET: u32 = 2;
    const TCP_TABLE_OWNER_PID_ALL: u32 = 5;
    const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    pub fn snapshot_ports() -> HashMap<u16, u32> {
        let mut ports = HashMap::new();
        unsafe {
            let mut size: u32 = 0;
            let result = GetExtendedTcpTable(
                std::ptr::null_mut(),
                &mut size,
                0,
                AF_INET,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            );
            if result != ERROR_INSUFFICIENT_BUFFER && result != 0 {
                return ports;
            }
            if size == 0 {
                return ports;
            }
            let mut buffer = vec![0u8; size as usize];
            let result = GetExtendedTcpTable(
                buffer.as_mut_ptr() as *mut c_void,
                &mut size,
                0,
                AF_INET,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            );
            if result != 0 {
                return ports;
            }
            let entries = *(buffer.as_ptr() as *const u32) as usize;
            let rows = buffer.as_ptr().add(4) as *const MibTcpRowOwnerPid;
            for index in 0..entries {
                let row = &*rows.add(index);
                let port = u16::from_be((row.local_port & 0xffff) as u16);
                if port != 0 {
                    ports.insert(port, row.pid);
                }
            }
        }
        ports
    }

    pub fn process_name(pid: u32) -> Option<String> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle == 0 {
                return None;
            }
            let mut buffer = [0u16; 1024];
            let mut size = buffer.len() as u32;
            let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut size);
            let _ = CloseHandle(handle);
            if ok == 0 || size == 0 {
                return None;
            }
            let path = String::from_utf16_lossy(&buffer[..size as usize]);
            let name = path
                .rsplit(|c| c == '\\' || c == '/')
                .next()
                .unwrap_or(path.as_str())
                .to_string();
            if name.is_empty() { None } else { Some(name) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_browsers_count_as_browsers() {
        let ua = |v: &str| HashMap::from([("user-agent".to_string(), v.to_string())]);
        assert!(is_browser(&ua("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/158.0.0.0 Safari/537.36")));
        for tool in ["curl/8.20.0", "Wget/1.25.0", "git/2.55.0", ""] {
            assert!(!is_browser(&ua(tool)), "{tool}");
        }
        assert!(!is_browser(&HashMap::new()));
    }

    #[test]
    fn apps_that_refuse_the_certificate_are_left_alone() {
        let mut r = CertRefusals::default();
        r.record("firefox", "example.com", false);
        assert!(r.refuses("firefox", "other.com"), "never accepted it: skip the app");
        assert!(!r.refuses("chrome", "example.com"));
        r.record("chrome", "example.com", true);
        r.record("chrome", "pinned.com", false);
        assert!(r.refuses("chrome", "pinned.com"));
        assert!(!r.refuses("chrome", "example.com"), "one pinned site doesn't stop filtering");
        r.record("Unknown", "a.com", false);
        assert!(!r.refuses("Unknown", "b.com"), "unknown apps are not one app");
        r.record("firefox", "example.com", true);
        assert!(!r.refuses("firefox", "example.com"), "certificate imported since");
    }

    #[test]
    fn a_refused_certificate_is_recognised_from_the_handshake() {
        let refuse = |roots: rustls::RootCertStore| {
            crate::certs::install_tls_provider();
            let key = rcgen::KeyPair::generate().unwrap();
            let cert = rcgen::CertificateParams::new(vec!["example.com".to_string()]).unwrap().self_signed(&key).unwrap();
            let key = rustls_pki_types::PrivateKeyDer::Pkcs8(key.serialize_der().into());
            let server = rustls::ServerConfig::builder().with_no_client_auth().with_single_cert(vec![cert.der().clone()], key).unwrap();
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let client = std::thread::spawn(move || {
                let cfg = rustls::ClientConfig::builder().with_root_certificates(roots).with_no_client_auth();
                let mut conn = rustls::ClientConnection::new(Arc::new(cfg), "example.com".try_into().unwrap()).unwrap();
                let mut tcp = TcpStream::connect(address).unwrap();
                while conn.is_handshaking() {
                    if conn.complete_io(&mut tcp).is_err() {
                        break;
                    }
                }
            });
            let (mut tcp, _) = listener.accept().unwrap();
            let mut conn = rustls::ServerConnection::new(Arc::new(server)).unwrap();
            let mut result = Ok((0, 0));
            while conn.is_handshaking() && result.is_ok() {
                result = conn.complete_io(&mut tcp);
            }
            client.join().unwrap();
            result.unwrap_err()
        };
        assert!(refused_certificate(&refuse(rustls::RootCertStore::empty())));
        assert!(!refused_certificate(&std::io::Error::from(std::io::ErrorKind::ConnectionReset)));
    }

    #[test]
    fn proxy_clients_are_read_from_proc_net_tcp() {
        // The proxy on 49037 (BF8D): its listener, its own side of a
        // connection, the client's side (port 40000) and an unrelated socket.
        let table = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
   0: 0100007F:BF8D 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 967320 1 0000000000000000 100 0 0 10 0\n\
   1: 0100007F:BF8D 0100007F:9C40 01 00000000:00000000 00:00000000 00000000  1000        0 967321 1 0000000000000000 20 4 30 10 -1\n\
   2: 0100007F:9C40 0100007F:BF8D 01 00000000:00000000 00:00000000 00000000  1000        0 967322 1 0000000000000000 20 4 30 10 -1\n\
   3: 0100007F:9C41 0100007F:BF8D 06 00000000:00000000 03:00000000 00000000     0        0 0 3 0000000000000000\n\
   4: 0501A8C0:9C42 08080808:01BB 01 00000000:00000000 00:00000000 00000000  1000        0 967323 1 0000000000000000 20 4 30 10 -1\n";
        assert_eq!(proxy_clients(table, 49037), vec![(967322, 40000)]);
    }

    #[test]
    fn normalize_domain_accepts_hosts() {
        assert_eq!(normalize_domain("Example.COM.").as_deref(), Some("example.com"));
        assert_eq!(normalize_domain(".ads.example.com").as_deref(), Some("ads.example.com"));
        assert_eq!(normalize_domain("example.com:8080").as_deref(), Some("example.com"));
    }

    #[test]
    fn normalize_domain_rejects_non_hosts() {
        assert!(normalize_domain("").is_none());
        assert!(normalize_domain("localhost").is_none());
        assert!(normalize_domain("127.0.0.1").is_none());
        assert!(normalize_domain("*.example.com").is_none());
        assert!(normalize_domain("http://example.com/x").is_none());
        assert!(normalize_domain("example.c").is_none());
        assert!(normalize_domain(&"a".repeat(300)).is_none());
    }

    #[test]
    fn block_rules_stay_conservative() {
        assert_eq!(
            block_rule_domain("||ads.example.com^").as_deref(),
            Some("ads.example.com")
        );
        assert_eq!(
            block_rule_domain("||example.com^$script").as_deref(),
            Some("example.com")
        );
        // Popup and third-party rules never become whole-site blocks here;
        // parse_filter_text routes them (see popup_and_third_party_rules_...).
        assert!(block_rule_domain("||example.com^$script,third-party").is_none());
        assert!(block_rule_domain("||popads.example^$popup").is_none());
        assert_eq!(
            block_rule_domain("0.0.0.0 ads.example.com").as_deref(),
            Some("ads.example.com")
        );
        assert_eq!(block_rule_domain("0.0.0.0\tads.example.com # tracker").as_deref(), Some("ads.example.com"));
        assert_eq!(block_rule_domain(":: ads.example.com").as_deref(), Some("ads.example.com"));
        assert_eq!(block_rule_domain("*.ads.example.com").as_deref(), Some("ads.example.com"));
        assert!(block_rule_domain("127.0.0.1 localhost").is_none());
        assert!(block_rule_domain("0.0.0.0 0.0.0.0").is_none());
        assert!(block_rule_domain("::1 localhost").is_none());
        assert!(block_rule_domain("||example.com/path").is_none());
        assert!(block_rule_domain("||example.com^$redirect=noop").is_none());
        assert!(block_rule_domain("||example.com^$domain=foo.com").is_none());
        assert!(block_rule_domain("/banner/*").is_none());
        assert!(block_rule_domain("! comment").is_none());
    }

    #[test]
    fn popup_third_party_and_redirect_rules_are_routed_not_site_blocked() {
        let mut map = HashMap::new();
        let mut exceptions = HashSet::new();
        let mut url_block: UrlRuleMap = HashMap::new();
        let mut url_allow: UrlAllowMap = HashMap::new();
        let mut extras = ParseExtras { trusted: true, ..ParseExtras::default() };
        parse_filter_text(
            "||popads.example^$popup\n||cdn.example^$third-party\n||widgets.example^$script,third-party\n||ads.example^\n||imasdk.googleapis.com/js/sdkloader/ima3.js$script,redirect=google-ima3\n||tracker.example^$redirect-rule=noopjs\nexample.com##.ad\n@@||trusted.example^$document",
            1,
            &mut map,
            &mut exceptions,
            &mut url_block,
            &mut url_allow,
            &mut extras,
        );
        assert!(!map.contains_key("popads.example"), "popup targets are not site blocks");
        assert!(!map.contains_key("cdn.example"), "third-party rules are not site blocks");
        assert_eq!(extras.third_party.get("cdn.example"), Some(&1));
        assert_eq!(extras.third_party.get("widgets.example"), Some(&1));
        assert_eq!(map.get("ads.example"), Some(&1));
        assert!(exceptions.contains("trusted.example"));
        let ima = &extras.redirects["imasdk.googleapis.com"][0];
        assert_eq!(ima.resource(), "google-ima3");
        assert_eq!(ima.path, "/js/sdkloader/ima3.js");
        assert_eq!(ima.dests, vec!["script"]);
        assert_eq!(ima.action, ScopedAction::Redirect { resource: "google-ima3".into(), only_if_blocked: false });
        assert!(matches!(extras.redirects["tracker.example"][0].action, ScopedAction::Redirect { only_if_blocked: true, .. }));
        assert!(extras.cosmetic.popup_domains().contains("popads.example"));
    }

    /// Downloads real third-party lists (set CLEARNET_DATA_DIR to a scratch
    /// folder): `cargo test --release live_custom_lists -- --ignored`.
    #[test]
    #[ignore]
    fn live_custom_lists() {
        for (id, url) in [
            ("live-ubo", "https://ublockorigin.github.io/uAssets/filters/filters.txt"),
            ("live-fanboy", "https://secure.fanboy.co.nz/fanboy-annoyance.txt"),
            ("live-hosts", "https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts"),
        ] {
            let started = std::time::Instant::now();
            let rules = download_filter(id, url).unwrap();
            let text = read_custom_filter(id).unwrap();
            let info = custom_filter_info(id).unwrap();
            let mut map = HashMap::new();
            let mut exc = HashSet::new();
            let (mut ub, mut ua) = (UrlRuleMap::new(), UrlAllowMap::new());
            let mut extras = ParseExtras::default();
            parse_filter_text(&text, 1, &mut map, &mut exc, &mut ub, &mut ua, &mut extras);
            println!(
                "{id}: {rules} rules in {:.1}s, title={:?} version={:?} expires={:?}, includes left={}, skipped={}, domains={} cosmetic hosts?",
                started.elapsed().as_secs_f32(),
                info.title,
                info.version,
                info.expires,
                text.lines().filter(|l| l.starts_with("!#include")).count(),
                text.lines().filter(|l| l.contains("CleanNet: ")).count(),
                map.len(),
            );
            assert!(!text.contains("\n!#if "), "directives resolved");
            assert!(map.len() > 10);
            assert!(!map.contains_key("localhost"));
        }
    }

    #[test]
    fn uncacheable_head_drops_validators() {
        let head = b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: max-age=600\r\nETag: \"x\"\r\nContent-Length: 5";
        let out = String::from_utf8(uncacheable_head(head)).unwrap();
        assert_eq!(out, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 5\r\nCache-Control: no-store");
    }

    #[test]
    fn assistant_tokens_are_bound_to_one_host() {
        let loader = issue_assistant_token("a.example", true);
        assert!(!take_assistant_token(&loader, "b.example", true));
        // A failed check still spends a loader token.
        assert!(!take_assistant_token(&loader, "a.example", true));
        let loader = issue_assistant_token("a.example", true);
        assert!(take_assistant_token(&loader, "a.example", true));
        assert!(!take_assistant_token(&loader, "a.example", true), "loader tokens are single use");
        let action = issue_assistant_token("a.example", false);
        assert!(take_assistant_token(&action, "a.example", false));
        assert!(take_assistant_token(&action, "a.example", false), "action tokens are reusable");
        assert!(!take_assistant_token(&action, "b.example", false));
        assert!(!take_assistant_token(&action, "a.example", true));
        let (code, _) = assistant_action(&format!("{ASSISTANT_ACT_PATH}{action}/filter?v=false"), "b.example");
        assert_eq!(code, 403);
        let (code, v) = assistant_action(&format!("{ASSISTANT_ACT_PATH}{action}/rule?v=a%7Bb"), "a.example");
        assert_eq!(code, 400, "{v}");
        let script = assistant_script(&format!("{ASSISTANT_PATH}{}.js", issue_assistant_token("a.example", true)), "a.example", "https");
        assert!(script.contains("cleannetAssistant({source:\"app\""));
        assert!(script.contains("https://a.example/__cleannet__/act/"));
        assert!(assistant_script(&format!("{ASSISTANT_PATH}{loader}.js"), "a.example", "https").is_empty());
    }

    #[test]
    fn site_scoped_rules_match_per_request() {
        let mut extras = ParseExtras::default();
        let (mut map, mut exceptions, mut url_block, mut url_allow) =
            (HashMap::new(), HashSet::new(), HashMap::new(), HashMap::new());
        parse_filter_text(
            "||cdn.example/ads/$script,domain=site.example|~safe.site.example\n@@||www.googletagmanager.com/gtm.js$domain=shop.example\n||img.example^$image,~third-party\n||x.example/a.js$script,csp=none,domain=a.example\n||y.example^$domain=b.*\n||z.example^$domain=c.example,important",
            1, &mut map, &mut exceptions, &mut url_block, &mut url_allow, &mut extras,
        );
        assert!(map.is_empty() && url_block.is_empty(), "scoped rules never become global blocks");
        assert!(!extras.redirects.contains_key("x.example"), "unknown modifiers are skipped");
        assert!(!extras.redirects.contains_key("y.example"), "wildcard TLD domains are skipped");
        let ads = &extras.redirects["cdn.example"][0];
        assert_eq!(ads.path, "/ads/");
        assert_eq!(ads.domains, vec!["site.example"]);
        assert_eq!(ads.not_domains, vec!["safe.site.example"]);
        let ctx = |dest: &str, page: Option<&str>, tp: Option<bool>| crate::page::ReqCtx {
            dest: dest.to_string(),
            third_party: tp,
            page_host: page.map(str::to_string),
            is_document: false,
        };
        assert!(scoped_rule_applies(ads, "/ads/x.js", "/ads/x.js", &ctx("script", Some("www.site.example"), Some(true))));
        assert!(!scoped_rule_applies(ads, "/ads/x.js", "/ads/x.js", &ctx("script", Some("safe.site.example"), Some(true))));
        assert!(!scoped_rule_applies(ads, "/ads/x.js", "/ads/x.js", &ctx("script", Some("other.example"), Some(true))));
        assert!(!scoped_rule_applies(ads, "/ads/x.js", "/ads/x.js", &ctx("image", Some("site.example"), Some(true))));
        assert!(!scoped_rule_applies(ads, "/ads/x.js", "/ads/x.js", &ctx("script", None, None)), "no page, no match");
        assert!(!scoped_rule_applies(ads, "/lib.js", "/lib.js", &ctx("script", Some("site.example"), Some(true))));
        assert!(!scoped_rule_applies(ads, "/ads/x.js", "/ads/x.js", &ctx("script", Some("notsite.example"), Some(true))));
        let gtm = &extras.redirects["www.googletagmanager.com"][0];
        assert_eq!(gtm.action, ScopedAction::Allow);
        assert!(scoped_rule_applies(gtm, "/gtm.js?id=1", "/gtm.js", &ctx("script", Some("shop.example"), Some(true))));
        let img = &extras.redirects["img.example"][0];
        assert_eq!(img.third_party, Some(false));
        assert!(!scoped_rule_applies(img, "/a.png", "/a.png", &ctx("image", Some("x.example"), Some(true))));
        assert!(extras.redirects["z.example"][0].important);
    }

    #[test]
    fn forwarded_headers_keep_the_browsers_name_case() {
        let headers = vec![
            ("User-Agent".to_string(), "Mozilla/5.0".to_string()),
            ("sec-ch-ua".to_string(), "\"Chromium\"".to_string()),
            ("Proxy-Connection".to_string(), "keep-alive".to_string()),
        ];
        let r = String::from_utf8(build_forwarded_request("GET", "/login", &headers, true, false)).unwrap();
        assert!(r.contains("\r\nUser-Agent: Mozilla/5.0\r\n"), "{r}");
        assert!(r.contains("\r\nsec-ch-ua: \"Chromium\"\r\n"), "{r}");
        assert!(!r.to_ascii_lowercase().contains("proxy-connection"), "hop-by-hop headers still dropped: {r}");
    }

    #[test]
    fn blocked_responses_fail_like_an_ad_blocker() {
        let mut ctx = crate::page::ReqCtx::default();
        for dest in ["script", "image", "empty", "style", ""] {
            ctx.dest = dest.to_string();
            assert!(blocked_response(&ctx, "ads.example", 1, None, true).is_empty(), "{dest} requests fail");
        }
        ctx.dest = "iframe".to_string();
        let r = String::from_utf8(blocked_response(&ctx, "ads.example", 1, None, true)).unwrap();
        assert!(r.contains("text/html") && !r.contains("Blocked by CleanNet"), "ad frames stay blank");
        ctx.dest = "document".to_string();
        let r = String::from_utf8(blocked_response(&ctx, "bad.example", 1, None, false)).unwrap();
        assert!(r.starts_with("HTTP/1.1 403") && r.contains("bad.example"));
        for cat in [1, 5, 6] {
            let page = block_page("<evil>.example", cat);
            assert!(!page.contains("{{"), "every placeholder filled ({cat})");
            assert!(page.contains("&lt;evil&gt;.example") && !page.contains("<evil>"), "host escaped ({cat})");
            assert_eq!(page.contains("allowlist"), cat != 6, "parental page gives no bypass tips");
            if let Some(dir) = std::env::var_os("CLEANNET_BLOCK_PAGE_OUT") {
                let _ = std::fs::write(std::path::Path::new(&dir).join(format!("block-{cat}.html")), block_page("pornhub.org", cat));
            }
        }
        ctx.dest = "script".to_string();
        let r = String::from_utf8(blocked_response(&ctx, "x", 1, Some("googlesyndication-adsbygoogle"), true)).unwrap();
        assert!(r.contains("adsbygoogle"));
    }

    #[test]
    fn html_injection_rewrites_lengths_for_all_framings() {
        let inj = b"<script>X</script>";
        let body = b"<!doctype html><html><head><title>t</title></head><body>hi</body></html>";
        // Content-Length framing.
        let mut out = Vec::new();
        let mut carry = Vec::new();
        let mut rd: &[u8] = &body[10..];
        forward_with_injection(&mut rd, &mut out, &body[..10], Some(body.len() as u64), false, &mut carry, inj).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text.len(), body.len() + inj.len());
        assert!(text.contains("<head><script>X</script><title>"));
        // Chunked framing, split across chunks.
        let chunked = b"10\r\n<!doctype html><\r\n8\r\nhtml><he\r\n6\r\nad><p>\r\n0\r\n\r\n";
        let mut out = Vec::new();
        let mut carry = Vec::new();
        let mut rd: &[u8] = chunked;
        let (_, eof) = forward_with_injection(&mut rd, &mut out, &[], None, true, &mut carry, inj).unwrap();
        assert!(!eof);
        let text = String::from_utf8(out).unwrap();
        // Re-decode the chunked output.
        let mut decoded = String::new();
        let mut rest = text.as_str();
        loop {
            let (size, after) = rest.split_once("\r\n").unwrap();
            let n = usize::from_str_radix(size, 16).unwrap();
            if n == 0 {
                break;
            }
            decoded.push_str(&after[..n]);
            rest = &after[n + 2..];
        }
        assert_eq!(decoded, "<!doctype html><html><head><script>X</script><p>");
    }

    /// Real-data check against the installed filter database:
    /// cargo test --release real_filter_db -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_filter_db_builds_page_rules() {
        let started = std::time::Instant::now();
        let built = build_domain_map(&[2, 3, 6, 9, 18, 19, 20, 21, 22, 253], true, &[]);
        let elapsed = started.elapsed();
        let idx = &built.extras.cosmetic;
        println!("build: {elapsed:?}  error: {:?}", built.error);
        println!("domains: {}  third-party: {}  redirect hosts: {}", built.domains.len(), built.extras.third_party.len(), built.extras.redirects.len());
        println!("cosmetic: {:?}", idx.stats);
        let all: Vec<&RedirectRule> = built.extras.redirects.values().flatten().collect();
        let count = |f: &dyn Fn(&RedirectRule) -> bool| all.iter().filter(|r| f(r)).count();
        println!(
            "scoped rules: {} (block {}, allow {}, redirect {}, with domain= {})",
            all.len(),
            count(&|r| r.action == ScopedAction::Block),
            count(&|r| r.action == ScopedAction::Allow),
            count(&|r| matches!(r.action, ScopedAction::Redirect { .. })),
            count(&|r| !r.domains.is_empty() || !r.not_domains.is_empty()),
        );
        let generic = crate::cosmetic::shared_generic_css(&[idx], &|_| true);
        println!("generic css: {} KB", generic.len() / 1024);
        for host in ["www.youtube.com", "www.theguardian.com", "www.cnn.com", "www.reddit.com", "www.timesofindia.indiatimes.com", "www.ndtv.com"] {
            let t = std::time::Instant::now();
            let p = crate::cosmetic::payload_for(&[idx], host, &|_| true);
            println!(
                "{host}: specific {} B, generic same={} ext {} scriptlets {} js {} ({:?})",
                p.specific_css.len(),
                p.generic_css == generic,
                p.extended.len(),
                p.scriptlets.len(),
                p.js.len(),
                t.elapsed()
            );
        }
        for site in ["pornhub.com", "xvideos.com", "chaturbate.com", "reddit.com", "imgur.com"] {
            assert!(!built.domains.contains_key(site), "{site} must not be a whole-site block");
        }
        assert!(idx.stats.hide > 50_000);
        assert!(idx.stats.scriptlets > 3_000);
    }

    /// Starts the real proxy (no system proxy change) on CLEANNET_E2E_PORT
    /// (default 49091) with the
    /// installed filters for manual/browser end-to-end checks, then waits.
    /// CLEANNET_E2E_SECS=120 cargo test --release e2e_proxy -- --ignored --nocapture
    #[test]
    #[ignore]
    fn e2e_proxy_for_browser_checks() {
        let secs: u64 = std::env::var("CLEANNET_E2E_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(60);
        configure(
            vec![2, 3, 6, 9, 18, 19, 20, 21, 22, 253],
            vec!["example.com##.cleannet-user-rule".to_string()],
            vec![],
            true,
            vec![],
            vec![],
            false,
            false,
            false,
            false,
            false,
            true,
        )
        .unwrap();
        if let Ok(server) = std::env::var("CLEANNET_E2E_DNS") {
            println!("DNS: {:?} {}", crate::dns::configure(&server, "DNS-over-HTTPS", "", &[]), crate::dns::describe());
        }
        // Userscripts: the downloaded AdGuard ones (if present) plus a probe.
        let probe = "// ==UserScript==\n// @name Probe\n// @match *://*/*\n// @run-at document-start\n// ==/UserScript==\nwindow.__cleannetProbe = { ranBeforePage: !document.body, gm: (GM_setValue('n', 7), GM_getValue('n')) };";
        let (n, missing) = crate::userscripts::configure(vec![
            crate::userscripts::Input { id: "extra".into(), name: "AdGuard Extra".into(), code: None, kind: String::new() },
            crate::userscripts::Input { id: "popup".into(), name: "AdGuard Popup Blocker".into(), code: None, kind: String::new() },
            crate::userscripts::Input { id: "probe".into(), name: "Probe".into(), code: Some(probe.into()), kind: String::new() },
        ]);
        println!("userscripts running={n} missing={missing:?}");
        let port: u16 = std::env::var("CLEANNET_E2E_PORT").ok().and_then(|v| v.parse().ok()).unwrap_or(49091);
        let st = start(port, false).unwrap();
        println!("E2E proxy on 127.0.0.1:{} (ca_installed={})", st.port, st.ca_installed);
        std::thread::sleep(Duration::from_secs(secs));
        let st = status();
        println!("requests={} ads={} trackers={} annoyances={}", st.requests, st.ads, st.trackers, st.annoyances);
    }

    #[test]
    fn local_api_rejects_web_pages() {
        let mut h = HashMap::new();
        assert!(!api_authorized("GET", &h), "custom header required");
        h.insert("x-cleannet-client".to_string(), "shield".to_string());
        assert!(api_authorized("GET", &h));
        h.insert("origin".to_string(), "https://evil.example".to_string());
        assert!(!api_authorized("GET", &h), "web origins are refused");
        h.insert("origin".to_string(), "chrome-extension://abcdef".to_string());
        assert!(api_authorized("GET", &h));
        assert!(!api_authorized("OPTIONS", &h), "no CORS preflight");
        assert_eq!(query_param("/x?host=www.example.com&y=1", "host").as_deref(), Some("www.example.com"));
        assert_eq!(percent_decode("a%2Eb%zz"), "a.b%zz");
    }

    #[test]
    fn exception_rules_are_global_domains_only() {
        assert_eq!(
            exception_rule_domain("||good.example.com^").as_deref(),
            Some("good.example.com")
        );
        assert!(exception_rule_domain("||example.com/path").is_none());
        assert!(exception_rule_domain("||example.com^$script").is_none());
    }

    #[test]
    fn tracking_parameters_are_stripped() {
        assert_eq!(strip_tracking_path("/p?utm_source=x&q=1"), "/p?q=1");
        assert_eq!(strip_tracking_path("/p?utm_source=x"), "/p");
        assert_eq!(strip_tracking_path("/p?q=1"), "/p?q=1");
        assert_eq!(strip_tracking_path("/p"), "/p");
        // Generic parameter names used by ordinary sites are kept.
        assert_eq!(strip_tracking_path("/p?campaign=spring"), "/p?campaign=spring");
        assert_eq!(strip_tracking_path("/p?assetType=video"), "/p?assetType=video");
    }

    #[test]
    fn safe_search_is_added_to_plain_http_searches() {
        assert_eq!(
            apply_safe_search("/search?q=x", "www.google.com"),
            "/search?q=x&safe=active"
        );
        assert_eq!(
            apply_safe_search("/search?q=x&safe=off", "www.google.com"),
            "/search?q=x&safe=active"
        );
        assert_eq!(apply_safe_search("/about", "www.google.com"), "/about");
        assert_eq!(apply_safe_search("/?q=x", "duckduckgo.com"), "/?q=x&kp=1");
    }

    #[test]
    fn executable_downloads_are_detected() {
        assert!(is_executable_download("/setup.exe"));
        assert!(is_executable_download("/x/Setup.MSI?x=1"));
        assert!(!is_executable_download("/index.html"));
    }

    #[test]
    fn authorities_split_ports_and_ipv6() {
        assert_eq!(
            split_authority("example.com:8443", 443),
            ("example.com".to_string(), 8443)
        );
        assert_eq!(
            split_authority("example.com", 443),
            ("example.com".to_string(), 443)
        );
        assert_eq!(
            split_authority("[::1]:8080", 443),
            ("::1".to_string(), 8080)
        );
        assert_eq!(host_of_authority("[::1]:8080"), "::1");
        assert_eq!(host_of_authority("example.com:80"), "example.com");
    }

    #[test]
    fn cache_keys_ignore_duplicate_and_ordering() {
        let key = domain_cache_key(&[3, 1, 3], false, &["b".to_string(), "a".to_string()]);
        assert_eq!(key.filters, vec![1, 3]);
        assert_eq!(key.custom, vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn parental_layers_schedule_and_rewrites() {
        let layer = BlockLayer::from_entries(&["reddit.com".into(), "||redd.it^".into(), "ebay.*".into()]);
        for host in ["reddit.com", "old.reddit.com", "redd.it", "ebay.de", "www.ebay.co.uk"] {
            assert!(layer.hit(host), "{host}");
        }
        assert!(!layer.hit("notreddit.com") && !layer.hit("ebay.example.com"));
        // Monday 18:00-20:00 only.
        let mut sched = [None; 7];
        sched[0] = Some((18 * 60, 20 * 60));
        assert!(window_open(&sched, 0, 18 * 60) && window_open(&sched, 0, 19 * 60 + 59));
        assert!(!window_open(&sched, 0, 20 * 60) && !window_open(&sched, 0, 17 * 60) && !window_open(&sched, 1, 19 * 60));
        assert!(is_public_suffix_like("com") && is_public_suffix_like("co.uk") && !is_public_suffix_like("example.com"));
        for (host, to) in [("www.google.com", "forcesafesearch.google.com"), ("google.co.uk", "forcesafesearch.google.com"), ("images.google.de", "forcesafesearch.google.com"), ("www.bing.com", "strict.bing.com"), ("duckduckgo.com", "safe.duckduckgo.com")] {
            assert_eq!(rewrite_for(host, true, false), Some(to), "{host}");
            assert_eq!(rewrite_for(host, false, false), None, "{host} untouched when off");
        }
        for host in ["mail.google.com", "docs.google.com", "www.googleapis.com", "accounts.google.com", "www.google.example.com", "maps.google.com"] {
            assert_eq!(rewrite_for(host, true, true), None, "{host} must not be rewritten");
        }
        assert_eq!(rewrite_for("www.youtube.com", false, true), Some("restrict.youtube.com"));
        assert_eq!(rewrite_for("m.youtube.com", false, true), Some("restrict.youtube.com"));
        assert_eq!(rewrite_for("www.youtube.com", true, false), None);
    }

    #[test]
    fn any_tld_rules_cover_other_endings_only() {
        assert_eq!(any_tld_rule("pornhub.*").as_deref(), Some("pornhub"));
        assert_eq!(any_tld_rule("||PornHub.*^").as_deref(), Some("pornhub"));
        assert_eq!(any_tld_rule("www.xvideos.*").as_deref(), Some("xvideos"));
        assert_eq!(any_tld_rule("pornhub.com"), None);
        assert_eq!(any_tld_rule("*.*"), None);
        assert_eq!(any_tld_rule(".*"), None);
        let names: HashSet<String> = ["pornhub".to_string(), "sex".to_string()].into();
        for host in ["pornhub.org", "pornhub.com", "www.pornhub.net", "pornhub.co.uk", "de.pornhub.org", "sex.com"] {
            assert!(any_tld_hit(&names, host), "{host} must match");
        }
        for host in ["pornhub.example.com", "notpornhub.org", "pornhubx.org", "essex.ac.uk", "sussex.ac.uk", "sex.example.com", "example.org"] {
            assert!(!any_tld_hit(&names, host), "{host} must not match");
        }
    }

    #[test]
    fn adult_list_formats_parse_to_domains() {
        assert_eq!(block_rule_domain("||pornhub.org^").as_deref(), Some("pornhub.org"));
        assert_eq!(block_rule_domain("0.0.0.0 xnxx.org").as_deref(), Some("xnxx.org"));
        assert_eq!(block_rule_domain("! Title: oisd nsfw"), None);
    }

    /// The real OISD NSFW list, downloaded by the app (or by hand to
    /// <data dir>/filters/parental-adult.txt), through `set_parental`:
    /// cargo test --release parental_adult_list_live -- --ignored --nocapture
    #[test]
    #[ignore]
    fn parental_adult_list_live() {
        if filter_list_stale("parental-adult", Duration::from_secs(4 * 24 * 3600)) {
            let n = download_filter("parental-adult", "https://nsfw.oisd.nl/").expect("download");
            println!("downloaded {n} rules");
        }
        let t = std::time::Instant::now();
        let cfg = ParentalConfig { always_lists: vec!["parental-adult".into()], allow: vec!["allowed-by-parent.example".into()], ..Default::default() };
        let report = set_parental(&cfg);
        println!("{report:?} in {:?}", t.elapsed());
        assert!(report[0].1.is_ok());
        for host in ["pornhub.org", "www.xvideos.org", "xnxx.org", "xhamster.org", "spankbang.org", "redtube.org"] {
            assert_eq!(classify(host), Some(6), "{host}");
        }
        for host in ["reddit.com", "wikipedia.org", "youtube.com", "essex.ac.uk"] {
            assert_ne!(classify(host), Some(6), "{host}");
        }
        set_parental(&ParentalConfig::default());
        assert_ne!(classify("pornhub.org"), Some(6));
    }

    #[test]
    fn gambling_keywords_respect_label_boundaries() {
        assert!(gambling_host("pokerstars.com"));
        assert!(gambling_host("online-casino.example"));
        assert!(gambling_host("teen-patti.in"));
        assert!(gambling_host("www.rummycircle.com"));
        // Substrings inside ordinary words must not trigger a parental block.
        assert!(!gambling_host("abetting.example"));
        assert!(!gambling_host("example.com"));
    }

    #[test]
    fn aggressive_tracking_labels_match_boundaries() {
        assert!(labels_match("ads.tiktok.com", HIGH_AD_LABELS));
        assert!(labels_match("ads-api.tiktok.com", HIGH_AD_LABELS));
        assert!(labels_match("doubleclick.net", HIGH_AD_LABELS));
        assert!(!labels_match("example.com", HIGH_AD_LABELS));
        assert!(!labels_match("abetting.example", HIGH_AD_LABELS));
        assert!(labels_match("metrics2.data.hicloud.com", EXTREME_TRACKER_LABELS));
        assert!(labels_match("analytics-sg.tiktok.com", EXTREME_TRACKER_LABELS));
        assert!(!labels_match("analytics.example", HIGH_AD_LABELS));
    }

    #[test]
    fn builtin_lists_are_loaded_without_filter_databases() {
        let built = build_domain_map(&[], false, &[]);
        assert_eq!(built.domains.get("doubleclick.net"), Some(&1u8));
        assert_eq!(built.domains.get("ads-api.tiktok.com"), Some(&1u8));
        assert_eq!(built.domains.get("metrics.icloud.com"), Some(&2u8));
    }

    #[test]
    fn url_path_rules_parse_and_match_subpaths() {
        assert_eq!(
            block_url_rule("||example.com/pagead/*$script"),
            Some(("example.com".to_string(), "/pagead/".to_string()))
        );
        assert_eq!(
            exception_url_rule("@@||example.com/pagead/allowed.js"),
            Some(("example.com".to_string(), "/pagead/allowed.js".to_string()))
        );
        let (block, allow, url_block, url_allow) = parse_user_rules(&[
            "||video.example/ads/".to_string(),
            "@@||video.example/ads/safe.js".to_string(),
        ]);
        assert!(block.is_empty());
        assert!(allow.is_empty());
        assert!(!url_allow_matches(&url_allow, "video.example", "/ads/banner.js"));
        assert!(url_allow_matches(&url_allow, "video.example", "/ads/safe.js"));
        assert_eq!(url_block_matches(&url_block, "cdn.video.example", "/ads/banner.js"), Some(1));
        assert_eq!(url_block_matches(&url_block, "cdn.video.example", "/watch?v=1"), None);
    }

    #[test]
    fn classify_applies_high_and_extreme_label_heuristics() {
        let s = state();
        let prev_strip = s.strip_tracking.swap(true, Ordering::SeqCst);
        let prev_extreme = s.extreme_tracking.swap(false, Ordering::SeqCst);
        let prev_trackers = s.module_trackers.swap(true, Ordering::SeqCst);

        assert_eq!(classify("ads-newadnetwork.example"), Some(2));
        assert_eq!(classify("metrics-newtracker.example"), None);
        s.extreme_tracking.store(true, Ordering::SeqCst);
        assert_eq!(classify("metrics-newtracker.example"), Some(2));

        s.strip_tracking.store(prev_strip, Ordering::SeqCst);
        s.extreme_tracking.store(prev_extreme, Ordering::SeqCst);
        s.module_trackers.store(prev_trackers, Ordering::SeqCst);
    }

    #[test]
    fn app_categories_cover_browsers_system_and_other() {
        assert_eq!(app_category("chrome.exe"), "Browsers");
        assert_eq!(app_category("msedge.exe"), "Browsers");
        assert_eq!(app_category("firefox.exe"), "Browsers");
        assert_eq!(app_category("svchost.exe"), "System apps");
        assert_eq!(app_category("explorer.exe"), "System apps");
        assert_eq!(app_category("node.exe"), "Other");
        assert_eq!(app_category("Unknown"), "Other");
        assert_eq!(app_category("chrome"), "Browsers");
        assert_eq!(app_category("gnome-shell"), "System apps");
        assert_eq!(app_category("curl"), "Other");
    }
}
