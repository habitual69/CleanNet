// CleanNet's own copies of the filter lists. The lists and their catalogue
// are downloaded from AdGuard's public filter server (the same files AdGuard
// for Windows uses) into <data>/filterlists and refreshed when they expire,
// so CleanNet works without AdGuard installed. An installed AdGuard database
// is only used for a list CleanNet has not downloaded yet.
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

pub const CATALOG_URL: &str = "https://filters.adtidy.org/windows/filters.json";
pub const DNS_FILTER_URL: &str = "https://filters.adtidy.org/dns/filter_1.txt";
const CATALOG_MAX_AGE: u64 = 12 * 3600;
const DEFAULT_EXPIRES: u64 = 12 * 3600;
pub const SECURITY_GROUP: i64 = 5;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogFilter {
    pub filter_id: i64,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub group_id: i64,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub download_url: String,
    #[serde(default)]
    pub trust_level: String,
    #[serde(default)]
    pub deprecated: bool,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub expires: u64,
    #[serde(default)]
    pub display_number: i64,
    #[serde(default)]
    pub time_updated: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogGroup {
    pub group_id: i64,
    pub group_name: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Catalog {
    #[serde(default)]
    pub groups: Vec<CatalogGroup>,
    #[serde(default)]
    pub filters: Vec<CatalogFilter>,
}

impl Catalog {
    pub fn get(&self, id: i64) -> Option<&CatalogFilter> {
        self.filters.iter().find(|f| f.filter_id == id)
    }
    pub fn group_name(&self, id: i64) -> String {
        self.groups
            .iter()
            .find(|g| g.group_id == id)
            .map(|g| g.group_name.clone())
            .unwrap_or_else(|| "Other".to_string())
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ListState {
    pub version: String,
    pub downloaded: u64,
    pub expires: u64,
    pub rules: usize,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct StoreState {
    #[serde(default)]
    catalog_downloaded: u64,
    /// Keyed by filter id; the DNS filter is "dns".
    #[serde(default)]
    lists: HashMap<String, ListState>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct UpdateReport {
    pub checked: usize,
    pub updated: Vec<String>,
    pub failed: Vec<String>,
}

pub fn dir() -> PathBuf {
    crate::paths::data_dir().join("filterlists")
}

fn state_path() -> PathBuf {
    dir().join("state.json")
}

fn list_path(key: &str) -> PathBuf {
    dir().join(format!("{key}.txt"))
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn store_lock() -> &'static Mutex<()> {
    static L: OnceLock<Mutex<()>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(()))
}

fn read_state() -> StoreState {
    std::fs::read(state_path())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn write_state(s: &StoreState) {
    let _ = std::fs::create_dir_all(dir());
    if let Ok(text) = serde_json::to_vec_pretty(s) {
        let tmp = dir().join("state.json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(tmp, state_path());
        }
    }
}

/// Changes whenever any list is downloaded (used in the rule-cache key).
pub fn stamp() -> (u64, u64) {
    std::fs::metadata(state_path())
        .ok()
        .map(|m| {
            let t = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0);
            (t, m.len())
        })
        .unwrap_or((0, 0))
}

pub fn catalog() -> Option<Catalog> {
    let bytes = std::fs::read(dir().join("catalog.json")).ok()?;
    let cat: Catalog = serde_json::from_slice(&bytes).ok()?;
    (!cat.filters.is_empty()).then_some(cat)
}

/// The downloaded text of a standard filter list, with its catalogue group
/// and whether it is fully trusted (may use trusted scriptlets and JS).
pub fn list_text(id: i64) -> Option<(String, i64, bool)> {
    let text = std::fs::read_to_string(list_path(&id.to_string())).ok()?;
    let cat = catalog();
    let entry = cat.as_ref().and_then(|c| c.get(id));
    let group = entry.map(|f| f.group_id).unwrap_or(1);
    let trusted = entry.map(|f| f.trust_level == "full").unwrap_or(false);
    Some((text, group, trusted))
}

pub fn dns_text() -> Option<String> {
    std::fs::read_to_string(list_path("dns")).ok()
}

pub fn list_state(key: &str) -> Option<ListState> {
    read_state().lists.get(key).cloned()
}

/// Browsing-security lists in the catalogue (all non-deprecated ones).
pub fn security_ids() -> Vec<i64> {
    match catalog() {
        Some(c) => c
            .filters
            .iter()
            .filter(|f| f.group_id == SECURITY_GROUP && !f.deprecated)
            .map(|f| f.filter_id)
            .collect(),
        None => vec![208, 255, 256, 257, 259],
    }
}

/// Parse the "! Version:" / "! Expires:" header of a list.
fn header_value(text: &str, key: &str) -> Option<String> {
    for line in text.lines().take(40) {
        let line = line.trim();
        if !line.starts_with('!') {
            if line.is_empty() {
                continue;
            }
            break;
        }
        if let Some(rest) = line.trim_start_matches('!').trim().strip_prefix(key) {
            if let Some(v) = rest.trim_start().strip_prefix(':') {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

fn parse_expires(text: &str) -> Option<u64> {
    let v = header_value(text, "Expires")?;
    let mut parts = v.split_whitespace();
    let n: u64 = parts.next()?.parse().ok()?;
    let unit = parts.next().unwrap_or("days").to_ascii_lowercase();
    let secs = if unit.starts_with("hour") { n * 3600 } else { n * 86400 };
    Some(secs.clamp(3600, 14 * 86400))
}

fn count_rules(text: &str) -> usize {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('!') && !l.starts_with("# ") && *l != "#")
        .count()
}

/// A downloaded body must look like a filter list, not an error page.
fn looks_like_list(text: &str) -> bool {
    let head = text.trim_start().get(..200.min(text.trim_start().len())).unwrap_or("").to_ascii_lowercase();
    !text.trim().is_empty() && !head.starts_with("<!doctype") && !head.starts_with("<html")
}

/// Download several URLs in one curl run. Returns the body per index.
fn fetch_all(urls: &[String]) -> Vec<Result<Vec<u8>, String>> {
    if urls.is_empty() {
        return Vec::new();
    }
    let tmp = dir().join("download");
    let _ = std::fs::remove_dir_all(&tmp);
    if let Err(e) = std::fs::create_dir_all(&tmp) {
        return urls.iter().map(|_| Err(e.to_string())).collect();
    }
    let mut args: Vec<std::ffi::OsString> = [
        "--location", "--silent", "--show-error", "--compressed", "--fail",
        "--max-time", "120", "--max-filesize", "41943040",
        "--proto", "=https", "--proto-redir", "=https",
        "--parallel", "--parallel-max", "6",
    ]
    .iter()
    .map(Into::into)
    .collect();
    for (i, url) in urls.iter().enumerate() {
        args.push("-o".into());
        args.push(tmp.join(format!("{i}.part")).into_os_string());
        args.push(url.into());
    }
    let stderr = match crate::system::background_command(crate::blocker::curl_exe()).args(&args).output() {
        Ok(out) => String::from_utf8_lossy(&out.stderr).trim().to_string(),
        Err(e) => {
            return urls.iter().map(|_| Err(format!("could not run curl: {e}"))).collect();
        }
    };
    let results = urls
        .iter()
        .enumerate()
        .map(|(i, url)| {
            std::fs::read(tmp.join(format!("{i}.part"))).map_err(|_| {
                let line = stderr.lines().find(|l| l.contains(url.as_str())).unwrap_or(stderr.as_str());
                format!("download failed: {}", if line.is_empty() { "no data" } else { line })
            })
        })
        .collect();
    let _ = std::fs::remove_dir_all(&tmp);
    results
}

/// Refresh the catalogue and every wanted list that is missing or expired
/// (`force` refreshes all of them). `dns` includes the AdGuard DNS filter.
/// The browsing-security lists are always kept.
pub fn update(wanted: &[i64], dns: bool, force: bool) -> UpdateReport {
    let _guard = store_lock().lock().unwrap_or_else(|p| p.into_inner());
    let mut report = UpdateReport::default();
    let mut st = read_state();
    let t = now();
    let _ = std::fs::create_dir_all(dir());
    if force || catalog().is_none() || t.saturating_sub(st.catalog_downloaded) > CATALOG_MAX_AGE {
        match fetch_all(&[CATALOG_URL.to_string()]).pop() {
            Some(Ok(bytes)) if serde_json::from_slice::<Catalog>(&bytes).map(|c| !c.filters.is_empty()).unwrap_or(false) => {
                let _ = std::fs::write(dir().join("catalog.json"), &bytes);
                st.catalog_downloaded = t;
                report.updated.push("catalog".to_string());
            }
            Some(Err(e)) => report.failed.push(format!("catalog: {e}")),
            _ => report.failed.push("catalog: unreadable".to_string()),
        }
    }
    let cat = catalog().unwrap_or_default();
    let mut ids: Vec<i64> = wanted.iter().copied().filter(|id| *id > 0).collect();
    ids.extend(security_ids());
    let mut seen = HashSet::new();
    ids.retain(|id| seen.insert(*id));
    let mut jobs: Vec<(String, String)> = Vec::new(); // (key, url)
    for id in ids {
        let key = id.to_string();
        let url = cat
            .get(id)
            .map(|f| f.download_url.clone())
            .filter(|u| u.starts_with("https://"))
            .unwrap_or_else(|| format!("https://filters.adtidy.org/windows/filters/{id}.txt"));
        jobs.push((key, url));
    }
    if dns {
        jobs.push(("dns".to_string(), DNS_FILTER_URL.to_string()));
    }
    report.checked = jobs.len();
    jobs.retain(|(key, _)| {
        if force || !list_path(key).is_file() {
            return true;
        }
        match st.lists.get(key) {
            Some(ls) => t.saturating_sub(ls.downloaded) >= ls.expires.max(3600),
            None => true,
        }
    });
    let urls: Vec<String> = jobs.iter().map(|(_, u)| u.clone()).collect();
    for ((key, _), result) in jobs.iter().zip(fetch_all(&urls)) {
        match result {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes).to_string();
                if !looks_like_list(&text) {
                    report.failed.push(format!("{key}: not a filter list"));
                    continue;
                }
                let tmp = dir().join(format!("{key}.txt.tmp"));
                if std::fs::write(&tmp, &text).and_then(|_| std::fs::rename(&tmp, list_path(key))).is_err() {
                    report.failed.push(format!("{key}: could not save"));
                    continue;
                }
                let version = header_value(&text, "Version")
                    .or_else(|| key.parse().ok().and_then(|id| cat.get(id)).map(|f| f.version.clone()))
                    .unwrap_or_default();
                st.lists.insert(
                    key.clone(),
                    ListState {
                        version,
                        downloaded: t,
                        expires: parse_expires(&text).unwrap_or(DEFAULT_EXPIRES),
                        rules: count_rules(&text),
                    },
                );
                report.updated.push(key.clone());
            }
            Err(e) => report.failed.push(format!("{key}: {e}")),
        }
    }
    if !report.updated.is_empty() {
        write_state(&st);
    }
    report
}

static RUNNING: AtomicBool = AtomicBool::new(false);

/// Run `update` on a background thread unless one is already running, then
/// call `done` with the report.
pub fn update_in_background<F>(wanted: Vec<i64>, dns: bool, force: bool, done: F) -> bool
where
    F: FnOnce(UpdateReport) + Send + 'static,
{
    if RUNNING.swap(true, Ordering::SeqCst) {
        return false;
    }
    std::thread::spawn(move || {
        let report = update(&wanted, dns, force);
        RUNNING.store(false, Ordering::SeqCst);
        done(report);
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Downloads real lists (network needed). Run with CLEARNET_DATA_DIR set
    /// to a scratch folder.
    #[test]
    #[ignore]
    fn live_download() {
        let t = std::time::Instant::now();
        let r = update(&[2, 3, 18, 19, 20, 21, 22, 253], true, false);
        println!("first: {:?} in {:?}", r, t.elapsed());
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        assert!(catalog().is_some());
        let (text, group, trusted) = list_text(2).unwrap();
        assert!(text.len() > 1_000_000 && group == 1 && trusted);
        assert!(!list_text(253).unwrap().2, "IndianList is not fully trusted");
        assert!(dns_text().is_some());
        // Nothing expired: the second run downloads nothing.
        let r2 = update(&[2, 3, 18, 19, 20, 21, 22, 253], true, false);
        assert!(r2.updated.is_empty(), "{:?}", r2.updated);
        let ids = security_ids();
        assert!(ids.iter().all(|id| list_text(*id).is_some()));
    }

    #[test]
    fn reads_list_headers() {
        let text = "! Checksum: x\n! Title: AdGuard Base filter\n! Version: 2.5.12.84\n! Expires: 12 hours (update frequency)\n!\n||ads.example^\n##.ad\n";
        assert_eq!(header_value(text, "Version").as_deref(), Some("2.5.12.84"));
        assert_eq!(parse_expires(text), Some(12 * 3600));
        assert_eq!(parse_expires("! Expires: 4 days\n"), Some(4 * 86400));
        assert_eq!(count_rules(text), 2);
        assert!(looks_like_list(text));
        assert!(!looks_like_list("<!DOCTYPE html><html>error</html>"));
    }
}
