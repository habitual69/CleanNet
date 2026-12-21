//! The Filter Editor (`renderFilterEditor`, `filterItem`, `ruleRowsHtml`,
//! `loadRules`) and the Add filters window (`openAddFilters`,
//! `addFiltersBody`, `renderFilterPickerList`, `addListFilter`,
//! `addCatalogFilters`, `addPopularList`, `addUrlList`, `addFileList`,
//! `updateAllFilters`), with the action cases they use.
//!
//! Per-screen state (queries, the rule preview, the window's drafts) lives in
//! one private `Mutex` so engine results can land in it from `apply`
//! closures. Never call `with` while already inside `with`.

use crate::anim::{self, ease_out, tween};
use crate::app::{run, App, MenuItem, ModalBody};
use crate::state::Filter;
use crate::theme::{alpha, fade, fmt, font, mix, txt, Palette, R, R_LG, W};
use crate::widgets::{
    button_at, button_width, cr, dashed_rounded, fill, frame, hit, hline, icon, spinner, text_at, text_clip, text_input,
    text_mid, text_size, underline_tabs, Kind, Page,
};
use cleannet::blocker;
use eframe::egui::{
    self,
    pos2, vec2, Color32, Id, Key, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui,
};
use std::collections::{BTreeSet, HashSet};
use std::sync::{Mutex, OnceLock};

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

const RULE_H: f32 = 38.0;
const COMMENT_H: f32 = 33.0;

/// `state.ruleView`: one page set of a filter's rules.
struct RuleView {
    key: String,
    loading: bool,
    lines: Vec<String>,
    /// Top of each line inside the list (rows are 38 px, comments 33 px).
    tops: Vec<f32>,
    height: f32,
    next: usize,
    total: usize,
    error: String,
}

impl RuleView {
    fn layout(&mut self) {
        self.tops.clear();
        let mut y = 0.0;
        for l in &self.lines {
            self.tops.push(y);
            y += if l.starts_with('!') { COMMENT_H } else { RULE_H };
        }
        self.height = y;
    }
}

/// A list file read from disk (`readListFile`).
#[derive(Default)]
struct Picked {
    name: String,
    text: String,
    rules: usize,
    title: String,
}

/// `state.addFilters` plus the window's form drafts.
#[derive(Default)]
struct Af {
    tab: String,
    file: Option<Picked>,
    url: String,
    url_name: String,
    url_kind: u8,
    file_name: String,
    file_kind: u8,
    query: String,
    catalog: Option<Result<Vec<blocker::AvailableFilter>, String>>,
    checked: BTreeSet<i64>,
    busy: HashSet<String>,
    focus: bool,
    picking: bool,
    select_open: bool,
    seq: u64,
}

#[derive(Default)]
struct Fe {
    entered: Option<f64>,
    filter_q: String,
    rule_q: String,
    adding: bool,
    new_rule: String,
    focus_new: bool,
    view: Option<RuleView>,
    seq: u64,
    reload_at: Option<f64>,
    /// (query, rule count, matching indices) for the user rules search.
    user_cache: (String, usize, Vec<usize>),
    rename: (String, String),
    importing: bool,
    af: Af,
}

static ST: Mutex<Option<Fe>> = Mutex::new(None);
static CTX: OnceLock<egui::Context> = OnceLock::new();

fn with<T>(f: impl FnOnce(&mut Fe) -> T) -> T {
    let mut g = ST.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Fe::default))
}

/// Run `f` off the UI thread (its own thread once a context is known).
fn spawn<T: Send + 'static>(app: &App, f: impl FnOnce() -> T + Send + 'static, apply: impl FnOnce(&mut App, T) + Send + 'static) {
    match CTX.get() {
        Some(ctx) => app.backend.spawn(ctx, f, apply),
        None => app.backend.call(f, apply),
    }
}

// ---------------------------------------------------------------------------
// Data (POPULAR_LISTS, LIST_KINDS)
// ---------------------------------------------------------------------------

struct Pop {
    key: &'static str,
    name: &'static str,
    by: &'static str,
    cat: u8,
    rules: &'static str,
    url: &'static str,
    home: &'static str,
    desc: &'static str,
    strict: bool,
}

struct PopGroup {
    group: &'static str,
    note: Option<&'static str>,
    items: &'static [Pop],
}

const fn pop(key: &'static str, name: &'static str, by: &'static str, cat: u8, rules: &'static str, url: &'static str, home: &'static str, desc: &'static str) -> Pop {
    Pop { key, name, by, cat, rules, url, home, desc, strict: false }
}

const HAGEZI: &str = "https://github.com/hagezi/dns-blocklists";
const UASSETS: &str = "https://github.com/uBlockOrigin/uAssets";

// Free, widely used third-party lists. `cat`: 1 counts as ads, 2 as trackers
// (follows Tracking protection), 3 as annoyances. Rule counts are approximate.
const POPULAR_LISTS: &[PopGroup] = &[
    PopGroup { group: "Ads", note: Some("Overlap with AdGuard Base filter; add one or two for extra coverage."), items: &[
        pop("easylist", "EasyList", "EasyList", 1, "70k", "https://easylist.to/easylist/easylist.txt", "https://easylist.to/", "The ad list most ad blockers are built on."),
        pop("ubo", "uBlock filters", "uBlock Origin", 1, "23k", "https://ublockorigin.github.io/uAssets/filters/filters.txt", UASSETS, "uBlock Origin's own ad rules and site fixes, with its yearly sub-lists."),
        pop("ubo-unbreak", "uBlock filters – Unbreak", "uBlock Origin", 1, "2.5k", "https://ublockorigin.github.io/uAssets/filters/unbreak.txt", UASSETS, "Exceptions that fix sites broken by common lists. Useful with the lists above."),
        pop("pgl", "Peter Lowe's Ad and tracking server list", "Peter Lowe", 1, "7k", "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblock&showintro=0&mimetype=plaintext", "https://pgl.yoyo.org/adservers/", "A small, carefully kept list of ad and tracking servers."),
    ] },
    PopGroup { group: "Privacy", note: None, items: &[
        pop("easyprivacy", "EasyPrivacy", "EasyList", 2, "57k", "https://easylist.to/easylist/easyprivacy.txt", "https://easylist.to/", "Blocks trackers, analytics and web bugs."),
        pop("ubo-privacy", "uBlock filters – Privacy", "uBlock Origin", 2, "2k", "https://ublockorigin.github.io/uAssets/filters/privacy.txt", UASSETS, "uBlock Origin's extra tracking and link-tracking rules."),
        pop("hagezi-ms", "HaGeZi Microsoft tracker", "HaGeZi", 2, "400", "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/native.winoffice.txt", HAGEZI, "Windows and Office telemetry servers."),
    ] },
    PopGroup { group: "Annoyances", note: None, items: &[
        pop("fanboy-annoyance", "Fanboy's Annoyance List", "EasyList", 3, "31k", "https://secure.fanboy.co.nz/fanboy-annoyance.txt", "https://easylist.to/", "Cookie notices, newsletter pop-ups, social widgets and chat boxes. Includes the two lists below."),
        pop("easylist-cookie", "EasyList Cookie List", "EasyList", 3, "10k", "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt", "https://easylist.to/", "Only cookie consent banners."),
        pop("fanboy-social", "Fanboy's Social Blocking List", "EasyList", 3, "4k", "https://easylist.to/easylist/fanboy-social.txt", "https://easylist.to/", "Share buttons and social media widgets."),
        pop("hagezi-popups", "HaGeZi Pop-Up Ads", "HaGeZi", 1, "72k", "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/popupads.txt", HAGEZI, "Servers behind pop-up and pop-under ads."),
    ] },
    PopGroup { group: "Security", note: None, items: &[
        pop("ubo-badware", "uBlock filters – Badware risks", "uBlock Origin", 1, "5k", "https://ublockorigin.github.io/uAssets/filters/badware.txt", UASSETS, "Fake download, scam and scareware sites."),
        pop("phishing", "Phishing URL Blocklist", "malware-filter", 1, "40k", "https://malware-filter.gitlab.io/malware-filter/phishing-filter.txt", "https://gitlab.com/malware-filter/phishing-filter", "Known phishing pages, updated daily."),
        pop("dandelion-malware", "Dandelion Sprout's Anti-Malware List", "Dandelion Sprout", 1, "14k", "https://raw.githubusercontent.com/DandelionSprout/adfilt/master/Dandelion%20Sprout's%20Anti-Malware%20List.txt", "https://github.com/DandelionSprout/adfilt", "Malware, scam and tech-support-fraud sites."),
        pop("hagezi-tif-mini", "HaGeZi Threat Intelligence Feeds (mini)", "HaGeZi", 1, "125k", "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/tif.mini.txt", HAGEZI, "Malware, phishing, scam and crypto-jacking domains from threat feeds."),
    ] },
    PopGroup { group: "All-in-one domain lists", note: Some("Large lists that overlap each other: pick one. Stricter levels can block parts of some sites."), items: &[
        pop("hagezi-light", "HaGeZi Multi LIGHT", "HaGeZi", 1, "93k", "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/light.txt", HAGEZI, "Basic protection with almost no false positives."),
        pop("hagezi-multi", "HaGeZi Multi NORMAL", "HaGeZi", 1, "180k", "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/multi.txt", HAGEZI, "All-round ads, tracking and malware protection."),
        Pop { strict: true, ..pop("hagezi-pro", "HaGeZi Multi PRO", "HaGeZi", 1, "237k", "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/pro.txt", HAGEZI, "Extended protection. Occasionally blocks something you need.") },
        pop("oisd-small", "OISD small", "oisd", 1, "69k", "https://small.oisd.nl/", "https://oisd.nl/", "Ads and trackers, tuned to avoid breaking sites."),
        pop("oisd-big", "OISD big", "oisd", 1, "172k", "https://big.oisd.nl/", "https://oisd.nl/", "OISD's full list: ads, trackers, malware and phishing."),
        pop("stevenblack", "StevenBlack hosts", "Steven Black", 1, "92k", "https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts", "https://github.com/StevenBlack/hosts", "The classic merged hosts file (ads and malware)."),
    ] },
];

const LIST_KINDS: [(u8, &str); 3] = [(1, "Ads"), (2, "Trackers"), (3, "Annoyances")];

fn kind_label(v: u8) -> &'static str {
    LIST_KINDS.iter().find(|(k, _)| *k == v).map(|(_, l)| *l).unwrap_or("Ads")
}

const ILLUSTRATION: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 190 200">
<ellipse cx="92" cy="181" rx="52" ry="7" fill="#000" opacity=".32"/>
<path d="M88 36l38 12v26c0 24-18 43-38 51-20-8-38-27-38-51V48l38-12z" fill="#67b279" stroke="#8fd39f" stroke-width="2"/>
<path d="M88 48l28 9v19c0 18-13 32-28 39-15-7-28-21-28-39V57l28-9z" fill="#5aa86d"/>
<circle cx="78" cy="88" r="3.1" fill="#1f3b28"/>
<circle cx="98" cy="88" r="3.1" fill="#1f3b28"/>
<path d="M79 101c3.2 4 5.9 5.8 9 5.8s5.8-1.8 9-5.8" fill="none" stroke="#1f3b28" stroke-width="2.3" stroke-linecap="round"/>
<circle cx="129" cy="132" r="23" fill="#47bacb" fill-opacity=".22" stroke="#67b279" stroke-width="5"/>
<circle cx="129" cy="132" r="14.5" fill="#47bacb" fill-opacity=".35"/>
<path d="M145.5 148.5l15 15" stroke="#d8c3a6" stroke-width="6" stroke-linecap="round"/>
<path d="M72 154c-6 4-11 9-15 15" stroke="#67b279" stroke-width="4" stroke-linecap="round" opacity=".5"/>
<path d="M104 154c6 4 11 9 15 15" stroke="#67b279" stroke-width="4" stroke-linecap="round" opacity=".5"/>
</svg>"##;

// ---------------------------------------------------------------------------
// Filter helpers
// ---------------------------------------------------------------------------

fn find<'a>(app: &'a App, id: &str) -> Option<&'a Filter> {
    app.s.filters.iter().flat_map(|g| g.filters.iter()).find(|f| f.id == id)
}

fn find_mut<'a>(app: &'a mut App, id: &str) -> Option<&'a mut Filter> {
    app.s.filters.iter_mut().flat_map(|g| g.filters.iter_mut()).find(|f| f.id == id)
}

/// `ruleSourceForView()` for one filter.
fn rule_source(f: &Filter) -> Option<String> {
    if f.id == "user" {
        None
    } else if f.custom {
        (!f.file_id.is_empty()).then(|| format!("file:{}", f.file_id))
    } else {
        f.db_id.map(|d| d.to_string())
    }
}

/// `listAdded(url)`.
fn list_added(app: &App, url: &str) -> bool {
    app.s.filters.iter().flat_map(|g| g.filters.iter()).any(|f| f.custom && !f.file_id.is_empty() && f.url == url)
}

/// `filterGroupFor(groupName)`.
fn filter_group_for(name: &str) -> &'static str {
    let g = name.to_lowercase();
    if g.contains("ad blocking") {
        "adblocking"
    } else if g.contains("privacy") {
        "privacy"
    } else if g.contains("annoyance") {
        "annoyances"
    } else if g.contains("language") {
        "language"
    } else {
        "custom"
    }
}

fn set_user_count(app: &mut App) {
    let n = app.s.user_rules.len() as u64;
    if let Some(f) = app.s.filters.first_mut().and_then(|g| g.filters.first_mut()) {
        f.rules = n;
    }
}

fn strip_txt(name: &str) -> String {
    if name.len() >= 4 && name[name.len() - 4..].eq_ignore_ascii_case(".txt") {
        name[..name.len() - 4].to_string()
    } else {
        name.to_string()
    }
}

/// `toLocaleString("en-US")` for counts.
fn commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

// ---------------------------------------------------------------------------
// Dates (`new Date().toISOString()`, `formatUpdated`)
// ---------------------------------------------------------------------------

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn iso_from_ms(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
    let t = secs.rem_euclid(86_400);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", t / 3600, (t % 3600) / 60, t % 60, ms.rem_euclid(1000))
}

fn iso_now() -> String {
    iso_from_ms(now_ms())
}

#[cfg(windows)]
fn local_offset_secs() -> i64 {
    #[repr(C)]
    struct Tzi {
        bias: i32,
        rest: [u8; 168],
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetTimeZoneInformation(tz: *mut Tzi) -> u32;
    }
    let mut tz = Tzi { bias: 0, rest: [0; 168] };
    let r = unsafe { GetTimeZoneInformation(&mut tz) };
    let std_bias = i32::from_le_bytes(tz.rest[80..84].try_into().unwrap_or([0; 4]));
    let dst_bias = i32::from_le_bytes(tz.rest[164..168].try_into().unwrap_or([0; 4]));
    let extra = match r {
        1 => std_bias,
        2 => dst_bias,
        _ => 0,
    };
    -((tz.bias + extra) as i64) * 60
}

#[cfg(not(windows))]
fn local_offset_secs() -> i64 {
    0
}

/// Seconds since the epoch for an ISO date (`Date.parse`): `YYYY-MM-DD`,
/// optionally `THH:MM[:SS[.fff]]` and `Z` / `±hh:mm` (local time without one).
fn parse_iso(s: &str) -> Option<i64> {
    let s = s.trim();
    let num = |a: usize, b: usize| -> Option<i64> { s.get(a..b).filter(|x| x.bytes().all(|c| c.is_ascii_digit())).and_then(|x| x.parse().ok()) };
    let (y, m, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    if s.as_bytes().get(4) != Some(&b'-') || s.as_bytes().get(7) != Some(&b'-') || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let mut secs = days_from_civil(y, m, d) * 86_400;
    if s.len() == 10 {
        return Some(secs);
    }
    if !matches!(s.as_bytes().get(10), Some(b'T') | Some(b' ')) {
        return None;
    }
    let (hh, mm) = (num(11, 13)?, num(14, 16)?);
    let mut i = 16;
    let mut ss = 0;
    if s.as_bytes().get(16) == Some(&b':') {
        ss = num(17, 19)?;
        i = 19;
        if s.as_bytes().get(19) == Some(&b'.') {
            i = 20;
            while s.as_bytes().get(i).is_some_and(|c| c.is_ascii_digit()) {
                i += 1;
            }
        }
    }
    secs += hh * 3600 + mm * 60 + ss;
    let rest = &s[i..];
    if rest.is_empty() {
        return Some(secs - local_offset_secs());
    }
    if rest.eq_ignore_ascii_case("z") {
        return Some(secs);
    }
    let sign = match rest.as_bytes()[0] {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let digits: String = rest[1..].chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() != 4 {
        return None;
    }
    let off = digits[..2].parse::<i64>().ok()? * 3600 + digits[2..].parse::<i64>().ok()? * 60;
    Some(secs - sign * off)
}

/// `formatUpdated(iso)`: "12/8/2026 10:38:11 AM" in local time.
fn format_updated(iso: &str) -> String {
    let Some(secs) = parse_iso(iso) else { return String::new() };
    let local = secs + local_offset_secs();
    let (y, m, d) = civil_from_days(local.div_euclid(86_400));
    let t = local.rem_euclid(86_400);
    let h24 = t / 3600;
    let h = if h24 % 12 == 0 { 12 } else { h24 % 12 };
    format!("{m}/{d}/{y} {h}:{:02}:{:02} {}", (t % 3600) / 60, t % 60, if h24 < 12 { "AM" } else { "PM" })
}

// ---------------------------------------------------------------------------
// Native open / save dialogs (comdlg32)
// ---------------------------------------------------------------------------

use crate::filedlg as dlg;

const LIST_FILES: &str = "Filter lists (*.txt;*.list;*.hosts)\0*.txt;*.list;*.hosts\0All files (*.*)\0*.*";
const TEXT_FILES: &str = "Text files (*.txt)\0*.txt\0All files (*.*)\0*.*";

/// Read a text file the way FileReader.readAsText does (UTF-8, BOMs honoured).
fn read_text(path: &std::path::Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.len() > 40 * 1024 * 1024 {
        return Err("That file is larger than 40 MB".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return Ok(String::from_utf16_lossy(&units));
    }
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return Ok(String::from_utf16_lossy(&units));
    }
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    Ok(String::from_utf8_lossy(body).into_owned())
}

/// `readListFile(file)`: rule count and `! Title:` of a list file.
fn read_list(path: &std::path::Path) -> Result<Picked, String> {
    let text = read_text(path)?;
    let rules = text
        .split('\n')
        .filter(|l| {
            let t = l.trim();
            let hash_comment = t.starts_with('#') && t[1..].chars().next().is_none_or(char::is_whitespace);
            !t.is_empty() && !t.starts_with('!') && !hash_comment
        })
        .count();
    let head: String = text.chars().take(4000).collect();
    let mut title = String::new();
    for line in head.split('\n') {
        let line = line.trim_end_matches('\r');
        let Some(rest) = line.strip_prefix('!').or_else(|| line.strip_prefix('#')) else { continue };
        let rest = rest.trim_start();
        if rest.len() >= 6 && rest[..6].eq_ignore_ascii_case("title:") {
            let v = rest[6..].trim();
            if !v.is_empty() {
                title = v.chars().take(80).collect::<String>().trim().to_string();
                break;
            }
        }
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(Picked { name, text, rules, title })
}

// ---------------------------------------------------------------------------
// Small painters
// ---------------------------------------------------------------------------

/// The `.fe-check` tick (svg 11x9: M1 4.6L4 7.6 10 1).
fn tick(ui: &Ui, center: egui::Pos2, color: Color32, width: f32) {
    let o = center - vec2(5.5, 4.5);
    ui.painter().add(Shape::line(vec![o + vec2(1.0, 4.6), o + vec2(4.0, 7.6), o + vec2(10.0, 1.0)], Stroke::new(width, color)));
}

/// `.fe-check`: 17 px accent box with a tick, or an empty outline.
fn fe_check(ui: &Ui, p: &Palette, min: egui::Pos2, on: bool, id: Id) -> Response {
    let rect = Rect::from_min_size(min, vec2(17.0, 17.0));
    let resp = hit(ui, rect.expand(2.0), id);
    let t = tween(ui.ctx(), id.with("on"), if on { 1.0 } else { 0.0 }, 0.15, anim::ease);
    if t > 0.01 {
        fill(ui, rect, 4.0, fade(p.accent, t));
        // The web svg sits 3.5 px right of centre (button padding).
        tick(ui, rect.center() + vec2(3.5, 0.0), fade(p.accent_contrast, t), 1.8);
    }
    if t < 0.99 {
        ui.painter().rect_stroke(rect.shrink(0.75), cr(4.0), Stroke::new(1.5_f32, fade(p.line_strong, 1.0 - t)), StrokeKind::Inside);
    }
    resp
}

/// The native checkbox of the filter picker (18 px, `accent-color`).
fn native_check(ui: &Ui, p: &Palette, rect: Rect, on: bool) {
    if on {
        fill(ui, rect, 3.0, p.accent);
        tick(ui, rect.center(), p.accent_contrast, 2.0);
    } else if p.dark {
        frame(ui, rect, 3.0, Color32::from_rgb(59, 59, 59), Color32::from_rgb(133, 133, 133));
    } else {
        frame(ui, rect, 3.0, Color32::WHITE, Color32::from_rgb(118, 118, 118));
    }
}

/// `.fe-icon-btn`: 38x36, transparent, s2 on hover, 20 px icon.
fn fe_icon_btn(ui: &Ui, p: &Palette, min: egui::Pos2, name: &str, tip: &str, id: Id) -> Response {
    let r = Rect::from_min_size(min, vec2(38.0, 36.0));
    let resp = hit(ui, r, id);
    let h = anim::hover(ui.ctx(), id, resp.hovered(), 0.15);
    fill(ui, r, 5.0, fade(p.s2, h));
    icon(ui, name, r.center(), 20.0, p.text);
    resp.on_hover_text(tip)
}

/// A frameless single-line input (the editor's search boxes).
fn bare_input(ui: &mut Ui, rect: Rect, value: &mut String, hint: &str, id: Id, size: f32, w: W, color: Color32, hint_color: Color32) -> Response {
    let fid = font(size, w);
    let edit = egui::TextEdit::singleline(value)
        .id(id)
        .frame(false)
        .font(fid.clone())
        .text_color(color)
        .hint_text(egui::RichText::new(hint).color(hint_color).font(fid))
        .margin(egui::Margin::ZERO)
        .desired_width(rect.width());
    ui.put(rect, edit)
}

/// A child Ui painting and interacting only inside `rect`.
fn child(ui: &mut Ui, rect: Rect) -> Ui {
    let clip = rect.intersect(ui.clip_rect());
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
    c.set_clip_rect(clip);
    c
}

// ---------------------------------------------------------------------------
// The Filter Editor
// ---------------------------------------------------------------------------

enum Act {
    Select(String),
    Toggle(String),
    ToggleGroup(String),
    ItemMenu(String, Rect),
    Load(String),
    LoadMore,
    AddRule,
    SaveInline,
    DeleteRule(usize),
    ImportRules,
    Syntax,
    Close,
    Picker,
    EditorMenu(Rect),
    Toast(&'static str),
}

pub fn filter_editor(app: &mut App, page: &mut Page) {
    let ctx = page.ui.ctx().clone();
    let _ = CTX.set(ctx.clone());
    let p = page.p;

    // Entering the editor resets the selection and the inline editor (go()).
    let start = app.screen_start;
    let fresh = with(|s| {
        let fresh = s.entered != Some(start);
        if fresh {
            s.entered = Some(start);
            s.adding = false;
            s.new_rule.clear();
            s.view = None;
            s.reload_at = None;
        }
        fresh
    });
    if fresh {
        app.s.selected_filter = "user".into();
    }

    // Esc leaves the inline rule editor.
    if ctx.input(|i| i.key_pressed(Key::Escape)) && app.modal.is_none() && app.menu.is_none() {
        with(|s| s.adding = false);
    }

    // `#screen.fe { padding: 18px 24px 24px }`, `.fe-layout { min-height: 560px }`.
    let vp = page.ui.clip_rect();
    let origin = page.ui.max_rect().top();
    let rise = (page.y - origin - 18.0).max(0.0);
    let top = origin + 18.0 + rise;
    let h = (vp.height() - 42.0).max(560.0);
    let area = Rect::from_min_max(pos2(vp.left() + 24.0, top), pos2(vp.right() - 34.0, top + h));
    let left = Rect::from_min_max(area.min, pos2(area.left() + 300.0, area.bottom()));
    let right = Rect::from_min_max(pos2(left.right() + 14.0, area.top()), area.max);

    let selected_id = if find(app, &app.s.selected_filter).is_some() { app.s.selected_filter.clone() } else { "user".to_string() };
    let source = find(app, &selected_id).and_then(rule_source);

    // Debounced reload after typing in "Search rule" (queueRuleReload).
    let due = with(|s| match s.reload_at {
        Some(t) if app.time >= t => {
            s.reload_at = None;
            true
        }
        Some(_) => {
            crate::anim::frame_after(&ctx, 0.06);
            false
        }
        None => false,
    });
    if due {
        if let Some(src) = source.clone() {
            load_rules(app, src, false);
        }
    }

    let mut acts: Vec<Act> = Vec::new();
    draw_left(app, page.ui, &p, left, &selected_id, &mut acts);
    draw_right(app, page.ui, &p, right, &selected_id, source.as_deref(), &mut acts);

    page.y = area.bottom() + 24.0 - 50.0;

    for a in acts {
        match a {
            Act::Select(id) => {
                app.s.selected_filter = id.clone();
                with(|s| s.adding = false);
                if let Some(src) = find(app, &id).and_then(rule_source) {
                    load_rules(app, src, false);
                }
            }
            Act::Toggle(id) => {
                if let Some(f) = find_mut(app, &id) {
                    f.on = !f.on;
                    app.persist();
                    app.configure();
                }
            }
            Act::ToggleGroup(id) => {
                if let Some(g) = app.s.filters.iter_mut().find(|g| g.id == id) {
                    g.open = !g.open;
                }
            }
            Act::ItemMenu(id, anchor) => item_menu(app, &id, anchor),
            Act::Load(src) => load_rules(app, src, false),
            Act::LoadMore => {
                if let Some(src) = source.clone() {
                    load_rules(app, src, true);
                }
            }
            Act::AddRule => {
                app.s.selected_filter = "user".into();
                with(|s| {
                    s.adding = true;
                    s.focus_new = true;
                });
            }
            Act::SaveInline => {
                let text = with(|s| s.new_rule.clone());
                add_rule(app, &text);
            }
            Act::DeleteRule(i) => {
                if i < app.s.user_rules.len() {
                    app.s.user_rules.remove(i);
                    set_user_count(app);
                    app.persist();
                    app.configure();
                }
            }
            Act::ImportRules => import_rules(app),
            Act::Syntax => app.custom_dialog("Filtering rules syntax", 440.0, crate::screens::protection::filtering_syntax_dialog),
            Act::Close => app.go("tools"),
            Act::Picker => open_add_filters(app, "catalog"),
            Act::EditorMenu(anchor) => app.open_menu(
                anchor,
                260.0,
                vec![
                    MenuItem::new("Add filter", run(|app| open_add_filters(app, "catalog"))),
                    MenuItem::new(
                        "Update all filters",
                        run(|app| {
                            app.notify("Updating filters…");
                            update_all_filters(app);
                        }),
                    ),
                    MenuItem::sep(),
                    MenuItem::new(
                        "Imported filter rules apply through the local proxy",
                        run(|app| app.notify("Custom filters are stored locally and applied through the proxy.")),
                    ),
                ],
            ),
            Act::Toast(t) => app.notify(t),
        }
    }
}

fn draw_left(app: &App, ui: &mut Ui, p: &Palette, rect: Rect, selected: &str, acts: &mut Vec<Act>) {
    frame(ui, rect, 14.0, p.bg, p.line2);
    let inner = rect.shrink(1.0);
    let t = inner.top();

    // .fe-search
    icon(ui, "search", pos2(inner.left() + 18.0 + 9.0, t + 29.5), 18.0, p.accent_text);
    let mut q = with(|s| s.filter_q.clone());
    let before = q.clone();
    bare_input(
        ui,
        Rect::from_min_max(pos2(inner.left() + 51.0, t + 19.5), pos2(inner.right() - 18.0, t + 40.5)),
        &mut q,
        "Search filter",
        Id::new("fe-filter-search"),
        14.0,
        W::Regular,
        p.text,
        p.text2,
    );
    if q != before {
        with(|s| s.filter_q = q.clone());
    }
    hline(ui, inner.left(), inner.right(), t + 59.0, p.line);

    // .fe-installed
    text_mid(ui, inner.left() + 18.0, t + 60.0 + 28.0, txt("Installed filters", 14.0, W::Regular, p.text));
    hline(ui, inner.left(), inner.right(), t + 115.0, p.line);

    // .fe-groups
    let list = Rect::from_min_max(pos2(inner.left(), t + 116.0), pos2(inner.right(), inner.bottom() - 48.0));
    let ql = q.to_lowercase();
    let user_count = app.s.user_rules.len();
    let mut c = child(ui, list);
    egui::ScrollArea::vertical().id_salt("fe-groups").auto_shrink([false, false]).show(&mut c, |ui| {
        let x0 = ui.max_rect().left();
        let w = list.width();
        let y0 = ui.max_rect().top();
        let mut y = y0;
        for g in &app.s.filters {
            let filters: Vec<&Filter> = g.filters.iter().filter(|f| ql.is_empty() || f.name.to_lowercase().contains(&ql)).collect();
            if filters.is_empty() {
                continue;
            }
            let open = g.open || !ql.is_empty();
            let hr = Rect::from_min_size(pos2(x0, y), vec2(w, 40.0));
            let resp = ui.interact(hr, Id::new(("fe-group", g.id.as_str())), Sense::click());
            fill(ui, hr, 0.0, p.s2);
            hline(ui, hr.left(), hr.right(), hr.bottom() - 1.0, p.line);
            let col = if g.id == "custom" { p.text } else { p.text2 };
            text_mid(ui, x0 + 16.0, hr.top() + 19.5, txt(&g.title, 12.0, W::Semibold, col));
            if resp.clicked() {
                acts.push(Act::ToggleGroup(g.id.clone()));
            }
            y += 40.0;
            if open {
                for f in filters {
                    y += filter_item(ui, p, f, user_count, selected == f.id, x0, y, w, acts);
                }
            }
        }
        ui.advance_cursor_after_rect(Rect::from_min_size(pos2(x0, y0), vec2(w, (y - y0).max(1.0))));
    });

    // .fe-footer
    let ft = inner.bottom() - 48.0;
    hline(ui, inner.left(), inner.right(), ft, p.line2);
    let by = ft + 6.5;
    if fe_icon_btn(ui, p, pos2(inner.left() + 8.0, by), "plus", "Add filter", Id::new("fe-add-filter")).clicked() {
        acts.push(Act::Picker);
    }
    let gear = fe_icon_btn(ui, p, pos2(inner.left() + 48.0, by), "settings2", "Filter settings", Id::new("fe-filter-menu"));
    if gear.clicked() {
        acts.push(Act::EditorMenu(gear.rect));
    }
}

/// `filterItem(f, selected)`; returns its height.
#[allow(clippy::too_many_arguments)]
fn filter_item(ui: &Ui, p: &Palette, f: &Filter, user_count: usize, selected: bool, x0: f32, y: f32, w: f32, acts: &mut Vec<Act>) -> f32 {
    let ctx = ui.ctx();
    let is_user = f.id == "user";
    let text_x = x0 + 14.0 + 17.0 + 10.0;
    let text_w = w - (text_x - x0) - 12.0;
    let name_g = txt(&f.name, 13.0, W::Semibold, p.text).wrap(text_w).lh(17.0).galley(ctx);
    let meta = if is_user { String::new() } else { format!("{} updated {}", f.version, format_updated(&f.updated)) };
    let meta_g = (!is_user).then(|| txt(&meta, 11.0, W::Regular, p.text2).wrap(text_w).lh(15.0).galley(ctx));
    let count = if is_user { format!("{} rule{}", user_count, if user_count == 1 { "" } else { "s" }) } else { format!("{} rules", f.rules) };
    let count_g = txt(&count, 11.0, W::Regular, p.text2).wrap(text_w).lh(15.0).galley(ctx);
    let name_h = name_g.size().y.max(17.0);
    let meta_h = meta_g.as_ref().map_or(0.0, |g| 2.0 + g.size().y.max(15.0));
    let count_h = count_g.size().y.max(15.0);
    let h = 9.0 + name_h + meta_h + count_h + 2.0 + 15.0 + 10.0 + 1.0;
    let rect = Rect::from_min_size(pos2(x0, y), vec2(w, h));
    if !ui.is_rect_visible(rect) {
        return h;
    }
    let id = Id::new(("fe-filter", f.id.as_str()));
    let resp = ui.interact(rect, id, Sense::click());
    let hov = anim::hover(ctx, id, resp.hovered(), 0.15);
    if selected {
        fill(ui, rect, 0.0, p.accent_soft);
    } else if hov > 0.01 {
        fill(ui, rect, 0.0, fade(p.s1, hov));
    }
    hline(ui, rect.left(), rect.right(), rect.bottom() - 1.0, p.line);
    let check = fe_check(ui, p, pos2(x0 + 14.0, y + 11.0), f.on, id.with("check")).on_hover_text("Toggle filter");
    let mut ty = y + 9.0;
    ui.painter().galley(pos2(text_x, ty), name_g, p.text);
    ty += name_h;
    if let Some(g) = meta_g {
        ty += 2.0;
        ui.painter().galley(pos2(text_x, ty), g, p.text2);
        ty += meta_h - 2.0;
    }
    ui.painter().galley(pos2(text_x, ty), count_g, p.text2);
    ty += count_h + 2.0;
    let mut tx = text_x;
    for tag in &f.tags {
        let s = text_at(ui, pos2(tx, ty), txt(tag, 11.0, W::Regular, p.accent_text).lh(15.0));
        tx += s.x + 6.0;
    }
    if check.clicked() {
        acts.push(Act::Toggle(f.id.clone()));
    } else if resp.clicked() {
        acts.push(Act::Select(f.id.clone()));
    } else if resp.secondary_clicked() {
        let at = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(rect.center());
        acts.push(Act::ItemMenu(f.id.clone(), Rect::from_min_size(at, vec2(1.0, 1.0))));
    }
    h
}

#[allow(clippy::too_many_arguments)]
fn draw_right(app: &App, ui: &mut Ui, p: &Palette, rect: Rect, selected: &str, source: Option<&str>, acts: &mut Vec<Act>) {
    let ctx = ui.ctx().clone();
    frame(ui, rect, 14.0, p.bg, p.line2);
    let inner = rect.shrink(1.0);
    let t = inner.top();
    let is_user = selected == "user";

    // .fe-search-rule
    icon(ui, "search", pos2(inner.left() + 20.0 + 9.5, t + 29.5), 19.0, p.accent_text);
    let close = Rect::from_min_size(pos2(inner.right() - 20.0 - 28.0, t + 15.5), vec2(28.0, 28.0));
    let mut q = with(|s| s.rule_q.clone());
    let before = q.clone();
    bare_input(
        ui,
        Rect::from_min_max(pos2(inner.left() + 55.0, t + 19.5), pos2(close.left() - 14.0, t + 40.5)),
        &mut q,
        "Search rule",
        Id::new("fe-rule-search"),
        14.0,
        W::Regular,
        p.text,
        p.text2,
    );
    if q != before {
        let time = app.time;
        with(|s| {
            s.rule_q = q.clone();
            if !is_user && source.is_some() {
                s.reload_at = Some(time + 0.35);
            }
        });
    }
    let cid = Id::new("fe-close");
    let cr_ = hit(ui, close, cid);
    let ch = anim::hover(&ctx, cid, cr_.hovered(), 0.15);
    if ch > 0.01 {
        frame(ui, close, 7.0, fade(p.s2, ch), fade(p.line2, ch));
    }
    icon(ui, "close", close.center(), 19.0, p.accent_text);
    if cr_.on_hover_text("Close filter editor").clicked() {
        acts.push(Act::Close);
    }
    hline(ui, inner.left(), inner.right(), t + 59.0, p.line2);

    // .fe-rules-head
    let hy = t + 60.0 + 25.0;
    text_mid(ui, inner.left() + 22.0, hy, txt("Filtering rules", 14.0, W::Regular, p.text));
    let st = txt("Filtering rules syntax", 13.0, W::Regular, p.accent_text);
    let sw = text_size(ui, &st).x;
    let sx = inner.right() - 22.0 - sw;
    let sr = Rect::from_min_size(pos2(sx, hy - 9.5), vec2(sw, 19.0));
    let syn = hit(ui, sr, Id::new("fe-syntax"));
    text_mid(ui, sx, hy, st);
    hline(ui, sx, sx + sw, hy + 8.0, p.accent_text);
    if syn.clicked() {
        acts.push(Act::Syntax);
    }

    // Body.
    let body = Rect::from_min_max(pos2(inner.left(), t + 110.0), pos2(inner.right(), inner.bottom() - 48.0));
    if !is_user {
        let src = source.unwrap_or("");
        let state = with(|s| match &s.view {
            Some(v) if v.key == src => Some((v.loading, v.error.clone(), v.lines.is_empty())),
            _ => None,
        });
        match state {
            None => {
                fe_note(ui, p, body, "Loading rules…");
                if !src.is_empty() {
                    acts.push(Act::Load(src.to_string()));
                }
            }
            Some((true, _, true)) => fe_note(ui, p, body, "Loading rules…"),
            Some((false, err, _)) if !err.is_empty() => fe_note(ui, p, body, &err),
            Some(_) => view_list(ui, p, body, acts),
        }
    } else {
        let (adding, focus) = with(|s| (s.adding, std::mem::replace(&mut s.focus_new, false)));
        if app.s.user_rules.is_empty() && !adding {
            empty_state(ui, p, body, acts);
        } else {
            let mut list_top = body.top();
            if adding {
                inline_row(ui, p, Rect::from_min_max(body.min, pos2(body.right(), body.top() + 59.0)), focus, acts);
                list_top += 59.0;
            }
            if !app.s.user_rules.is_empty() {
                let list = Rect::from_min_max(pos2(body.left(), list_top), body.max);
                let rq = q.to_lowercase();
                let idx = with(|s| {
                    let key = (rq.clone(), app.s.user_rules.len());
                    if s.user_cache.0 != key.0 || s.user_cache.1 != key.1 || (rq.is_empty() && s.user_cache.2.len() != key.1) {
                        let v: Vec<usize> = if rq.is_empty() {
                            (0..app.s.user_rules.len()).collect()
                        } else {
                            app.s.user_rules.iter().enumerate().filter(|(_, r)| r.to_lowercase().contains(&rq)).map(|(i, _)| i).collect()
                        };
                        s.user_cache = (key.0, key.1, v);
                    }
                    s.user_cache.2.clone()
                });
                if idx.is_empty() {
                    fe_note(ui, p, list, "No rules match that search.");
                } else {
                    user_list(app, ui, p, list, &idx, acts);
                }
            }
        }
    }

    // .fe-toolbar
    let ft = inner.bottom() - 48.0;
    hline(ui, inner.left(), inner.right(), ft, p.line2);
    let by = ft + 6.5;
    let x = inner.left() + 8.0;
    if fe_icon_btn(ui, p, pos2(x, by), "plus", "Add rule", Id::new("fe-tb-add")).clicked() {
        acts.push(Act::AddRule);
    }
    if fe_icon_btn(ui, p, pos2(x + 40.0, by), "minus", "Remove rule", Id::new("fe-tb-remove")).clicked() {
        acts.push(Act::Toast("Select a rule to remove it."));
    }
    fill(ui, Rect::from_min_size(pos2(x + 84.0, ft + 11.5), vec2(1.0, 26.0)), 0.0, p.s3);
    if fe_icon_btn(ui, p, pos2(x + 91.0, by), "settings2", "Settings", Id::new("fe-tb-settings")).clicked() {
        acts.push(Act::Toast("Rule editor settings"));
    }
    if fe_icon_btn(ui, p, pos2(x + 131.0, by), "pencil", "Edit rule", Id::new("fe-tb-edit")).clicked() {
        acts.push(Act::AddRule);
    }
}

/// `.fe-loading`.
fn fe_note(ui: &Ui, p: &Palette, rect: Rect, text: &str) {
    let g = txt(text, 13.0, W::Regular, p.text2).wrap(rect.width() - 36.0).galley(ui.ctx());
    ui.painter().with_clip_rect(rect).galley(pos2(rect.left() + 18.0, rect.top() + 22.0), g, p.text2);
}

/// `.fe-empty`: the illustration and the two buttons.
fn empty_state(ui: &Ui, p: &Palette, body: Rect, acts: &mut Vec<Act>) {
    let cx = body.center().x;
    let art_top = body.top() + 48.0;
    // viewBox 190x200 in a 180x180 box (meet): 171x180.
    let art = Rect::from_center_size(pos2(cx, art_top + 90.0), vec2(171.0, 180.0));
    egui::Image::from_bytes("bytes://cn/fe-illustration.svg", ILLUSTRATION.as_bytes()).fit_to_exact_size(art.size()).paint_at(ui, art);
    let ty = art_top + 180.0 + 6.0;
    let t = txt("There are no user rules yet", 14.0, W::Regular, p.text2);
    let tw = text_size(ui, &t).x;
    text_mid(ui, cx - tw / 2.0, ty + 10.0, t);
    let by = ty + 20.0 + 26.0;
    let a = Rect::from_min_size(pos2(cx - 15.0 - 196.0, by), vec2(196.0, 36.0));
    let b = Rect::from_min_size(pos2(cx + 15.0, by), vec2(196.0, 36.0));
    if button_at(ui, p, a, "Add a rule", None, Kind::Primary, true, Id::new("fe-empty-add")).clicked() {
        acts.push(Act::AddRule);
    }
    if button_at(ui, p, b, "Import rules", None, Kind::Primary, true, Id::new("fe-empty-import")).clicked() {
        acts.push(Act::ImportRules);
    }
}

/// `.rule-edit-row`: the inline "add a rule" field.
fn inline_row(ui: &mut Ui, p: &Palette, rect: Rect, focus: bool, acts: &mut Vec<Act>) {
    hline(ui, rect.left(), rect.right(), rect.bottom() - 1.0, p.line);
    let cy = rect.top() + 10.0 + 19.0;
    let save = fe_check(ui, p, pos2(rect.left() + 18.0, cy - 8.5), true, Id::new("fe-inline-save")).on_hover_text("Save rule");
    let field = Rect::from_min_max(pos2(rect.left() + 18.0 + 17.0 + 12.0, rect.top() + 10.0), pos2(rect.right() - 18.0, rect.top() + 48.0));
    let id = Id::new("fe-new-rule");
    let focused = ui.ctx().memory(|m| m.has_focus(id));
    frame(ui, field, 5.0, p.bg, if focused { p.accent } else { p.line_strong });
    let mut v = with(|s| s.new_rule.clone());
    let inner = Rect::from_min_max(pos2(field.left() + 12.0, field.center().y - 9.0), pos2(field.right() - 12.0, field.center().y + 9.0));
    let resp = bare_input(ui, inner, &mut v, "Enter a filtering rule, e.g. ||ads.example.com^", id, 13.0, W::Mono, p.text, p.text3);
    if focus {
        resp.request_focus();
    }
    let enter = resp.lost_focus() && ui.ctx().input(|i| i.key_pressed(Key::Enter));
    with(|s| s.new_rule = v);
    if save.clicked() || enter {
        acts.push(Act::SaveInline);
    }
}

/// `.fe-rule-check`: accent square with a white tick.
fn rule_check(ui: &Ui, p: &Palette, min: egui::Pos2) {
    let r = Rect::from_min_size(min, vec2(17.0, 17.0));
    fill(ui, r, 4.0, p.accent);
    // The 24-unit check path in an 11x9 svg box keeps its aspect ratio
    // (x0.375): a small, thin, centred tick.
    let c = r.center();
    let k = 0.375;
    let pts = [(4.6, 12.6), (9.4, 17.4), (19.0, 7.8)].iter().map(|&(x, y)| c + vec2((x - 12.0) * k, (y - 12.0) * k)).collect();
    ui.painter().add(Shape::line(pts, Stroke::new(1.75_f32 * k, Color32::WHITE)));
}

/// `ruleRowsHtml(view)`, virtualised: only the rows in view are laid out.
fn view_list(ui: &mut Ui, p: &Palette, rect: Rect, acts: &mut Vec<Act>) {
    let mut c = child(ui, rect);
    let g = ST.lock().unwrap_or_else(|e| e.into_inner());
    let Some(v) = g.as_ref().and_then(|s| s.view.as_ref()) else { return };
    let more = v.next < v.total;
    let mut load_more = false;
    egui::ScrollArea::vertical().id_salt(("fe-rules", v.key.as_str())).auto_shrink([false, false]).show_viewport(&mut c, |ui, vpr| {
        let o = ui.max_rect().min;
        let x = o.x + 18.0;
        let w = rect.width() - 36.0;
        let pad = 4.0;
        // First visible row.
        let from = v.tops.partition_point(|t| pad + t + COMMENT_H.max(RULE_H) < vpr.min.y);
        for i in from..v.lines.len() {
            let y = pad + v.tops[i];
            if y > vpr.max.y {
                break;
            }
            let line = &v.lines[i];
            if line.starts_with('!') {
                let r = Rect::from_min_size(pos2(x, o.y + y), vec2(w, COMMENT_H));
                hline(ui, r.left(), r.right(), r.bottom() - 1.0, p.line);
                text_clip(ui, r.left() + 12.0, r.top() + 7.0 + 9.0 + 3.5, w - 24.0, txt(line, 13.0, W::Mono, p.text2)); // Consolas: measured
            } else {
                let r = Rect::from_min_size(pos2(x, o.y + y), vec2(w, RULE_H));
                hline(ui, r.left(), r.right(), r.bottom() - 1.0, p.line);
                rule_check(ui, p, pos2(r.left(), r.center().y - 9.0));
                text_clip(ui, r.left() + 29.0, r.center().y + 3.0, w - 29.0, txt(line, 13.0, W::Mono, p.text)); // Consolas: measured
            }
        }
        let mut y = pad + v.height;
        if v.loading {
            text_mid(ui, x + 12.0, o.y + y + 21.0, txt("Loading rules…", 13.0, W::Regular, p.text2));
            y += 42.0;
        } else if more {
            let r = Rect::from_min_size(pos2(x, o.y + y), vec2(w, 42.0));
            let resp = hit(ui, r, Id::new("fe-more"));
            let s = text_mid(ui, x + 12.0, r.center().y, txt("Show more rules", 13.0, W::Regular, p.accent_text));
            if resp.hovered() {
                hline(ui, x + 12.0, x + 12.0 + s.x, r.center().y + 8.0, p.accent_text);
            }
            if resp.clicked() {
                load_more = true;
            }
            y += 42.0;
        }
        let count = format!("Showing {} of {} rules", commas(v.lines.len()), commas(v.total));
        text_at(ui, pos2(x + 12.0, o.y + y + 10.0), txt(&count, 11.0, W::Regular, p.text2));
        y += 10.0 + 15.0 + 14.0 + 12.0;
        ui.advance_cursor_after_rect(Rect::from_min_size(o, vec2(rect.width(), y)));
    });
    drop(g);
    if load_more {
        acts.push(Act::LoadMore);
    }
}

/// The user rules list (`.rules-list` of `.rule-row`s with delete buttons).
fn user_list(app: &App, ui: &mut Ui, p: &Palette, rect: Rect, idx: &[usize], acts: &mut Vec<Act>) {
    let mut c = child(ui, rect);
    egui::ScrollArea::vertical().id_salt("fe-user-rules").auto_shrink([false, false]).show_viewport(&mut c, |ui, vpr| {
        let o = ui.max_rect().min;
        let x = o.x + 18.0;
        let w = rect.width() - 36.0;
        let pad = 4.0;
        let from = (((vpr.min.y - pad) / RULE_H).floor().max(0.0)) as usize;
        let to = ((((vpr.max.y - pad) / RULE_H).ceil().max(0.0)) as usize + 1).min(idx.len());
        for (k, &i) in idx.iter().enumerate().take(to).skip(from) {
            let Some(rule) = app.s.user_rules.get(i) else { continue };
            let r = Rect::from_min_size(pos2(x, o.y + pad + k as f32 * RULE_H), vec2(w, RULE_H));
            hline(ui, r.left(), r.right(), r.bottom() - 1.0, p.line);
            rule_check(ui, p, pos2(r.left(), r.center().y - 9.0));
            text_clip(ui, r.left() + 29.0, r.center().y + 3.0, w - 29.0 - 36.0, txt(rule, 13.0, W::Mono, p.text)); // Consolas: measured
            let del = Rect::from_min_size(pos2(r.right() - 24.0, r.center().y - 12.0), vec2(24.0, 24.0));
            let id = Id::new(("fe-del", i));
            let resp = hit(ui, del, id);
            let h = anim::hover(ui.ctx(), id, resp.hovered(), 0.15);
            icon(ui, "close", del.center(), 17.0, mix(p.bad, p.text2, h));
            if resp.on_hover_text("Delete rule").clicked() {
                acts.push(Act::DeleteRule(i));
            }
        }
        let total = pad + idx.len() as f32 * RULE_H + 12.0;
        ui.advance_cursor_after_rect(Rect::from_min_size(o, vec2(rect.width(), total)));
    });
}

/// `loadRules(source, append)`: one page of 400 rules from the engine.
fn load_rules(app: &App, source: String, append: bool) {
    let (seq, offset, query) = with(|s| {
        s.seq += 1;
        s.reload_at = None;
        let prev = s.view.take().filter(|v| v.key == source);
        let offset = if append { prev.as_ref().map_or(0, |v| v.next) } else { 0 };
        let mut v = RuleView {
            key: source.clone(),
            loading: true,
            lines: Vec::new(),
            tops: Vec::new(),
            height: 0.0,
            next: offset,
            total: prev.as_ref().map_or(0, |v| v.total),
            error: String::new(),
        };
        if append {
            if let Some(prev) = prev {
                v.lines = prev.lines;
                v.tops = prev.tops;
                v.height = prev.height;
            }
        }
        s.view = Some(v);
        (s.seq, offset, s.rule_q.clone())
    });
    spawn(
        app,
        move || blocker::filter_rules(&source, offset, 400, Some(query)),
        move |_app, r| {
            with(|s| {
                if s.seq != seq {
                    return;
                }
                let Some(v) = s.view.as_mut() else { return };
                v.loading = false;
                match r {
                    Ok(page) => {
                        if append {
                            v.lines.extend(page.lines);
                        } else {
                            v.lines = page.lines;
                        }
                        v.next = page.next;
                        v.total = page.total;
                        v.error.clear();
                        v.layout();
                    }
                    Err(e) => v.error = if e.is_empty() { "Could not load rules".into() } else { e },
                }
            });
        },
    );
}

/// `addRule(text)`.
fn add_rule(app: &mut App, text: &str) {
    let rule = text.trim();
    if rule.is_empty() {
        app.notify("Enter a rule first");
        return;
    }
    app.s.user_rules.push(rule.to_string());
    set_user_count(app);
    app.persist();
    with(|s| {
        s.adding = false;
        s.new_rule.clear();
    });
    app.configure();
    app.notify("Rule added");
}

/// `importRules()`: a .txt file of rules, one per line.
fn import_rules(app: &App) {
    if with(|s| std::mem::replace(&mut s.importing, true)) {
        return;
    }
    let owner = crate::win::hwnd();
    spawn(
        app,
        move || dlg::run(owner, "Import rules", TEXT_FILES, "", false).map(|path| read_text(&path)),
        |app, r| {
            with(|s| s.importing = false);
            match r {
                None => {}
                Some(Err(e)) => app.notify(e),
                Some(Ok(text)) => {
                    let lines: Vec<String> = text.split('\n').map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
                    if lines.is_empty() {
                        app.notify("No rules found in that file");
                        return;
                    }
                    let n = lines.len();
                    app.s.user_rules.extend(lines);
                    set_user_count(app);
                    app.persist();
                    app.configure();
                    app.notify(format!("{n} rule{} imported", if n == 1 { "" } else { "s" }));
                }
            }
        },
    );
}

// ---------------------------------------------------------------------------
// Custom list menu (right-click on a list): rename, update, export, remove
// ---------------------------------------------------------------------------

fn item_menu(app: &mut App, id: &str, anchor: Rect) {
    let Some(f) = find(app, id) else { return };
    let mut items = Vec::new();
    let fid = f.id.clone();
    if f.custom {
        let a = fid.clone();
        items.push(MenuItem::new(
            "Rename",
            run(move |app| {
                let name = find(app, &a).map(|f| f.name.clone()).unwrap_or_default();
                with(|s| s.rename = (a.clone(), name));
                app.custom_dialog("Rename filter list", 440.0, rename_draw);
            }),
        ));
    }
    if f.custom && !f.url.is_empty() && !f.file_id.is_empty() {
        let a = fid.clone();
        items.push(MenuItem::new("Update now", run(move |app| update_custom_list(app, &a))));
    }
    if f.custom && !f.file_id.is_empty() {
        let a = fid.clone();
        items.push(MenuItem::new("Export rules", run(move |app| export_list(app, &a))));
    }
    if !f.home.is_empty() {
        let home = f.home.clone();
        items.push(MenuItem::new("Open homepage", run(move |app| open_url(app, &home))));
    }
    if f.id.starts_with("custom-") || f.id.starts_with("catalog-") {
        if !items.is_empty() {
            items.push(MenuItem::sep());
        }
        let a = fid.clone();
        items.push(
            MenuItem::new(
                "Remove",
                run(move |app| {
                    let name = find(app, &a).map(|f| f.name.clone()).unwrap_or_default();
                    let b = a.clone();
                    app.confirm("Remove filter list", &format!("“{name}” and its rules will be removed from CleanNet."), "Remove", true, move |app| remove_list(app, &b));
                }),
            )
            .danger(),
        );
    }
    if !items.is_empty() {
        app.open_menu(anchor, 200.0, items);
    }
}

fn rename_draw(app: &mut App, ui: &mut Ui) {
    let p = app.p;
    let r = ui.max_rect();
    let (id, mut draft) = with(|s| (s.rename.0.clone(), s.rename.1.clone()));
    let mut page = Page::new(ui, p, r.left(), r.width(), r.top(), Id::new("fe-rename"));
    let field = Rect::from_min_size(pos2(page.x, page.y + 4.0), vec2(page.w, 38.0));
    let iid = Id::new("fe-rename-input");
    let resp = text_input(page.ui, &p, field, &mut draft, "List name", iid);
    if !page.ui.ctx().memory(|m| m.focused().is_some()) {
        resp.request_focus();
    }
    let enter = resp.lost_focus() && page.ui.ctx().input(|i| i.key_pressed(Key::Enter));
    page.y += 42.0;
    with(|s| s.rename.1 = draft.clone());
    let clicked = page.actions(&[("Cancel", Kind::Secondary), ("Save", Kind::Primary)]);
    page.finish();
    match clicked {
        Some(0) => app.close_modal(),
        _ if clicked == Some(1) || enter => {
            let name = draft.trim().to_string();
            if name.is_empty() {
                app.notify("Enter a name first");
                return;
            }
            if let Some(f) = find_mut(app, &id) {
                f.name = name;
            }
            app.persist();
            app.close_modal();
        }
        _ => {}
    }
}

fn update_custom_list(app: &mut App, id: &str) {
    let Some(f) = find(app, id) else { return };
    let (fid, url, name, idc) = (f.file_id.clone(), f.url.clone(), f.name.clone(), f.id.clone());
    app.notify(format!("Updating {name}…"));
    spawn(
        app,
        move || blocker::download_filter(&fid, &url).and_then(|_| blocker::custom_filter_info(&fid)),
        move |app, r| match r {
            Ok(info) => {
                if let Some(f) = find_mut(app, &idc) {
                    f.rules = info.rules as u64;
                    if let Some(v) = info.version {
                        f.version = v;
                    }
                    if let Some(e) = info.expires {
                        f.expires = e;
                    }
                    f.updated = iso_now();
                }
                app.persist();
                app.configure();
                app.notify(format!("{name}: {} rules", fmt(info.rules as u64)));
            }
            Err(e) => app.notify(format!("{name}: {e}")),
        },
    );
}


fn export_list(app: &App, id: &str) {
    let Some(f) = find(app, id) else { return };
    let (fid, name) = (f.file_id.clone(), f.name.clone());
    let owner = crate::win::hwnd();
    let safe: String = name.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect();
    spawn(
        app,
        move || -> Option<Result<(), String>> {
            let path = dlg::run(owner, "Export rules", TEXT_FILES, &format!("{safe}.txt"), true)?;
            Some(blocker::read_custom_filter(&fid).and_then(|t| std::fs::write(&path, t).map_err(|e| e.to_string())))
        },
        move |app, r| match r {
            None => {}
            Some(Ok(())) => app.notify(format!("{name}: rules exported")),
            Some(Err(e)) => app.notify(format!("{name}: {e}")),
        },
    );
}

fn remove_list(app: &mut App, id: &str) {
    let mut file = None;
    for g in app.s.filters.iter_mut() {
        if let Some(i) = g.filters.iter().position(|f| f.id == id) {
            let f = g.filters.remove(i);
            if f.custom && !f.file_id.is_empty() {
                file = Some(f.file_id);
            }
        }
    }
    if app.s.selected_filter == id {
        app.s.selected_filter = "user".into();
    }
    app.persist();
    app.configure();
    if let Some(fid) = file {
        app.backend.call(move || blocker::delete_custom_filter(&fid), |app, r| {
            if let Err(e) = r {
                app.notify(e);
            }
        });
    }
}

fn open_url(app: &App, url: &str) {
    let url = url.to_string();
    app.backend.call(move || cleannet::system::open_web_link(url), |app, r| {
        if let Err(e) = r {
            app.notify(e);
        }
    });
}

// ---------------------------------------------------------------------------
// Filter updates (updateAllFilters + refreshFilterMetadata)
// ---------------------------------------------------------------------------

/// `updateStaleCustomLists`: re-download lists added by URL once their own
/// `Expires` (at most a day) has passed. Called every frame; runs a minute
/// after start and then hourly, one list after another.
pub(crate) fn update_stale_custom_lists(app: &mut App, ctx: &egui::Context, now: f64) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static BUSY: AtomicBool = AtomicBool::new(false);
    thread_local! { static NEXT: std::cell::Cell<f64> = const { std::cell::Cell::new(60.0) }; }
    if app.shot_mode() || now < NEXT.with(|n| n.get()) {
        return;
    }
    NEXT.with(|n| n.set(now + 3600.0));
    if BUSY.load(Ordering::SeqCst) {
        return;
    }
    let ms = now_ms();
    let stale: Vec<(String, String, String)> = app
        .s
        .filters
        .iter()
        .flat_map(|g| g.filters.iter())
        .filter(|f| f.custom && !f.url.is_empty() && !f.loading)
        .filter(|f| {
            let updated = parse_iso(&f.updated).map(|s| s * 1000).unwrap_or(0);
            let ttl = if f.expires == 0 { 86_400 } else { f.expires.min(86_400) } as i64;
            ms - updated > ttl * 1000
        })
        .map(|f| (f.id.clone(), f.file_id.clone(), f.url.clone()))
        .collect();
    if stale.is_empty() {
        return;
    }
    BUSY.store(true, Ordering::SeqCst);
    // Off the engine thread: downloads must not hold up protection changes.
    app.backend.spawn(
        ctx,
        move || {
            stale
                .into_iter()
                .map(|(id, fid, url)| {
                    let r = blocker::download_filter(&fid, &url).ok().map(|_| blocker::custom_filter_info(&fid).ok());
                    (id, r)
                })
                .collect::<Vec<_>>()
        },
        |app, lists| {
            for (id, r) in lists {
                // A failed download keeps the list as it was (and is retried
                // next hour), as in the web UI.
                let Some(info) = r else { continue };
                if let Some(f) = find_mut(app, &id) {
                    if let Some(info) = info {
                        f.rules = info.rules as u64;
                        if let Some(v) = info.version {
                            f.version = v;
                        }
                        if let Some(e) = info.expires {
                            f.expires = e;
                        }
                    }
                    f.updated = iso_now();
                }
            }
            app.persist();
            app.configure();
            BUSY.store(false, Ordering::SeqCst);
        },
    );
}

fn update_all_filters(app: &mut App) {
    let customs: Vec<(String, String, String)> = app
        .s
        .filters
        .iter()
        .flat_map(|g| g.filters.iter())
        .filter(|f| f.custom && !f.url.is_empty())
        .map(|f| (f.id.clone(), f.file_id.clone(), f.url.clone()))
        .collect();
    spawn(
        app,
        move || {
            let report = blocker::update_filters(true);
            let lists: Vec<(String, Option<Option<blocker::CustomFilterInfo>>)> = customs
                .into_iter()
                .map(|(id, fid, url)| {
                    let r = blocker::download_filter(&fid, &url).ok().map(|_| blocker::custom_filter_info(&fid).ok());
                    (id, r)
                })
                .collect();
            let catalog = blocker::filter_catalog();
            (report, lists, catalog)
        },
        |app, (report, lists, catalog)| {
            for (id, r) in lists {
                let Some(info) = r else { continue };
                if let Some(f) = find_mut(app, &id) {
                    if let Some(info) = info {
                        f.rules = info.rules as u64;
                        if let Some(v) = info.version {
                            f.version = v;
                        }
                        if let Some(e) = info.expires {
                            f.expires = e;
                        }
                    }
                    f.updated = iso_now();
                }
            }
            if !report.failed.is_empty() {
                let first: Vec<String> = report.failed.iter().take(2).cloned().collect();
                app.notify(format!("Some filters could not be updated: {}", first.join("; ")));
            }
            if let Ok(catalog) = catalog {
                for info in &catalog {
                    if info.database == "standard" {
                        for f in app.s.filters.iter_mut().flat_map(|g| g.filters.iter_mut()) {
                            if f.db_id == Some(info.filter_id) {
                                f.version = info.version.clone();
                                f.rules = info.rules.max(0) as u64;
                                if info.updated != 0 {
                                    f.updated = iso_from_ms(info.updated * 1000);
                                }
                            }
                        }
                    }
                    if info.database == "dns" && info.filter_id == 1 {
                        app.s.dns.filter_version = info.version.clone();
                        app.s.dns.filter_rules = info.rules.max(0) as u64;
                    }
                }
                app.persist();
                app.configure();
            }
            app.notify("Filters updated");
        },
    );
}

// ---------------------------------------------------------------------------
// Add filters window
// ---------------------------------------------------------------------------

/// `openAddFilters(tab)`: the Add filters window (tab: catalog | popular | url | file).
pub fn open_add_filters(app: &mut App, tab: &str) {
    let tab = match tab {
        "catalog" | "popular" | "url" | "file" => tab,
        "custom" => "url",
        _ => "popular",
    };
    let seq = with(|s| {
        let keep = s.af.file.take();
        let busy = std::mem::take(&mut s.af.busy);
        let picking = s.af.picking;
        let seq = s.af.seq + 1;
        s.af = Af { tab: tab.into(), url_kind: 1, file_kind: 1, focus: true, busy, picking, seq, ..Default::default() };
        if tab == "file" {
            if let Some(f) = keep {
                s.af.file_name = if f.title.is_empty() { strip_txt(&f.name) } else { f.title.clone() };
                s.af.file = Some(f);
            }
        }
        seq
    });
    let open = app.modal.as_ref().is_some_and(|m| m.title == "Add filters" && matches!(m.body, ModalBody::Custom { .. }));
    if !open {
        app.custom_dialog_styled("Add filters", 720.0, crate::app::DialogStyle::ADD_FILTERS, af_draw);
    }
    if tab == "catalog" {
        spawn(app, blocker::available_filters, move |_app, r| {
            with(|s| {
                if s.af.seq == seq {
                    s.af.catalog = Some(r);
                }
            })
        });
    }
}

/// `addListFilter(...)`: create a custom list, store its rules (download or
/// file) and switch it on.
#[allow(clippy::too_many_arguments)]
fn add_list_filter(app: &mut App, name: &str, url: &str, text: String, cat: u8, home: &str, name_from_list: bool, busy_key: Option<String>) {
    let stamp = now_ms();
    let id = format!("custom-{stamp}");
    let file_id = format!("file-{stamp}");
    let name = if name.is_empty() { "Custom list".to_string() } else { name.to_string() };
    let filter = Filter {
        id: id.clone(),
        custom: true,
        name: name.clone(),
        file_id: file_id.clone(),
        url: url.to_string(),
        home: home.to_string(),
        cat,
        version: String::new(),
        updated: iso_now(),
        rules: 0,
        tags: vec!["#custom".into()],
        on: true,
        loading: true,
        ..Default::default()
    };
    let gi = app.s.filters.iter().position(|g| g.id == "custom").unwrap_or(0);
    if let Some(g) = app.s.filters.get_mut(gi) {
        g.filters.push(filter);
        g.open = true;
    }
    app.persist();
    let url = url.to_string();
    spawn(
        app,
        move || {
            let saved = if url.is_empty() { blocker::save_custom_filter(&file_id, &text) } else { blocker::download_filter(&file_id, &url) };
            saved.map(|_| blocker::custom_filter_info(&file_id).ok())
        },
        move |app, r| {
            if let Some(k) = &busy_key {
                with(|s| s.af.busy.remove(k));
            }
            match r {
                Ok(info) => {
                    let mut rules = 0;
                    let mut shown = name.clone();
                    if let Some(f) = find_mut(app, &id) {
                        f.loading = false;
                        if let Some(info) = info {
                            f.rules = info.rules as u64;
                            if let Some(v) = info.version {
                                f.version = v;
                            }
                            if let Some(e) = info.expires {
                                f.expires = e;
                            }
                            if name_from_list {
                                if let Some(t) = info.title {
                                    f.name = t;
                                }
                            }
                        }
                        f.updated = iso_now();
                        rules = f.rules;
                        shown = f.name.clone();
                    }
                    app.persist();
                    app.configure();
                    app.notify(format!("{shown}: {} rules added", fmt(rules)));
                }
                Err(e) => {
                    for g in app.s.filters.iter_mut() {
                        g.filters.retain(|f| f.id != id);
                    }
                    app.persist();
                    let e = if e.is_empty() { "could not be added".to_string() } else { e };
                    app.notify(format!("{name}: {e}"));
                }
            }
        },
    );
}

/// `addPopularList(key)`.
fn add_popular(app: &mut App, key: &str) {
    let Some(item) = POPULAR_LISTS.iter().flat_map(|g| g.items.iter()).find(|i| i.key == key) else { return };
    if list_added(app, item.url) {
        return;
    }
    with(|s| s.af.busy.insert(key.to_string()));
    add_list_filter(app, item.name, item.url, String::new(), item.cat, item.home, false, Some(key.to_string()));
}

fn valid_list_url(u: &str) -> bool {
    // /^https:\/\/[^\s/]+\.[^\s]+/i
    if u.len() < 8 || !u[..8].eq_ignore_ascii_case("https://") {
        return false;
    }
    let rest = &u[8..];
    for (i, c) in rest.char_indices() {
        if c.is_whitespace() || c == '/' {
            return false;
        }
        if c == '.' && i > 0 && rest[i + 1..].chars().next().is_some_and(|n| !n.is_whitespace()) {
            return true;
        }
    }
    false
}

/// `addUrlList()`.
fn add_url_list(app: &mut App) {
    let (url, name, cat) = with(|s| (s.af.url.trim().to_string(), s.af.url_name.trim().to_string(), s.af.url_kind.max(1)));
    if !valid_list_url(&url) {
        app.notify("Enter an https:// address of a filter list");
        return;
    }
    if list_added(app, &url) {
        app.notify("That list is already added");
        return;
    }
    app.close_modal();
    app.notify("Downloading the list…");
    let fallback = {
        let rest = url.strip_prefix("https://").unwrap_or(&url);
        let path = rest.split(['?', '#']).next().unwrap_or("");
        path.split('/').filter(|s| !s.is_empty()).next_back().unwrap_or("Custom list").to_string()
    };
    let shown = if name.is_empty() { fallback } else { name.clone() };
    add_list_filter(app, &shown, &url, String::new(), cat, "", name.is_empty(), None);
}

/// `addFileList()`.
fn add_file_list(app: &mut App) {
    let picked = with(|s| s.af.file.take().map(|f| (f, s.af.file_name.trim().to_string(), s.af.file_kind.max(1))));
    let Some((file, name, cat)) = picked else {
        app.notify("Choose a file first");
        return;
    };
    let name = if name.is_empty() { strip_txt(&file.name) } else { name };
    app.close_modal();
    add_list_filter(app, &name, "", file.text, cat, "", false, None);
}

/// `addCatalogFilters(ids)`.
fn add_catalog_filters(app: &mut App, ids: Vec<i64>) {
    let items: Vec<blocker::AvailableFilter> = with(|s| {
        s.af.catalog
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .map(|v| v.iter().filter(|i| ids.contains(&i.filter_id)).cloned().collect())
            .unwrap_or_default()
    });
    let mut downloads: Vec<(String, String, String)> = Vec::new();
    let mut added = 0;
    for item in items {
        let cid = format!("catalog-{}", item.filter_id);
        let already = app.s.filters.iter().any(|g| g.filters.iter().any(|f| f.db_id == Some(item.filter_id) || f.id == cid));
        if already {
            continue;
        }
        let gid = filter_group_for(&item.group_name);
        let gi = app.s.filters.iter().position(|g| g.id == gid).unwrap_or(0);
        let mut f = Filter {
            id: cid.clone(),
            name: item.title.clone(),
            version: if item.version.is_empty() { "1.0.0".into() } else { item.version.clone() },
            updated: if item.updated != 0 { iso_from_ms(item.updated * 1000) } else { String::new() },
            rules: item.rules.max(0) as u64,
            tags: if item.trusted { vec!["#recommended".into(), "#trusted".into()] } else { vec!["#custom".into()] },
            on: true,
            ..Default::default()
        };
        if item.has_rules {
            f.db_id = Some(item.filter_id);
        } else {
            f.custom = true;
            f.url = item.download_url.clone();
            f.file_id = cid.clone();
            if !item.download_url.is_empty() {
                downloads.push((cid.clone(), item.download_url.clone(), item.title.clone()));
            }
        }
        if let Some(g) = app.s.filters.get_mut(gi) {
            g.filters.push(f);
            g.open = true;
            added += 1;
        }
    }
    app.persist();
    app.close_modal();
    app.configure();
    if added > 0 {
        app.notify(format!("{added} filter{} added", if added == 1 { "" } else { "s" }));
    }
    if downloads.is_empty() {
        return;
    }
    spawn(
        app,
        move || downloads.into_iter().map(|(id, url, name)| { let r = blocker::download_filter(&id, &url); (id, name, r) }).collect::<Vec<_>>(),
        |app, results| {
            for (id, name, r) in results {
                match r {
                    Ok(n) => {
                        if let Some(f) = find_mut(app, &id) {
                            f.rules = n as u64;
                            f.updated = iso_now();
                        }
                    }
                    Err(e) => app.notify(format!("{name}: {}", if e.is_empty() { "download failed".to_string() } else { e })),
                }
            }
            app.persist();
            app.configure();
        },
    );
}

/// `chooseListFile()`: the Windows open dialog, read on its own thread.
fn choose_list_file(app: &App) {
    if with(|s| std::mem::replace(&mut s.af.picking, true)) {
        return;
    }
    let owner = crate::win::hwnd();
    spawn(app, move || dlg::run(owner, "Choose a filter list", LIST_FILES, "", false).map(|path| read_list(&path)), picked_file);
}

fn read_dropped(app: &App, path: std::path::PathBuf) {
    spawn(app, move || Some(read_list(&path)), picked_file);
}

fn picked_file(app: &mut App, r: Option<Result<Picked, String>>) {
    with(|s| s.af.picking = false);
    match r {
        None => {}
        Some(Err(e)) => app.notify(e),
        Some(Ok(file)) => {
            with(|s| s.af.file = Some(file));
            open_add_filters(app, "file");
        }
    }
}

const TABS: [(&str, &str); 4] = [("catalog", "AdGuard filters"), ("popular", "Popular lists"), ("url", "From a URL"), ("file", "From a file")];

/// The window body (`addFiltersBody(tab)`).
fn af_draw(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let _ = CTX.set(ctx.clone());
    let p = app.p;
    let content = ui.max_rect();
    let th = txt("Add filters", 18.0, W::Heading, p.text).spacing(-0.18).galley(&ctx).size().y;
    let top = content.top() - 32.0 - th;
    let left = content.left() - 24.0;
    let right = content.right() + 24.0;
    let h = 600f32.min(ctx.screen_rect().height() - 40.0);
    let bottom = top + h;
    let inner = Rect::from_min_max(pos2(left + 1.0, top + 54.0), pos2(right - 1.0, bottom - 1.0));
    let mut m = child(ui, inner);
    m.set_clip_rect(inner);

    let tab = with(|s| s.af.tab.clone());
    let active = TABS.iter().position(|(t, _)| *t == tab).unwrap_or(1);
    let labels: Vec<&str> = TABS.iter().map(|(_, l)| *l).collect();
    let mut go_tab = None;
    if let Some(i) = underline_tabs(&m, &p, Rect::from_min_max(pos2(inner.left(), top + 55.0), pos2(inner.right(), top + 94.0)), &labels, active, Id::new("af-tabs")) {
        go_tab = Some(TABS[i].0);
    }

    let x = left + 23.0;
    let w = right - left - 46.0;
    match tab.as_str() {
        "catalog" | "popular" => {
            // .fp-search
            let sy = top + 94.0;
            icon(&m, "search", pos2(x + 9.0, sy + 24.0), 18.0, p.text3);
            let (mut q, focus) = with(|s| (s.af.query.clone(), std::mem::replace(&mut s.af.focus, false)));
            let hint = if tab == "catalog" { "Search AdGuard filters" } else { "Search popular lists" };
            let resp = bare_input(&mut m, Rect::from_min_max(pos2(left + 55.0, sy + 14.0), pos2(right - 23.0, sy + 34.0)), &mut q, hint, Id::new(("af-search", tab.as_str())), 13.5, W::Regular, p.text, p.text3);
            if focus {
                resp.request_focus();
            }
            with(|s| s.af.query = q.clone());
            hline(&m, inner.left(), inner.right(), sy + 47.0, p.line);
            let footer_h = if tab == "catalog" { 61.0 } else { 42.0 };
            let list = Rect::from_min_max(pos2(inner.left(), sy + 48.0), pos2(inner.right(), bottom - 1.0 - footer_h));
            if tab == "catalog" {
                let any = catalog_list(app, &mut m, &p, list, &q.trim().to_lowercase());
                if af_footer(&m, &p, left, right, bottom, "Lists maintained by AdGuard, updated automatically.", Some(("Add selected", any))) {
                    let ids: Vec<i64> = with(|s| s.af.checked.iter().copied().collect());
                    if ids.is_empty() {
                        app.notify("Select at least one filter");
                    } else {
                        add_catalog_filters(app, ids);
                    }
                }
            } else {
                popular_list(app, &mut m, &p, list, &q.trim().to_lowercase());
                af_footer(&m, &p, left, right, bottom, "Third-party lists, downloaded from their authors and kept up to date by CleanNet.", None);
            }
        }
        "url" => {
            let y = top + 116.0;
            text_at(&m, pos2(x, y), txt("List address", 12.5, W::Semibold, p.text2).lh(18.0));
            let (mut url, mut name, kind, focus) = with(|s| (s.af.url.clone(), s.af.url_name.clone(), s.af.url_kind, std::mem::replace(&mut s.af.focus, false)));
            let r = text_input(&mut m, &p, Rect::from_min_size(pos2(x, top + 140.0), vec2(w, 38.0)), &mut url, "https://example.org/filters.txt", Id::new("af-url"));
            if focus {
                r.request_focus();
            }
            // .af-help: the code sample is nowrap, so the line breaks before it.
            text_at(&m, pos2(x, top + 186.0), txt("Adblock-style lists (EasyList, AdGuard, uBlock syntax), hosts files", 12.5, W::Regular, p.text3).lh(18.0));
            let cy = top + 186.0 + 18.0 + 9.0;
            let mut hx = x;
            hx += text_mid(&m, hx, cy, txt("(", 12.5, W::Regular, p.text3)).x;
            hx += text_mid(&m, hx, cy + 1.0, txt("0.0.0.0 ads.example.com", 12.0, W::Cascadia, p.text2)).x;
            text_mid(&m, hx, cy, txt(") and plain domain lists. HTTPS only.", 12.5, W::Regular, p.text3));
            let ly = top + 245.0;
            let s = text_at(&m, pos2(x, ly), txt("Name", 12.5, W::Semibold, p.text2).lh(18.0));
            text_at(&m, pos2(x + s.x + 4.0, ly), txt("(optional)", 12.5, W::Regular, p.text3).lh(18.0));
            text_at(&m, pos2(x + w - 180.0, ly), txt("Blocks", 12.5, W::Semibold, p.text2).lh(18.0));
            text_input(&mut m, &p, Rect::from_min_size(pos2(x, top + 269.0), vec2(w - 194.0, 38.0)), &mut name, "Taken from the list if empty", Id::new("af-url-name"));
            with(|s| {
                s.af.url = url;
                s.af.url_name = name;
            });
            let sel = Rect::from_min_size(pos2(x + w - 180.0, top + 269.0), vec2(180.0, 38.0));
            kind_face(&m, &p, sel, kind, Id::new("af-url-kind"));
            if af_footer(&m, &p, left, right, bottom, "Updated on the list's own schedule, at least once a day.", Some(("Add list", true))) {
                add_url_list(app);
            }
            if app.modal.is_some() {
                kind_popup(&m, &p, sel, kind, Id::new("af-url-kind"), true);
            }
        }
        _ => {
            // From a file: the drop zone.
            let (picked, kind, picking) = with(|s| (s.af.file.as_ref().map(|f| (f.name.clone(), f.rules)), s.af.file_kind, s.af.picking));
            let (hovering, dropped) = ctx.input(|i| (!i.raw.hovered_files.is_empty(), i.raw.dropped_files.first().and_then(|f| f.path.clone())));
            let drop = Rect::from_min_size(pos2(x, top + 116.0), vec2(w, 150.0));
            let did = Id::new("af-drop");
            let resp = hit(&m, drop, did);
            let hv = anim::hover(&ctx, did, resp.hovered() || hovering, 0.15);
            fill(&m, drop, R_LG, mix(p.accent_soft, p.bg, hv));
            if picked.is_some() && hv < 0.5 {
                m.painter().rect_stroke(drop.shrink(0.75), cr(R_LG), Stroke::new(1.5_f32, p.accent_line), StrokeKind::Inside);
            } else {
                dashed_rounded(&m, drop.shrink(0.25), R_LG, mix(p.accent, p.line_strong, hv), 1.5);
            }
            let cx = drop.center().x;
            icon(&m, "upload", pos2(cx, top + 165.5), 26.0, p.accent_text);
            let title = picked.as_ref().map(|(n, _)| n.clone()).unwrap_or_else(|| "Choose a .txt file".into());
            let sub = picked.as_ref().map(|(_, r)| format!("{r} rules found · choose another")).unwrap_or_else(|| "or drop it here".into());
            let tt = txt(&title, 14.0, W::Semibold, p.text);
            let tw = text_size(&m, &tt).x.min(w - 24.0);
            text_clip(&m, cx - tw / 2.0, top + 198.0, w - 24.0, tt);
            let st = txt(&sub, 12.5, W::Regular, p.text3);
            let sw = text_size(&m, &st).x;
            text_mid(&m, cx - sw / 2.0, top + 221.5, st);
            if picking {
                spinner(&m, pos2(drop.right() - 22.0, drop.top() + 22.0), 7.0, p.accent_text);
            }
            if resp.clicked() {
                choose_list_file(app);
            }
            if let Some(path) = dropped {
                read_dropped(app, path);
            }
            let ly = top + 288.0;
            text_at(&m, pos2(x, ly), txt("Name", 12.5, W::Semibold, p.text2).lh(18.0));
            text_at(&m, pos2(x + w - 180.0, ly), txt("Blocks", 12.5, W::Semibold, p.text2).lh(18.0));
            let mut name = with(|s| s.af.file_name.clone());
            text_input(&mut m, &p, Rect::from_min_size(pos2(x, top + 312.0), vec2(w - 194.0, 38.0)), &mut name, "My rules", Id::new("af-file-name"));
            with(|s| s.af.file_name = name);
            let sel = Rect::from_min_size(pos2(x + w - 180.0, top + 312.0), vec2(180.0, 38.0));
            kind_face(&m, &p, sel, kind, Id::new("af-file-kind"));
            if af_footer(&m, &p, left, right, bottom, "The file is copied into CleanNet; later edits to it are not picked up.", Some(("Add list", picked.is_some()))) {
                add_file_list(app);
            }
            if app.modal.is_some() {
                kind_popup(&m, &p, sel, kind, Id::new("af-file-kind"), false);
            }
        }
    }
    drop(m);
    ui.advance_cursor_after_rect(Rect::from_min_max(content.min, pos2(content.right(), (bottom - 18.0).max(content.top() + 1.0))));
    if let Some(t) = go_tab {
        if t != tab {
            open_add_filters(app, t);
        }
    }
}

/// `.af-footer`: hint at the left, optional primary button at the right.
fn af_footer(ui: &Ui, p: &Palette, left: f32, right: f32, bottom: f32, hint: &str, button: Option<(&str, bool)>) -> bool {
    let fh = if button.is_some() { 61.0 } else { 42.0 };
    let ft = bottom - 1.0 - fh;
    hline(ui, left + 1.0, right - 1.0, ft, p.line);
    let cy = ft + (fh + 1.0) / 2.0;
    let mut hint_w = right - left - 46.0;
    let mut clicked = false;
    if let Some((label, enabled)) = button {
        let bw = button_width(ui, label, None, 13.5).max(110.0);
        let r = Rect::from_min_size(pos2(right - 23.0 - bw, cy - 18.0), vec2(bw, 36.0));
        clicked = button_at(ui, p, r, label, None, Kind::Primary, enabled, Id::new(("af-footer-btn", label))).clicked();
        hint_w -= bw + 16.0;
    }
    text_clip(ui, left + 23.0, cy, hint_w, txt(hint, 12.0, W::Regular, p.text3));
    clicked
}

/// The `.af-select` face (opens the kind list below it).
fn kind_face(ui: &Ui, p: &Palette, rect: Rect, value: u8, id: Id) {
    let resp = hit(ui, rect, id);
    let open = with(|s| s.af.select_open);
    let f = anim::hover(ui.ctx(), id.with("focus"), open, 0.15);
    if f > 0.01 {
        ui.painter().rect_filled(rect.expand(3.0), cr(R + 3.0), fade(p.accent_soft, f));
    }
    frame(ui, rect, R, p.bg, mix(p.accent, p.line_strong, f));
    text_mid(ui, rect.left() + 12.0, rect.center().y, txt(kind_label(value), 13.5, W::Regular, p.text));
    crate::icons::paint(ui, "caret", Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), vec2(10.0, 6.0)), p.text2);
    if resp.clicked() {
        with(|s| s.af.select_open = !s.af.select_open);
    }
}

/// The open kind list, drawn last so it sits on top of the form.
fn kind_popup(ui: &Ui, p: &Palette, face: Rect, value: u8, id: Id, url: bool) {
    if !with(|s| s.af.select_open) {
        return;
    }
    let ctx = ui.ctx();
    let list = Rect::from_min_size(pos2(face.left(), face.bottom() + 4.0), vec2(face.width(), 8.0 + 3.0 * 36.0));
    crate::widgets::pop_shadow(ui, p, list, 8.0);
    frame(ui, list, 8.0, p.s3, p.line2);
    let mut picked = None;
    for (i, (v, label)) in LIST_KINDS.iter().enumerate() {
        let r = Rect::from_min_size(pos2(list.left() + 4.0, list.top() + 4.0 + i as f32 * 36.0), vec2(list.width() - 8.0, 36.0));
        let resp = hit(ui, r, id.with(("opt", i)));
        if resp.hovered() {
            fill(ui, r, 6.0, p.line_strong);
        }
        text_mid(ui, r.left() + 10.0, r.center().y, txt(label, 13.5, W::Regular, p.text));
        if *v == value {
            icon(ui, "check", pos2(r.right() - 16.0, r.center().y), 16.0, p.accent);
        }
        if resp.clicked() {
            picked = Some(*v);
        }
    }
    let pressed_outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|pos| !list.contains(pos) && !face.contains(pos)));
    with(|s| {
        if let Some(v) = picked {
            if url {
                s.af.url_kind = v;
            } else {
                s.af.file_kind = v;
            }
            s.af.select_open = false;
        } else if pressed_outside {
            s.af.select_open = false;
        }
    });
}

/// `renderFilterPickerList()`: the AdGuard catalogue with checkboxes.
/// Returns whether any filter is checked.
fn catalog_list(app: &App, ui: &mut Ui, p: &Palette, rect: Rect, q: &str) -> bool {
    let g = ST.lock().unwrap_or_else(|e| e.into_inner());
    let Some(af) = g.as_ref().map(|s| &s.af) else { return false };
    let any = !af.checked.is_empty();
    let items = match &af.catalog {
        None => {
            fe_note(ui, p, rect, "Loading filters…");
            crate::anim::frame_after(ui.ctx(), 0.1);
            return any;
        }
        Some(Err(e)) => {
            fe_note(ui, p, rect, if e.is_empty() { "Could not load the filter catalogue" } else { e });
            return any;
        }
        Some(Ok(items)) if items.is_empty() => {
            fe_note(ui, p, rect, "No filters are available.");
            return any;
        }
        Some(Ok(items)) => items.clone(),
    };
    let checked = af.checked.clone();
    drop(g);
    // Group in order of first appearance.
    let mut groups: Vec<(&str, Vec<&blocker::AvailableFilter>)> = Vec::new();
    for item in &items {
        let name = if item.group_name.is_empty() { "Other" } else { item.group_name.as_str() };
        match groups.iter_mut().find(|(n, _)| *n == name) {
            Some((_, v)) => v.push(item),
            None => groups.push((name, vec![item])),
        }
    }
    let mut toggles: Vec<i64> = Vec::new();
    let mut toasts: Vec<String> = Vec::new();
    let mut c = child(ui, rect);
    egui::ScrollArea::vertical().id_salt("af-catalog").auto_shrink([false, false]).show_viewport(&mut c, |ui, vpr| {
        let o = ui.max_rect().min;
        let w = rect.width();
        let mut y = 0.0;
        let mut headers: Vec<(f32, &str)> = Vec::new();
        for (name, list) in &groups {
            headers.push((y, name));
            y += 32.0;
            for item in list {
                if !q.is_empty() && !format!("{} {}", item.title, item.description).to_lowercase().contains(q) {
                    continue;
                }
                let r = Rect::from_min_size(pos2(o.x, o.y + y), vec2(w, 46.0));
                y += 46.0;
                if r.bottom() < o.y + vpr.min.y || r.top() > o.y + vpr.max.y {
                    continue;
                }
                let id = Id::new(("af-cat", item.filter_id));
                let resp = ui.interact(r, id, Sense::click());
                let hv = anim::hover(ui.ctx(), id, resp.hovered(), 0.15);
                fill(ui, r, 0.0, fade(p.s2, hv));
                hline(ui, r.left(), r.right(), r.bottom() - 1.0, p.line);
                let cy = r.top() + 22.5;
                let on = checked.contains(&item.filter_id);
                native_check(ui, p, Rect::from_min_size(pos2(r.left() + 26.0, cy - 9.0), vec2(18.0, 18.0)), on);
                // Right side: Homepage, ?, ★.
                let home_t = txt("Homepage", 12.5, W::Regular, p.accent_text);
                let hw = text_size(ui, &home_t).x;
                let hx = r.right() - 22.0 - hw;
                let home_r = Rect::from_min_size(pos2(hx, cy - 9.0), vec2(hw, 18.0));
                let home = hit(ui, home_r, id.with("home"));
                text_mid(ui, hx, cy, home_t);
                hline(ui, hx, hx + hw, cy + 7.5, p.accent_text);
                let info_c = pos2(hx - 10.0 - 8.5, cy);
                ui.painter().circle_stroke(info_c, 8.0, Stroke::new(1.0_f32, p.text3));
                let qt = txt("?", 11.0, W::Regular, p.text2);
                let qs = text_size(ui, &qt);
                text_mid(ui, info_c.x - qs.x / 2.0, cy, qt);
                let info = ui.interact(Rect::from_center_size(info_c, vec2(17.0, 17.0)), id.with("info"), Sense::hover());
                if !item.description.is_empty() {
                    info.on_hover_text(item.description.as_str());
                }
                let mut title_right = info_c.x - 8.5 - 10.0;
                if item.trusted {
                    let st = txt("★", 14.0, W::Regular, p.warn);
                    let sw = text_size(ui, &st).x;
                    text_mid(ui, title_right - sw, cy, st);
                    title_right -= sw + 10.0;
                }
                let tx = r.left() + 57.0;
                text_clip(ui, tx, cy, title_right - tx, txt(&item.title, 13.5, W::Regular, p.text));
                if home.clicked() {
                    toasts.push(format!("Filter homepage: {}", item.title));
                } else if resp.clicked() {
                    toggles.push(item.filter_id);
                }
            }
        }
        // Group headers stick to the top while their rows scroll under them.
        let current = headers.iter().rposition(|(hy, _)| *hy <= vpr.min.y);
        for (i, (hy, name)) in headers.iter().enumerate() {
            let yy = if Some(i) == current { vpr.min.y.max(*hy) } else { *hy };
            let r = Rect::from_min_size(pos2(o.x, o.y + yy), vec2(w, 32.0));
            if r.bottom() < o.y + vpr.min.y || r.top() > o.y + vpr.max.y {
                continue;
            }
            fill(ui, r, 0.0, p.s2);
            hline(ui, r.left(), r.right(), r.bottom() - 1.0, p.line);
            text_mid(ui, r.left() + 22.0, r.center().y - 0.5, txt(name, 12.0, W::Semibold, p.text2));
        }
        // Re-draw the stuck header last so it covers the rows.
        if let Some(i) = current {
            let (hy, name) = headers[i];
            let yy = vpr.min.y.max(hy);
            let next = headers.get(i + 1).map(|(n, _)| *n).unwrap_or(f32::MAX);
            if next > yy {
                let r = Rect::from_min_size(pos2(o.x, o.y + yy), vec2(w, 32.0));
                fill(ui, r, 0.0, p.s2);
                hline(ui, r.left(), r.right(), r.bottom() - 1.0, p.line);
                text_mid(ui, r.left() + 22.0, r.center().y - 0.5, txt(name, 12.0, W::Semibold, p.text2));
            }
        }
        ui.advance_cursor_after_rect(Rect::from_min_size(o, vec2(w, y.max(1.0))));
    });
    for t in toasts {
        app.notify(t);
    }
    if !toggles.is_empty() {
        with(|s| {
            for id in toggles {
                if !s.af.checked.remove(&id) {
                    s.af.checked.insert(id);
                }
            }
        });
    }
    with(|s| !s.af.checked.is_empty())
}

/// The Popular lists tab.
fn popular_list(app: &mut App, ui: &mut Ui, p: &Palette, rect: Rect, q: &str) {
    let ctx = ui.ctx().clone();
    let busy = with(|s| s.af.busy.clone());
    let w = rect.width();
    let text_w = w - 44.0 - 18.0 - 76.0;
    let mut add: Option<&'static str> = None;
    let mut open: Option<&'static str> = None;
    let mut c = child(ui, rect);
    egui::ScrollArea::vertical().id_salt("af-popular").auto_shrink([false, false]).show_viewport(&mut c, |ui, vpr| {
        let o = ui.max_rect().min;
        let mut y = 0.0;
        let mut sections: Vec<(f32, f32, &str)> = Vec::new();
        for g in POPULAR_LISTS {
            let shown: Vec<&Pop> = g
                .items
                .iter()
                .filter(|i| q.is_empty() || format!("{} {} {} {}", i.name, i.by, i.desc, g.group).to_lowercase().contains(q))
                .collect();
            if shown.is_empty() {
                continue;
            }
            let sec_top = y;
            y += 32.0;
            if let Some(note) = g.note {
                let ng = txt(note, 14.0, W::Regular, p.text2).wrap(w - 44.0).lh(20.0).galley(&ctx);
                let nh = 10.0 + ng.size().y.max(20.0) + 10.0 + 1.0;
                ui.painter().galley(pos2(o.x + 22.0, o.y + y + 10.0), ng, p.text2);
                hline(ui, o.x, o.x + w, o.y + y + nh - 1.0, p.line);
                y += nh;
            }
            for item in shown {
                let desc_g = txt(item.desc, 12.5, W::Regular, p.text2).wrap(text_w).lh(18.0).galley(&ctx);
                let rh = 12.0 + 20.0 + 2.0 + desc_g.size().y.max(18.0) + 6.0 + 17.0 + 12.0 + 1.0;
                let r = Rect::from_min_size(pos2(o.x, o.y + y), vec2(w, rh));
                y += rh;
                if r.bottom() < o.y + vpr.min.y || r.top() > o.y + vpr.max.y {
                    continue;
                }
                let id = Id::new(("af-pop", item.key));
                let resp = ui.interact(r, id, Sense::hover());
                let hv = anim::hover(&ctx, id, resp.hovered(), 0.15);
                fill(ui, r, 0.0, fade(alpha(p.s2, 0.6), hv));
                hline(ui, r.left(), r.right(), r.bottom() - 1.0, p.line);
                let tx = r.left() + 22.0;
                let mut ty = r.top() + 12.0;
                let ns = text_mid(ui, tx, ty + 10.0, txt(item.name, 14.0, W::Semibold, p.text));
                if item.strict {
                    let ct = txt("Strict", 11.0, W::Semibold, p.warn);
                    let cw = text_size(ui, &ct).x + 14.0;
                    let chip = Rect::from_min_size(pos2(tx + ns.x + 6.0 + 4.0, ty + 10.0 - 8.5), vec2(cw, 17.0));
                    fill(ui, chip, 8.5, alpha(p.warn, 0.14));
                    crate::widgets::label_center(ui, chip, ct);
                }
                ty += 20.0 + 2.0;
                let dh = desc_g.size().y.max(18.0);
                ui.painter().galley(pos2(tx, ty), desc_g, p.text2);
                ty += dh + 6.0;
                // .af-meta: by, rules, kind, Homepage (14 px apart).
                let kind = kind_label(item.cat).to_lowercase();
                let mut mx = tx;
                for part in [item.by.to_string(), format!("≈{} rules", item.rules), format!("Counts as {kind}")] {
                    let s = text_mid(ui, mx, ty + 8.5, txt(&part, 11.5, W::Regular, p.text3));
                    mx += s.x + 14.0;
                }
                let lt = txt("Homepage", 11.5, W::Regular, p.text2);
                let lw = text_size(ui, &lt).x;
                let lr = Rect::from_min_size(pos2(mx, ty), vec2(lw, 17.0));
                let link = hit(ui, lr, id.with("home"));
                let lc = if link.hovered() { p.text } else { p.text2 };
                text_mid(ui, mx, ty + 8.5, txt("Homepage", 11.5, W::Regular, lc));
                hline(ui, mx, mx + lw, ty + 8.5 + 7.0, p.line_strong);
                if link.clicked() {
                    open = Some(item.home);
                }
                // The Add / Adding / Added button.
                let b = Rect::from_min_size(pos2(r.right() - 22.0 - 76.0, r.center().y - 16.5), vec2(76.0, 32.0));
                let bid = id.with("add");
                if busy.contains(item.key) {
                    fill(ui, b, R, p.s3);
                    let lt = txt("Adding", 13.0, W::Semibold, p.text3);
                    let lw = text_size(ui, &lt).x;
                    let x0 = b.center().x - (lw + 18.0) / 2.0;
                    spinner(ui, pos2(x0 + 6.0, b.center().y), 5.5, p.text3);
                    text_mid(ui, x0 + 18.0, b.center().y, lt);
                } else if list_added(app, item.url) {
                    frame(ui, b, R, Color32::TRANSPARENT, p.accent_line);
                    let lt = txt("Added", 13.0, W::Regular, p.accent_text);
                    let lw = text_size(ui, &lt).x;
                    let x0 = b.center().x - (lw + 21.0) / 2.0;
                    let k = tween(&ctx, bid.with("added"), 1.0, 0.4, ease_out);
                    icon(ui, "check", pos2(x0 + 7.5, b.center().y), 15.0, fade(p.accent_text, k));
                    text_mid(ui, x0 + 21.0, b.center().y, lt);
                } else if button_at(ui, p, b, "Add", None, Kind::Primary, true, bid).clicked() {
                    add = Some(item.key);
                }
            }
            sections.push((sec_top, y, g.group));
        }
        // Sticky section headers (`position: sticky` inside each section).
        for (top, bottom, name) in sections {
            let yy = vpr.min.y.max(top).min(bottom - 32.0);
            let r = Rect::from_min_size(pos2(o.x, o.y + yy), vec2(w, 32.0));
            if r.bottom() < o.y + vpr.min.y || r.top() > o.y + vpr.max.y {
                continue;
            }
            fill(ui, r, 0.0, p.s2);
            hline(ui, r.left(), r.right(), r.bottom() - 1.0, p.line);
            text_mid(ui, r.left() + 22.0, r.center().y - 0.5, txt(name, 12.0, W::Semibold, p.text2));
        }
        ui.advance_cursor_after_rect(Rect::from_min_size(o, vec2(w, y.max(1.0))));
    });
    if let Some(url) = open {
        open_url(app, url);
    }
    if let Some(key) = add {
        add_popular(app, key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_round_trip_and_format() {
        assert_eq!(iso_from_ms(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(parse_iso("2026-12-08T05:08:11Z"), Some(days_from_civil(2026, 12, 8) * 86_400 + 5 * 3600 + 8 * 60 + 11));
        assert_eq!(parse_iso("2026-12-08T05:08:11.250Z"), parse_iso("2026-12-08T05:08:11Z"));
        assert_eq!(parse_iso("2026-12-08T10:38:11+05:30"), parse_iso("2026-12-08T05:08:11Z"));
        assert_eq!(parse_iso(""), None);
        assert_eq!(format_updated(""), "");
        let ms = 1_765_170_491_000;
        assert_eq!(parse_iso(&iso_from_ms(ms)), Some(ms / 1000));
    }

    #[test]
    fn url_check_matches_the_web_regex() {
        assert!(valid_list_url("https://easylist.to/easylist/easylist.txt"));
        assert!(valid_list_url("HTTPS://big.oisd.nl/"));
        assert!(!valid_list_url("http://easylist.to/x.txt"));
        assert!(!valid_list_url("https://localhost/list.txt"));
        assert!(!valid_list_url("https://.x"));
    }

    #[test]
    fn helpers() {
        assert_eq!(commas(1234567), "1,234,567");
        assert_eq!(commas(12), "12");
        assert_eq!(strip_txt("My list.TXT"), "My list");
        assert_eq!(filter_group_for("Ad Blocking"), "adblocking");
        assert_eq!(filter_group_for("Language-specific"), "language");
        assert_eq!(filter_group_for("Other"), "custom");
    }
}
