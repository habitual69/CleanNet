//! DNS protection and Parental control: `renderDns`, `renderDnsServer`,
//! `renderDnsServerDetail`, `renderDnsRules`, `renderDnsEditor`,
//! `renderParental`, `renderParentalList`, `renderParentalUsers`, their
//! action handlers in ui/app.js, and the password helpers of ui/parental.js.

use crate::anim::{self, ease_out, tween};
use crate::app::{run, App, MenuItem};
use crate::theme::{font, mix, txt, Palette, W};
use crate::widgets::{button_at, button_sized, button_width, chevron, fill, frame, hit, hline, icon, link_at, switch_at, text_at, text_clip, text_input_ex, text_mid, text_size, vline, Kind, Page};
use eframe::egui::{self, pos2, vec2, Color32, Id, Key, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui};
use std::cell::RefCell;
use std::rc::Rc;

mod controls;
pub use controls::{categories as parental_categories, recreation as parental_recreation, services as parental_services};

// ---------------------------------------------------------------------------
// Unsaved UI state (`state.dnsServerDetail`, `state.parentalListQuery`, ...).
// Everything here lives on the UI thread only.
// ---------------------------------------------------------------------------

#[derive(Clone, Default)]
struct RuleView {
    loading: bool,
    lines: Vec<String>,
    next: usize,
    total: usize,
    error: String,
}

#[derive(Default)]
struct St {
    /// `state.dnsServerDetail`
    detail: String,
    /// `state.parentalListQuery`
    list_query: String,
    /// `state.dnsRuleQuery` (shared by DNS user rules and the DNS editor)
    rule_query: String,
    /// `state.dnsFilterQuery`
    filter_query: String,
    /// `state.parentalBannerClosed`
    banner_closed: bool,
    /// `state.dnsEditorAdding`
    adding: bool,
    /// `state.dnsSelected === "dns"`
    selected_dns: bool,
    /// The inline rule input of the DNS editor.
    inline: String,
    /// `state.ruleView` for the DNS filter.
    view: Option<RuleView>,
    seq: u64,
    /// `queueRuleReload`: when the debounced reload is due.
    reload_at: Option<f64>,
    /// Screen start time the editor last reset for (go() into the editor).
    editor_start: Option<f64>,
    /// A dialog or menu was open last frame (Esc closed it, not the inline row).
    overlay_last: bool,
    /// `pendingParentalAction`
    pending: Option<Rc<dyn Fn(&mut App)>>,
    // Dialog drafts.
    pw: String,
    site: String,
    site_block: bool,
    cs_name: String,
    cs_addr: String,
    new_rule: String,
    /// Focus the first field of the dialog that just opened.
    focus: bool,
    /// Move focus to the custom server address field.
    focus_addr: bool,
    /// `state.dnsUpstream` (dns::describe()).
    upstream: Option<serde_json::Value>,
    upstream_at: f64,
    upstream_busy: bool,
}

thread_local! {
    static ST: RefCell<St> = RefCell::new(St::default());
}

fn st<R>(f: impl FnOnce(&mut St) -> R) -> R {
    ST.with(|s| f(&mut s.borrow_mut()))
}

// ---------------------------------------------------------------------------
// Data
// ---------------------------------------------------------------------------

/// `dnsServerInfo`: (description, features, default protocol).
const KNOWN_SERVERS: &[(&str, &str, &[&str], &str)] = &[
    ("System DNS", "DNS server configured in your device's operating system", &["No logs"], "Regular"),
    ("AdGuard DNS", "Public AdGuard DNS service that blocks ads and trackers", &["Ad blocking", "Secure", "No logs", "Encryption"], "DNS-over-HTTPS"),
    (
        "AdGuard DNS Family Protection",
        "Public AdGuard DNS service that also blocks adult content and enables Safe Search and Safe Mode",
        &["Ad blocking", "Secure", "No logs", "Encryption", "Adult content blocking", "Safe search"],
        "DNS-over-HTTPS",
    ),
    ("AdGuard DNS Non-filtering", "Public AdGuard DNS service with a secure connection that doesn't filter anything", &["No logs", "Encryption"], "DNS-over-HTTPS"),
    ("Google DNS", "DNS service offered by Google", &["Encryption"], "DNS-over-HTTPS"),
    ("Cloudflare DNS", "Public DNS service offered by Cloudflare", &["No logs", "Encryption"], "DNS-over-HTTPS"),
    ("Cloudflare for Families – Malware Blocking", "Public DNS service that blocks malware, offered by Cloudflare", &["Secure", "No logs", "Encryption"], "DNS-over-HTTPS"),
    (
        "Cloudflare for Families – Malware and Adult Content",
        "Public DNS service that blocks both malware and adult content, offered by Cloudflare",
        &["Secure", "No logs", "Encryption", "Adult content blocking"],
        "DNS-over-HTTPS",
    ),
    ("OpenDNS", "Public DNS service that blocks malware and phishing, offered by Cisco", &["Secure", "No logs"], "DNS-over-HTTPS"),
    ("OpenDNS with Family Shield", "Public DNS service that blocks adult content, offered by Cisco", &["Secure", "Adult content blocking"], "DNS-over-HTTPS"),
    ("Quad9", "Public DNS service that blocks malicious domains", &["Secure", "No logs", "Encryption"], "DNS-over-HTTPS"),
];

const PROTOCOLS: [&str; 5] = ["DNS-over-HTTPS", "Regular", "DNSCrypt", "DNS-over-TLS", "DNS-over-QUIC"];

fn feature_desc(f: &str) -> &'static str {
    match f {
        "Ad blocking" => "Blocks ads and tracking servers",
        "Secure" => "Blocks known phishing and other dangerous domains",
        "No logs" => "Does not store your DNS queries logs",
        "Encryption" => "Does not let third-parties spy on your browsing activity",
        "Adult content blocking" => "Blocks websites with adult content",
        "Safe search" => "Enforces safe search for popular search engines and YouTube",
        _ => "",
    }
}

fn feature_icon(f: &str) -> &'static str {
    match f {
        "Ad blocking" => "adblock",
        "Secure" => "globe",
        "No logs" => "eyeoff",
        "Encryption" => "shield",
        "Adult content blocking" => "parental",
        "Safe search" => "search",
        _ => "shield",
    }
}

fn protocol_or_default(app: &App) -> String {
    if app.s.dns.protocol.is_empty() {
        "DNS-over-HTTPS".into()
    } else {
        app.s.dns.protocol.clone()
    }
}

fn server_info(app: &App, name: &str) -> (String, Vec<&'static str>, String) {
    if let Some(c) = app.s.dns.custom_servers.iter().find(|c| c.name == name) {
        return (c.address.clone(), vec!["Encryption"], protocol_or_default(app));
    }
    match KNOWN_SERVERS.iter().find(|k| k.0 == name) {
        Some(k) => (k.1.to_string(), k.2.to_vec(), k.3.to_string()),
        None => ("DNS service".into(), vec!["Encryption"], protocol_or_default(app)),
    }
}

// ---------------------------------------------------------------------------
// Parental control password (ui/parental.js)
// ---------------------------------------------------------------------------

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn random_hex(size: usize) -> String {
    use ring::rand::SecureRandom;
    let mut bytes = vec![0u8; size];
    if ring::rand::SystemRandom::new().fill(&mut bytes).is_err() {
        // Same idea as the JS fallback when getRandomValues is missing.
        let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0x9e37_79b9);
        for b in bytes.iter_mut() {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            *b = seed as u8;
        }
    }
    hex(&bytes)
}

/// `passwordDigest`: SHA-256 of the UTF-8 text, lower-case hex (Web Crypto).
fn password_digest(text: &str) -> String {
    hex(ring::digest::digest(&ring::digest::SHA256, text.as_bytes()).as_ref())
}

/// `fallbackDigest`: the weak 64-bit hash parental.js used when Web Crypto
/// was unavailable. Only used to verify passwords saved that way.
fn fallback_digest(text: &str) -> String {
    let mut h1: u32 = 0x811c_9dc5;
    let mut h2: u32 = 0x0100_0193;
    for (i, c) in text.encode_utf16().enumerate() {
        let c = c as u32;
        h1 ^= c;
        h1 = h1.wrapping_mul(0x0100_0193);
        h2 ^= c.wrapping_add(i as u32) & 0xff;
        h2 = h2.wrapping_mul(0x85eb_ca6b);
    }
    format!("{h1:08x}{h2:08x}")
}

/// `hashParentalPassword`: (salt, hash).
fn hash_password(password: &str) -> (String, String) {
    let salt = random_hex(16);
    let hash = password_digest(&format!("{salt}:{password}"));
    (salt, hash)
}

/// `verifyParentalPassword`.
fn verify_password(app: &App, password: &str) -> bool {
    let p = &app.s.parental;
    if p.password_hash.is_empty() || p.password_salt.is_empty() {
        return false;
    }
    let text = format!("{}:{}", p.password_salt, password);
    if password_digest(&text) == p.password_hash {
        return true;
    }
    p.password_hash.len() == 16 && fallback_digest(&text) == p.password_hash
}

/// `parentalLocked`.
fn parental_locked(app: &App) -> bool {
    app.s.parental.password_protected && !app.s.parental.password_hash.is_empty()
}

/// `migrateLegacyParentalPassword`: a plaintext `password` from old builds
/// becomes a salted hash.
pub(crate) fn migrate_legacy_password(app: &mut App) {
    let legacy = app.s.parental.extra.get("password").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if legacy.is_empty() {
        return;
    }
    app.s.parental.extra.remove("password");
    let (salt, hash) = hash_password(&legacy);
    app.s.parental.password_salt = salt;
    app.s.parental.password_hash = hash;
    app.s.parental.password_protected = true;
    app.persist();
}

/// `withParentalPassword`.
fn with_password(app: &mut App, action: impl Fn(&mut App) + 'static) {
    if !parental_locked(app) {
        action(app);
        return;
    }
    ask_password(app, "Parental control password", Rc::new(action));
}

/// `askParentalPassword`.
pub(crate) fn ask_password(app: &mut App, title: &str, action: Rc<dyn Fn(&mut App)>) {
    st(|s| {
        s.pending = Some(action);
        s.pw.clear();
        s.focus = true;
    });
    app.custom_dialog(title, 440.0, draw_ask_password);
}

/// `verifyParentalPasswordAction`.
fn verify_action(app: &mut App) {
    let value = st(|s| s.pw.clone());
    if verify_password(app, &value) {
        let action = st(|s| {
            s.pw.clear();
            s.pending.take()
        });
        app.close_modal();
        if let Some(f) = action {
            f(app);
        }
    } else {
        app.notify("Incorrect password");
    }
}

/// `openParentalPasswordModal`.
pub(crate) fn open_password_modal(app: &mut App) {
    st(|s| {
        s.pw.clear();
        s.focus = true;
    });
    let title = if app.s.parental.password_hash.is_empty() { "Set password" } else { "Change password" };
    app.custom_dialog(title, 440.0, draw_set_password);
}

/// `setParentalPassword`.
fn set_password(app: &mut App, value: &str) {
    let (salt, hash) = hash_password(value);
    app.s.parental.password_salt = salt;
    app.s.parental.password_hash = hash;
    app.s.parental.password_protected = true;
    app.s.parental.extra.remove("password");
    st(|s| s.pw.clear());
    app.persist();
    app.close_modal();
    app.notify("Parental control password saved");
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

fn parental_flag<'a>(p: &'a mut crate::state::Parental, key: &str) -> Option<&'a mut bool> {
    Some(match key {
        "blockAdult" => &mut p.block_adult,
        "familyDns" => &mut p.family_dns,
        "youtubeRestricted" => &mut p.youtube_restricted,
        "blockBypass" => &mut p.block_bypass,
        "blockGambling" => &mut p.block_gambling,
        "safeSearch" => &mut p.safe_search,
        "blockExe" => &mut p.block_exe,
        "passwordProtected" => &mut p.password_protected,
        "allowlistEnabled" => &mut p.allowlist_enabled,
        "blocklistEnabled" => &mut p.blocklist_enabled,
        _ => return None,
    })
}

/// `case "toggle-parental"`.
fn toggle_parental(app: &mut App, key: &'static str) {
    if key == "passwordProtected" {
        if app.s.parental.password_protected {
            with_password(app, |app| {
                app.s.parental.password_protected = false;
                app.s.parental.password_salt.clear();
                app.s.parental.password_hash.clear();
                app.persist();
                app.notify("Parental control password removed");
            });
        } else {
            open_password_modal(app);
        }
        return;
    }
    with_password(app, move |app| {
        let Some(flag) = parental_flag(&mut app.s.parental, key) else { return };
        *flag = !*flag;
        let on = *flag;
        if on && ["blockAdult", "familyDns", "blockGambling", "safeSearch", "blockExe", "youtubeRestricted", "blockBypass"].contains(&key) {
            app.s.set_module("parental", true);
        }
        app.persist();
        app.configure();
    });
}

/// `toggleModule(id)`: the page-head switch (Parental control asks for the
/// password first when one is set).
pub(crate) fn toggle_module(app: &mut App, id: &'static str) {
    if id == "parental" && parental_locked(app) {
        with_password(app, move |app| app.toggle_module(id));
    } else {
        app.toggle_module(id);
    }
}

/// `pushDnsServer()` with the upstream description kept for the DNS page.
fn push_dns(app: &mut App, toast_note: bool) {
    if app.shot_mode() {
        return;
    }
    let s = &app.s;
    let name = if s.module_on("dns") && !s.dns.server.is_empty() { s.dns.server.clone() } else { "System DNS".to_string() };
    let address = s.dns.custom_servers.iter().find(|c| c.name == name).map(|c| c.address.clone()).unwrap_or_default();
    let protocol = protocol_or_default(app);
    let bootstrap: Vec<String> = s.advanced.bootstrap.split([' ', ',', '\n', '\t', '\r']).filter(|x| !x.is_empty()).map(String::from).collect();
    app.backend.call(
        move || -> Result<serde_json::Value, String> {
            cleannet::dns::configure(&name, &protocol, &address, &bootstrap)?;
            Ok(cleannet::dns::describe())
        },
        move |app, r| match r {
            Ok(info) => {
                app.dns_error = None;
                let note = info.get("note").and_then(|n| n.as_str()).unwrap_or("").to_string();
                st(|s| {
                    s.upstream = Some(info);
                    s.upstream_at = app.time;
                });
                if toast_note && !note.is_empty() {
                    app.notify(note);
                }
            }
            Err(e) => {
                app.notify(format!("DNS server not applied: {e}"));
                app.dns_error = Some(e);
            }
        },
    );
}

/// `addDnsRule`.
fn add_dns_rule(app: &mut App, text: &str) {
    let rule = text.trim();
    if rule.is_empty() {
        app.notify("Enter a DNS rule first");
        return;
    }
    app.s.dns_rules.push(rule.to_string());
    app.close_modal();
    st(|s| {
        s.adding = false;
        s.inline.clear();
        s.new_rule.clear();
    });
    app.persist();
    app.configure();
    app.notify("DNS rule added");
}

/// `case "create-dns-rule"`.
pub(crate) fn create_dns_rule(app: &mut App) {
    if app.screen == "protection/dns/editor" {
        st(|s| {
            s.selected_dns = false;
            s.adding = true;
            s.focus = true;
        });
    } else {
        st(|s| {
            s.new_rule.clear();
            s.focus = true;
        });
        app.custom_dialog("Create DNS rule", 440.0, draw_create_rule);
    }
}

fn delete_dns_rule(app: &mut App, i: usize) {
    if i < app.s.dns_rules.len() {
        app.s.dns_rules.remove(i);
        app.persist();
        app.configure();
    }
}

/// `case "import-dns-rules"`: pick a text file and add its lines.
fn import_dns_rules(app: &mut App, ctx: &egui::Context) {
    if app.shot_mode() {
        return;
    }
    let owner = crate::win::hwnd();
    app.backend.spawn(
        ctx,
        move || pick_text_file(owner).map(|path| std::fs::read(&path).map(|b| String::from_utf8_lossy(&b).into_owned())),
        |app, r| {
            let Some(Ok(text)) = r else { return };
            let lines: Vec<String> = text.split('\n').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            if lines.is_empty() {
                app.notify("No rules found in that file");
                return;
            }
            let n = lines.len();
            app.s.dns_rules.extend(lines);
            app.persist();
            app.configure();
            app.notify(format!("{n} DNS rule{} imported", if n == 1 { "" } else { "s" }));
        },
    );
}

/// `loadRules("dns", append)`: one page of the DNS filter.
fn load_rules(app: &App, ctx: &egui::Context, append: bool) {
    let (seq, offset, query) = st(|s| {
        s.seq += 1;
        s.reload_at = None;
        let prev = s.view.clone().unwrap_or_default();
        let offset = if append { prev.next } else { 0 };
        s.view = Some(RuleView {
            loading: true,
            lines: if append { prev.lines } else { Vec::new() },
            next: offset,
            total: prev.total,
            error: String::new(),
        });
        (s.seq, offset, s.rule_query.clone())
    });
    if app.shot_mode() {
        // The preview has no engine: `invoke` resolves to null.
        st(|s| {
            if let Some(v) = s.view.as_mut() {
                v.loading = false;
                v.error = "Rule preview is available in the app.".into();
            }
        });
        return;
    }
    app.backend.spawn(
        ctx,
        move || cleannet::blocker::filter_rules("dns", offset, 400, Some(query)),
        move |_app, r| {
            st(|s| {
                if s.seq != seq {
                    return;
                }
                let prev = s.view.take().unwrap_or_default();
                s.view = Some(match r {
                    Ok(page) => RuleView {
                        loading: false,
                        lines: if append {
                            let mut l = prev.lines;
                            l.extend(page.lines);
                            l
                        } else {
                            page.lines
                        },
                        next: page.next,
                        total: page.total,
                        error: String::new(),
                    },
                    Err(e) => RuleView {
                        loading: false,
                        error: if e.is_empty() { "Could not load rules".into() } else { e },
                        ..prev
                    },
                });
            });
        },
    );
}

/// `normalizeWebsite`: the host of a typed address, without `www.`.
fn normalize_website(text: &str) -> String {
    let mut s = text.trim().to_lowercase();
    if s.is_empty() {
        return String::new();
    }
    // Strip a scheme such as http://.
    if let Some(i) = s.find("://") {
        if i > 0 && s[..i].chars().all(|c| c.is_ascii_lowercase()) {
            s = s[i + 3..].to_string();
        }
    }
    let authority = s.split(['/', '?', '#', '\\']).next().unwrap_or("").to_string();
    let host_port = authority.rsplit('@').next().unwrap_or("").to_string();
    let host = if host_port.starts_with('[') {
        host_port.split(']').next().map(|h| format!("{h}]")).unwrap_or_default()
    } else {
        host_port.split(':').next().unwrap_or("").to_string()
    };
    host.strip_prefix("www.").map(str::to_string).unwrap_or(host)
}

// ---------------------------------------------------------------------------
// Painting helpers
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Ctl {
    None,
    Switch(bool),
    Chevron,
    Caret,
}

struct Row<'a> {
    title: &'a str,
    desc: Option<&'a str>,
    follow: Option<&'a str>,
    note: Option<&'a str>,
    ctl: Ctl,
    clickable: bool,
}

impl<'a> Row<'a> {
    fn new(title: &'a str) -> Self {
        Row { title, desc: None, follow: None, note: None, ctl: Ctl::None, clickable: false }
    }
    fn desc(mut self, d: &'a str) -> Self {
        self.desc = Some(d);
        self
    }
    fn ctl(mut self, c: Ctl) -> Self {
        self.ctl = c;
        self
    }
    fn clickable(mut self) -> Self {
        self.clickable = true;
        self
    }
}

struct RowHit {
    row: bool,
    ctl: bool,
    rect: Rect,
}

/// `.adv-row` / `.net-row`: title, description, an `.adv-follow` line and a
/// `.net-control` cell (left border) holding a switch, chevron or caret.
fn row(page: &mut Page, spec: Row) -> RowHit {
    let p = page.p;
    let id = page.next_id("dp-row");
    let has_ctl = spec.ctl != Ctl::None;
    let ctl_w = if has_ctl { 66.0 + 16.0 } else { 0.0 };
    let text_w = (page.w - 2.0 - 32.0 - ctl_w - 28.0).max(80.0);
    let ctx = page.ui.ctx().clone();
    let title_g = txt(spec.title, 14.0, W::Semibold, p.text).wrap(text_w).lh(20.0).galley(&ctx);
    let desc_g = spec.desc.filter(|d| !d.is_empty()).map(|d| txt(d, 12.5, W::Regular, p.text2).wrap(text_w.min(431.3)).lh(18.0).galley(&ctx));
    let follow_g = spec.follow.filter(|d| !d.is_empty()).map(|d| txt(d, 12.0, W::Regular, p.text2).wrap(text_w).lh(17.0).galley(&ctx));
    let note_g = spec.note.filter(|d| !d.is_empty()).map(|d| txt(d, 12.5, W::Regular, p.text2).wrap(text_w.min(431.3)).lh(18.0).galley(&ctx));
    let mut text_h = title_g.size().y.max(20.0);
    if let Some(g) = &desc_g {
        text_h += 2.0 + g.size().y;
    }
    if let Some(g) = &follow_g {
        text_h += 6.0 + g.size().y;
    }
    if let Some(g) = &note_g {
        text_h += 2.0 + g.size().y;
    }
    let h = (text_h + 26.0).max(60.0);
    let rect = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, h));
    let resp = if spec.clickable { hit(page.ui, rect, id) } else { page.ui.interact(rect, id, Sense::hover()) };
    let hov = anim::hover(&ctx, id, resp.hovered(), 0.15);
    let bg_k = if spec.clickable { hov } else { 0.0 };
    frame(page.ui, rect, 8.0, mix(p.s2, p.s1, bg_k), mix(p.line2, p.line, hov));
    let x = rect.left() + 17.0;
    let mut ty = rect.center().y - text_h / 2.0;
    let th = title_g.size().y.max(20.0);
    page.ui.painter().galley(pos2(x, ty), title_g, p.text);
    ty += th;
    for (g, gap) in [(desc_g, 2.0), (follow_g, 6.0), (note_g, 2.0)] {
        if let Some(g) = g {
            ty += gap;
            let gh = g.size().y;
            page.ui.painter().galley(pos2(x, ty), g, p.text2);
            ty += gh;
        }
    }
    let right = rect.right() - 17.0;
    let cy = rect.center().y;
    let mut ctl_resp = None;
    if has_ctl {
        vline(page.ui, right - 66.0, rect.top() + 13.0, rect.bottom() - 13.0, p.line2);
    }
    match spec.ctl {
        Ctl::None => {}
        Ctl::Switch(on) => ctl_resp = Some(switch_at(page.ui, &p, pos2(right - 38.0, cy - 11.0), on, id.with("sw"))),
        Ctl::Chevron => chevron(page.ui, pos2(right - 3.5, cy), p.text3, hov),
        Ctl::Caret => crate::icons::paint(page.ui, "caret", Rect::from_center_size(pos2(right - 7.0, cy), vec2(14.0, 10.0)), p.accent_text),
    }
    page.y += h + page.row_gap;
    let ctl_hover = ctl_resp.as_ref().is_some_and(|c| c.hovered());
    RowHit { row: resp.clicked() && !ctl_hover, ctl: ctl_resp.is_some_and(|c| c.clicked()), rect }
}

/// `.inline-link`: accent text, always underlined.
fn inline_link(ui: &Ui, p: &Palette, pos: Pos2, label: &str, size: f32, id: Id) -> bool {
    let t = txt(label, size, W::Regular, p.accent_text);
    let s = text_size(ui, &t);
    let r = Rect::from_min_size(pos, s);
    let resp = hit(ui, r, id);
    text_at(ui, pos, t);
    hline(ui, r.left(), r.right(), (r.top() + size * 1.2).round(), p.accent_text);
    resp.clicked()
}

/// `protectionHeader(id, title, desc, extra)`.
fn protection_header(app: &mut App, page: &mut Page, module: &'static str, title: &str, desc: &str, link: Option<(&str, &str)>) {
    // `.back-row` is 38 px with the 28 px link centred in it.
    page.gap(5.0);
    if page.back() {
        app.back();
    }
    page.gap(5.0);
    if page.title_switch(title, app.s.module_on(module)).clicked() {
        toggle_module(app, module);
    }
    page.gap(4.0);
    page.subtitle(desc);
    if let Some((label, message)) = link {
        page.y -= 16.0;
        let id = page.next_id("page-link");
        let p = page.p;
        if inline_link(page.ui, &p, pos2(page.x, page.y), label, 13.0, id) {
            app.notify(message);
        }
        page.y += 18.85 + 22.0;
    }
}

/// `backRow()` + plain subpage title and subtitle.
fn sub_header(app: &mut App, page: &mut Page, title: &str, desc: &str) {
    // `.back-row` is 38 px with the 28 px link centred in it.
    page.gap(5.0);
    if page.back() {
        app.back();
    }
    page.gap(5.0);
    page.title(title);
    page.subtitle(desc);
}

/// `.search-box` with its input; returns true when the text changed.
fn search_box(page: &mut Page, value: &mut String, hint: &str, salt: &str) -> bool {
    page.y += 8.0;
    let p = page.p;
    let rect = page.rect(46.0);
    let id = page.next_id(salt);
    frame(page.ui, rect, 10.0, p.bg, p.line2);
    icon(page.ui, "search", pos2(rect.left() + 15.0 + 9.0, rect.center().y), 18.0, p.text);
    let changed = plain_input(page.ui, &p, Rect::from_min_max(pos2(rect.left() + 47.0, rect.top()), pos2(rect.right() - 14.0, rect.bottom())), value, hint, 14.0, id).changed();
    page.y += 46.0 + 12.0;
    changed
}

/// A frameless single-line input centred in `rect` (the search fields).
fn plain_input(ui: &mut Ui, p: &Palette, rect: Rect, value: &mut String, hint: &str, size: f32, id: Id) -> egui::Response {
    let fid = font(size, W::Regular);
    let inner = Rect::from_min_max(pos2(rect.left(), rect.center().y - 10.0), pos2(rect.right(), rect.center().y + 10.0));
    let edit = egui::TextEdit::singleline(value)
        .id(id)
        .frame(false)
        .font(fid.clone())
        .text_color(p.text)
        .hint_text(egui::RichText::new(hint).color(p.text2).font(fid))
        .margin(egui::Margin::ZERO)
        .desired_width(inner.width());
    ui.put(inner, edit)
}

/// `.link-row`: returns true when clicked.
fn link_row(page: &mut Page, pos: Pos2, label: &str, size: f32) -> (bool, f32) {
    let id = page.next_id("link-row");
    let p = page.p;
    let w = text_size(page.ui, &txt(label, size, W::Semibold, p.accent_text)).x;
    (link_at(page.ui, &p, pos, label, size, id).clicked(), w)
}

/// `.outline-btn`.
fn outline_button(ui: &Ui, p: &Palette, rect: Rect, label: &str, size: f32, id: Id) -> bool {
    let resp = hit(ui, rect, id);
    let h = anim::hover(ui.ctx(), id, resp.hovered(), 0.15);
    let press = tween(ui.ctx(), id.with("press"), if resp.is_pointer_button_down_on() { 1.0 } else { 0.0 }, 0.12, crate::anim::ease);
    let r = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.02 * press));
    frame(ui, r, 8.0, mix(p.s2, p.bg, h), p.line_strong);
    crate::widgets::label_center(ui, r, txt(label, size, W::Regular, p.text));
    resp.clicked()
}

/// The `✕` delete button of a rule row.
fn del_button(ui: &Ui, p: &Palette, rect: Rect, id: Id) -> bool {
    let resp = hit(ui, rect, id);
    let h = anim::hover(ui.ctx(), id, resp.hovered(), 0.15);
    crate::widgets::label_center(ui, rect, txt("✕", 13.3, W::Regular, mix(p.bad, p.text2, h)));
    resp.clicked()
}

/// `.fe-check` (17 px): accent box with a check, or an empty outline.
fn fe_check(ui: &Ui, p: &Palette, pos: Pos2, on: bool, check_col: Color32, id: Option<Id>) -> bool {
    let rect = Rect::from_min_size(pos, vec2(17.0, 17.0));
    let clicked = id.map(|id| hit(ui, rect.expand(2.0), id).clicked()).unwrap_or(false);
    if on {
        fill(ui, rect, 4.0, p.accent);
        let c = rect.center();
        let pts = vec![c + vec2(-4.0, 0.2), c + vec2(-1.2, 3.0), c + vec2(4.2, -2.6)];
        ui.painter().add(Shape::line(pts, Stroke::new(1.8_f32, check_col)));
    } else {
        ui.painter().rect_stroke(rect.shrink(0.75), crate::widgets::cr(4.0), Stroke::new(1.5_f32, p.line_strong), StrokeKind::Inside);
    }
    clicked
}

/// A rule row's checkbox: the 24-unit check path scaled into an 11x9 svg
/// box (x0.375), white and thin, as the web draws it.
fn rule_check(ui: &Ui, p: &Palette, pos: Pos2) {
    let rect = Rect::from_min_size(pos, vec2(17.0, 17.0));
    fill(ui, rect, 4.0, p.accent);
    let c = rect.center();
    let k = 0.375;
    let pts = [(4.6, 12.6), (9.4, 17.4), (19.0, 7.8)].iter().map(|&(x, y)| c + vec2((x - 12.0) * k, (y - 12.0) * k)).collect();
    ui.painter().add(Shape::line(pts, Stroke::new(1.75_f32 * k, Color32::WHITE)));
}

/// Square toolbar button (`.fe-icon-btn`, 38x36).
fn fe_icon_btn(ui: &Ui, p: &Palette, pos: Pos2, name: &str, tip: &str, id: Id) -> bool {
    let rect = Rect::from_min_size(pos, vec2(38.0, 36.0));
    let resp = hit(ui, rect, id);
    let h = anim::hover(ui.ctx(), id, resp.hovered(), 0.15);
    fill(ui, rect, 5.0, crate::theme::fade(p.s2, h));
    icon(ui, name, rect.center(), 20.0, p.text);
    resp.on_hover_text(tip).clicked()
}

/// A paragraph with plain, bold and code runs.
fn rich(ui: &Ui, pos: Pos2, width: f32, parts: &[(&str, W, Color32)], size: f32) -> f32 {
    use egui::text::{LayoutJob, TextFormat};
    let mut job = LayoutJob::default();
    for (t, w, c) in parts {
        let s = if *w == W::Mono { size - 1.0 } else { size };
        job.append(t, 0.0, TextFormat { font_id: font(s, *w), color: *c, line_height: Some(20.0), ..Default::default() });
    }
    job.wrap.max_width = width;
    let g = ui.ctx().fonts(|f| f.layout_job(job));
    let h = g.size().y;
    ui.painter().galley(pos, g, Color32::WHITE);
    h
}

fn enter_pressed(ui: &Ui, r: &egui::Response) -> bool {
    r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

// ---------------------------------------------------------------------------
// Dialogs
// ---------------------------------------------------------------------------

fn dialog_page<'a>(app: &App, ui: &'a mut Ui, salt: &str) -> Page<'a> {
    let r = ui.max_rect();
    Page::new(ui, app.p, r.left(), r.width(), r.top(), Id::new(("dp-dialog", salt.to_string())))
}

fn dialog_para(page: &mut Page, text: &str) {
    let p = page.p;
    let s = text_at(page.ui, pos2(page.x, page.y), txt(text, 14.0, W::Regular, p.text2).wrap(page.w).lh(20.0));
    page.y += s.y + 8.0;
}

/// `.url-input` under a dialog paragraph.
fn dialog_input(page: &mut Page, value: &mut String, hint: &str, salt: &str, mono: bool, password: bool, focus: bool) -> egui::Response {
    page.y += 8.0;
    let p = page.p;
    let rect = page.rect(40.0);
    let id = page.id.with(salt);
    let r = text_input_ex(page.ui, &p, rect, value, hint, id, mono, password);
    if focus {
        r.request_focus();
    }
    page.y += 40.0;
    r
}

fn draw_ask_password(app: &mut App, ui: &mut Ui) {
    let (mut value, focus) = st(|s| (std::mem::take(&mut s.pw), std::mem::take(&mut s.focus)));
    let mut page = dialog_page(app, ui, "ask-pw");
    dialog_para(&mut page, "Enter the Parental control password.");
    let r = dialog_input(&mut page, &mut value, "Password", "parental-password-check", false, true, focus);
    let enter = enter_pressed(page.ui, &r);
    let act = page.actions(&[("Cancel", Kind::Secondary), ("Continue", Kind::Primary)]);
    page.finish();
    st(|s| s.pw = value);
    match act {
        Some(0) => app.close_modal(),
        Some(_) => verify_action(app),
        None if enter => verify_action(app),
        None => {}
    }
}

fn draw_set_password(app: &mut App, ui: &mut Ui) {
    let (mut value, focus) = st(|s| (std::mem::take(&mut s.pw), std::mem::take(&mut s.focus)));
    let mut page = dialog_page(app, ui, "set-pw");
    dialog_para(&mut page, "Enter a password for Parental control settings. It is stored locally as a salted hash.");
    let r = dialog_input(&mut page, &mut value, "Password", "parental-password", false, true, focus);
    let enter = enter_pressed(page.ui, &r);
    let act = page.actions(&[("Cancel", Kind::Secondary), ("Save", Kind::Primary)]);
    page.finish();
    st(|s| s.pw = value.clone());
    match act {
        Some(0) => app.close_modal(),
        Some(_) => {
            if value.is_empty() {
                app.notify("Enter a password");
            } else {
                set_password(app, &value);
            }
        }
        None if enter && !value.is_empty() => set_password(app, &value),
        None => {}
    }
}

fn draw_add_site(app: &mut App, ui: &mut Ui) {
    let (mut value, focus) = st(|s| (std::mem::take(&mut s.site), std::mem::take(&mut s.focus)));
    let mut page = dialog_page(app, ui, "site");
    dialog_para(&mut page, "Enter a website address or domain.");
    let r = dialog_input(&mut page, &mut value, "example.com", "parental-site", false, false, focus);
    let enter = enter_pressed(page.ui, &r);
    let act = page.actions(&[("Cancel", Kind::Secondary), ("Add", Kind::Primary)]);
    page.finish();
    st(|s| s.site = value.clone());
    let save = match act {
        Some(0) => {
            app.close_modal();
            false
        }
        Some(_) => true,
        None => enter,
    };
    if !save {
        return;
    }
    // `save-parental-site`.
    let block = st(|s| s.site_block);
    let kind = if block { "blocklist" } else { "allowlist" };
    let site = normalize_website(&value);
    let list = if block { &mut app.s.parental.blocklist } else { &mut app.s.parental.allowlist };
    if site.is_empty() {
        app.notify("Enter a website address");
    } else if list.contains(&site) {
        app.notify("That website is already in the list");
    } else {
        list.push(site.clone());
        st(|s| s.site.clear());
        app.persist();
        app.close_modal();
        app.configure();
        app.notify(format!("Added to {kind}: {site}"));
    }
}

/// `.modal.custom-server input.url-input`: 48 tall, surface-3, no border,
/// radius 8, 16 px padding, 14 px text, text-2 placeholder; focus draws a
/// 1 px ring of 80% accent outside the box.
fn filled_input(ui: &mut Ui, p: &Palette, rect: Rect, value: &mut String, hint: &str, id: Id) -> egui::Response {
    let focused = ui.ctx().memory(|m| m.has_focus(id));
    let f = anim::hover(ui.ctx(), id.with("focus"), focused, 0.15);
    fill(ui, rect, 8.0, p.s3);
    if f > 0.01 {
        ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0_f32, crate::theme::fade(p.accent, 0.8 * f)), StrokeKind::Outside);
    }
    let fid = font(14.0, W::Regular);
    let inner = Rect::from_min_max(pos2(rect.left() + 16.0, rect.center().y - 10.0), pos2(rect.right() - 16.0, rect.center().y + 10.0));
    let edit = egui::TextEdit::singleline(value)
        .id(id)
        .frame(false)
        .font(fid.clone())
        .text_color(p.text)
        .hint_text(egui::RichText::new(hint).color(p.text2).font(fid))
        .margin(egui::Margin::ZERO)
        .desired_width(inner.width());
    ui.put(inner, edit)
}

fn draw_custom_server(app: &mut App, ui: &mut Ui) {
    let (mut name, mut addr, focus, focus_addr) = st(|s| (std::mem::take(&mut s.cs_name), std::mem::take(&mut s.cs_addr), std::mem::take(&mut s.focus), std::mem::take(&mut s.focus_addr)));
    let mut page = dialog_page(app, ui, "custom-dns");
    let p = page.p;
    let field = |page: &mut Page, label: &str, value: &mut String, hint: &str, salt: &str, focus: bool| {
        text_at(page.ui, pos2(page.x, page.y), txt(label, 13.0, W::Regular, p.text));
        page.y += 19.0 + 9.0;
        let rect = page.rect(48.0);
        let id = page.id.with(salt);
        let r = filled_input(page.ui, &p, rect, value, hint, id);
        if focus {
            r.request_focus();
        }
        page.y += 48.0 + 20.0;
        r
    };
    let r1 = field(&mut page, "Server name", &mut name, "My DNS server", "custom-dns-name", focus);
    let r2 = field(&mut page, "Server address", &mut addr, "IP address, sdns://, https://, or tls://", "custom-dns-address", focus_addr);
    let enter_name = enter_pressed(page.ui, &r1);
    let enter_addr = enter_pressed(page.ui, &r2);
    // Add then Cancel, left-aligned, 205x44 (`.modal.custom-server`).
    page.y += 8.0;
    let add_r = Rect::from_min_size(pos2(page.x, page.y), vec2(205.0, 44.0));
    let cancel_r = Rect::from_min_size(pos2(page.x + 205.0 + 24.0, page.y), vec2(205.0, 44.0));
    let add = button_sized(page.ui, &p, add_r, "Add", None, Kind::Primary, true, page.id.with("add"), 15.0);
    let cancel = button_sized(page.ui, &p, cancel_r, "Cancel", None, Kind::Secondary, true, page.id.with("cancel"), 15.0);
    page.y += 44.0;
    page.finish();
    st(|s| {
        s.cs_name = name.clone();
        s.cs_addr = addr.clone();
        if enter_name {
            s.focus_addr = true;
        }
    });
    if cancel.clicked() {
        app.close_modal();
        return;
    }
    if add.clicked() || enter_addr {
        // `save-custom-dns`.
        let n = name.trim().to_string();
        let a = addr.trim().to_string();
        if !n.is_empty() && !a.is_empty() {
            app.s.dns.custom_servers.push(crate::state::CustomServer { name: n.clone(), address: a, extra: Default::default() });
            app.s.dns.server = n.clone();
            st(|s| {
                s.cs_name.clear();
                s.cs_addr.clear();
            });
            app.persist();
            push_dns(app, false);
            app.close_modal();
            app.notify(format!("Custom DNS server added: {n}"));
        } else {
            app.notify("Enter a server name and address");
        }
    }
}

fn draw_create_rule(app: &mut App, ui: &mut Ui) {
    let (mut value, focus) = st(|s| (std::mem::take(&mut s.new_rule), std::mem::take(&mut s.focus)));
    let mut page = dialog_page(app, ui, "dns-rule");
    let p = page.p;
    let h = rich(
        page.ui,
        pos2(page.x, page.y),
        page.w,
        &[
            ("Enter a DNS rule. Use ", W::Regular, p.text2),
            ("||domain^", W::Mono, p.text2),
            (" to block or ", W::Regular, p.text2),
            ("@@||domain^", W::Mono, p.text2),
            (" to allow.", W::Regular, p.text2),
        ],
        14.0,
    );
    page.y += h + 8.0;
    let r = dialog_input(&mut page, &mut value, "||ads.example.com^", "new-dns-rule", true, false, focus);
    let enter = enter_pressed(page.ui, &r);
    let act = page.actions(&[("Cancel", Kind::Secondary), ("Add rule", Kind::Primary)]);
    page.finish();
    st(|s| s.new_rule = value.clone());
    match act {
        Some(0) => app.close_modal(),
        Some(_) => add_dns_rule(app, &value),
        None if enter => add_dns_rule(app, &value),
        None => {}
    }
}

// ---------------------------------------------------------------------------
// Empty states
// ---------------------------------------------------------------------------

/// `.dns-empty`: the crossed-out sheet and "No rules yet".
fn dns_empty(page: &mut Page) {
    let p = page.p;
    let top = page.y + 90.0;
    let cx = page.x + page.w / 2.0;
    let o = pos2(cx - 32.0, top);
    let grey = Color32::from_rgb(0x8a, 0x8a, 0x8a);
    let sheet = Rect::from_min_size(o + vec2(12.0, 10.0), vec2(40.0, 44.0));
    page.ui.painter().rect_stroke(sheet, crate::widgets::cr(4.0), Stroke::new(2.0_f32, grey), StrokeKind::Middle);
    page.ui.painter().line_segment([o + vec2(22.0, 26.0), o + vec2(42.0, 46.0)], Stroke::new(2.0_f32, grey));
    page.ui.painter().line_segment([o + vec2(42.0, 26.0), o + vec2(22.0, 46.0)], Stroke::new(2.0_f32, grey));
    let t = txt("No rules yet", 14.0, W::Regular, p.text2);
    let w = text_size(page.ui, &t).x;
    text_at(page.ui, pos2(cx - w / 2.0, top + 64.0 + 18.0), t);
    page.y += 282.3;
}

/// `.fe-empty` with the tray icon and "No data yet".
fn list_empty(page: &mut Page) {
    let p = page.p;
    let cx = page.x + page.w / 2.0;
    icon(page.ui, "tray", pos2(cx, page.y + 48.0 + 23.0), 46.0, p.text2);
    let t = txt("No data yet", 14.0, W::Regular, p.text2);
    let w = text_size(page.ui, &t).x;
    text_at(page.ui, pos2(cx - w / 2.0, page.y + 48.0 + 46.0 + 6.0), t);
    page.y += 140.3;
}

/// The filter editor's shield illustration (`illustration()`).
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

fn paint_illustration(ui: &Ui, rect: Rect) {
    // viewBox 190x200 shown in a 180x180 box (preserveAspectRatio: meet).
    let h = rect.height();
    let w = h * 190.0 / 200.0;
    let r = Rect::from_center_size(rect.center(), vec2(w, h));
    egui::Image::from_bytes("bytes://cn/dp-illustration.svg", ILLUSTRATION.as_bytes()).fit_to_exact_size(r.size()).paint_at(ui, r);
}

// ---------------------------------------------------------------------------
// Screens
// ---------------------------------------------------------------------------

/// `renderDns()`.
pub fn dns(app: &mut App, page: &mut Page) {
    page.row_gap = 10.0;
    refresh_upstream(app);
    protection_header(
        app,
        page,
        "dns",
        "DNS protection",
        "Protects you from ads, trackers, and threats at the DNS level",
        Some(("What is DNS?", "DNS filtering blocks domains before a connection is made. This build applies the DNS filter rules through its local proxy.")),
    );
    let server = app.s.dns.server.clone();
    let suffix = if server == "System DNS" { String::new() } else { format!(" ({})", protocol_or_default(app)) };
    let follow = format!("Current: {server}{suffix}");
    let dns_line = if let Some(e) = &app.dns_error {
        format!("Not applied: {e}")
    } else {
        st(|s| {
            let up = s.upstream.as_ref();
            let last = up.and_then(|u| u.get("lastError")).and_then(|v| v.as_str()).unwrap_or("");
            let note = up.and_then(|u| u.get("note")).and_then(|v| v.as_str()).unwrap_or("");
            if !last.is_empty() {
                format!("The DNS server could not be reached ({last}); the system DNS is used until it answers.")
            } else {
                note.to_string()
            }
        })
    };
    let mut r = Row::new("DNS server").desc("Allows to select a DNS server to resolve DNS requests, block ads and trackers, and encrypt DNS traffic").ctl(Ctl::Chevron).clickable();
    r.follow = Some(&follow);
    r.note = Some(&dns_line);
    if row(page, r).row {
        app.go("protection/dns/server");
    }
    let h = row(page, Row::new("DNS filters").desc("Allows to add DNS filters and user rules to block ads and trackers at the domain level").ctl(Ctl::Switch(app.s.dns.filters)));
    if h.ctl {
        app.s.dns.filters = !app.s.dns.filters;
        app.persist();
        app.configure();
    }
    let h = row(page, Row::new("DNS user rules").desc("Block, unblock, or redirect domains with your user rules").ctl(Ctl::Switch(app.s.dns.user_rules_enabled)).clickable());
    if h.ctl {
        app.s.dns.user_rules_enabled = !app.s.dns.user_rules_enabled;
        app.persist();
        app.configure();
    } else if h.row {
        app.go("protection/dns/rules");
    }
    let y = page.y - page.row_gap + 8.0;
    let at = pos2(page.x, y);
    let (clicked, _) = link_row(page, at, "Open DNS filter editor", 13.0);
    if clicked {
        app.go("protection/dns/editor");
    }
    page.y = y + 18.85 + page.row_gap;
    if app.s.parental_family_dns_on() {
        page.hint("Parental control is on with Family-safe DNS, so CleanNet is using Cloudflare for Families instead of the server selected here. Turn off Family-safe DNS in Parental control to use this choice.");
    }
    page.hint("Sites opened through CleanNet are resolved by the selected DNS server, encrypted with DNS-over-HTTPS or DNS-over-TLS. This also gets around DNS-level blocking by your internet provider. DNS filters and user rules are applied by the local proxy. Apps that do not use the system proxy keep using the system DNS.");
}

/// Keep `state.dnsUpstream` fresh while the DNS page is open.
fn refresh_upstream(app: &mut App) {
    if app.shot_mode() {
        return;
    }
    let now = app.time;
    let due = st(|s| !s.upstream_busy && (s.upstream.is_none() || now - s.upstream_at > 2.0));
    if due {
        st(|s| s.upstream_busy = true);
        app.backend.call(cleannet::dns::describe, move |_app, info| {
            st(|s| {
                s.upstream = Some(info);
                s.upstream_at = now;
                s.upstream_busy = false;
            });
        });
    }
}

/// `dnsServerRow(name, desc, selected)`: returns true when clicked.
fn server_row(page: &mut Page, name: &str, desc: &str, selected: bool) -> bool {
    let p = page.p;
    let id = page.next_id("dns-server");
    let ctx = page.ui.ctx().clone();
    let text_w = page.w - 55.0 - 42.0;
    let tg = txt(name, 15.0, W::Semibold, p.text).wrap(text_w).lh(20.0).galley(&ctx);
    let dg = txt(desc, 13.0, W::Regular, p.text2).wrap(text_w).lh(18.0).galley(&ctx);
    let h = 13.0 + tg.size().y.max(20.0) + 4.0 + dg.size().y.max(18.0) + 13.0;
    let rect = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, h));
    let resp = hit(page.ui, rect, id);
    let hov = anim::hover(&ctx, id, resp.hovered(), 0.15);
    let base = if selected { p.bg } else { p.s1 };
    frame(page.ui, rect, 8.0, mix(p.s2, base, hov), mix(p.line2, p.line, hov));
    // Radio dot: 22 px, 1 px text-3 ring, filled accent when selected.
    let c = pos2(rect.left() + 17.0 + 11.0, rect.top() + 14.0 + 11.0);
    let t = tween(&ctx, id.with("sel"), if selected { 1.0 } else { 0.0 }, 0.2, ease_out);
    page.ui.painter().circle_stroke(c, 10.5, Stroke::new(1.0_f32, mix(p.accent, p.text3, t)));
    if t > 0.01 {
        page.ui.painter().circle_filled(c, 11.0 * t, p.accent);
    }
    let x = rect.left() + 55.0;
    let th = tg.size().y.max(20.0);
    page.ui.painter().galley(pos2(x, rect.top() + 13.0), tg, p.text);
    page.ui.painter().galley(pos2(x, rect.top() + 13.0 + th + 4.0), dg, p.text2);
    crate::icons::paint(page.ui, "chevron-row", Rect::from_min_size(pos2(rect.right() - 17.0 - 9.0, rect.top() + 13.0), vec2(9.0, 15.0)), p.text2);
    page.y += h + page.row_gap;
    resp.clicked()
}

/// `renderDnsServer()`.
pub fn dns_server(app: &mut App, page: &mut Page) {
    page.row_gap = 10.0;
    sub_header(app, page, "DNS server", "Allows to select a DNS server to resolve DNS requests, block ads and trackers, and encrypt DNS traffic");
    let selected = app.s.dns.server.clone();
    let mut open: Option<String> = None;
    let mut list = |page: &mut Page, names: &[&str]| {
        for n in names {
            let desc = KNOWN_SERVERS.iter().find(|k| k.0 == *n).map(|k| k.1).unwrap_or("");
            if server_row(page, n, desc, selected == *n) {
                open = Some(n.to_string());
            }
        }
    };
    list(page, &["System DNS"]);
    page.section("AdGuard DNS servers");
    list(page, &["AdGuard DNS", "AdGuard DNS Family Protection", "AdGuard DNS Non-filtering"]);
    page.section("Public servers");
    list(
        page,
        &[
            "Google DNS",
            "Cloudflare DNS",
            "Cloudflare for Families – Malware Blocking",
            "Cloudflare for Families – Malware and Adult Content",
            "OpenDNS",
            "OpenDNS with Family Shield",
            "Quad9",
        ],
    );
    let custom: Vec<(String, String)> = app.s.dns.custom_servers.iter().map(|c| (c.name.clone(), c.address.clone())).collect();
    for (name, address) in &custom {
        if server_row(page, name, address, &selected == name) {
            open = Some(name.clone());
        }
    }
    page.section("Custom servers");
    let y = page.y + 8.0;
    let at = pos2(page.x, y);
    let (add, w) = link_row(page, at, "+ Add custom DNS server", 13.0);
    let space = text_size(page.ui, &txt(" ", 13.0, W::Semibold, page.p.text)).x;
    let at = pos2(page.x + w + space, y);
    let (pick, _) = link_row(page, at, "+ Select DNS server from the list", 13.0);
    page.y = y + 18.85;
    if add {
        st(|s| {
            s.cs_name.clear();
            s.cs_addr.clear();
            s.focus = true;
        });
        app.custom_dialog_styled("Add custom server", 558.0, crate::app::DialogStyle::CUSTOM_SERVER, draw_custom_server);
    }
    if pick {
        app.notify("Use Add custom DNS server to enter a server name and address.");
    }
    if let Some(name) = open {
        // `open-dns-server`.
        st(|s| s.detail = name);
        app.go("protection/dns/server/detail");
    }
}

/// `renderDnsServerDetail()`.
pub fn dns_server_detail(app: &mut App, page: &mut Page) {
    page.row_gap = 6.0;
    let name = st(|s| s.detail.clone());
    let name = if name.is_empty() { app.s.dns.server.clone() } else { name };
    let (desc, features, default_protocol) = server_info(app, &name);
    let protocol = if app.s.dns.protocol.is_empty() { default_protocol } else { app.s.dns.protocol.clone() };
    let p = page.p;
    sub_header(app, page, &name, &desc);
    page.y -= 16.0;
    let id = page.next_id("official");
    if inline_link(page.ui, &p, pos2(page.x, page.y), "Official website ↗", 13.0, id) {
        app.notify("Official website information is not linked in this build.");
    }
    page.y += 18.85 + 28.0;
    text_at(page.ui, pos2(page.x, page.y), txt("Protocol", 13.0, W::Regular, p.text2));
    page.y += 18.85 + 7.0;
    let h = row(page, Row::new(&protocol).ctl(Ctl::Caret).clickable());
    if h.row {
        // `case "dns-protocol"`.
        let current = protocol_or_default(app);
        let items = PROTOCOLS
            .iter()
            .map(|pr| {
                let v = pr.to_string();
                MenuItem::new(pr, run(move |app| {
                    // `set-dns-protocol`.
                    app.s.dns.protocol = v.clone();
                    app.persist();
                    push_dns(app, true);
                }))
                .checked(current == *pr)
            })
            .collect();
        app.open_menu(h.rect, 200.0, items);
    }
    page.section("Features");
    for f in &features {
        let rect = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, 66.0));
        frame(page.ui, rect, 10.0, p.bg, p.line);
        icon(page.ui, feature_icon(f), pos2(rect.left() + 1.0 + 10.0, rect.top() + 15.0 + 10.0), 20.0, p.accent_text);
        text_at(page.ui, pos2(rect.left() + 33.0, rect.top() + 13.0), txt(f, 14.0, W::Semibold, p.text).lh(20.0));
        text_at(page.ui, pos2(rect.left() + 33.0, rect.top() + 35.0), txt(feature_desc(f), 12.5, W::Regular, p.text2).lh(18.0));
        page.y += 66.0;
    }
    page.y += 24.0;
    let label = "Select this server";
    let bw = button_width(page.ui, label, None, 13.5).max(132.0);
    let r = Rect::from_min_size(pos2(page.x, page.y), vec2(bw, 40.0));
    for s in [egui::epaint::Shadow { offset: [0, 2], blur: 6, spread: 0, color: crate::theme::alpha(Color32::BLACK, 0.25) }] {
        page.ui.painter().add(s.as_shape(r, crate::widgets::cr(8.0)));
    }
    let id = page.next_id("select");
    if button_at(page.ui, &p, r, label, None, Kind::Primary, true, id).clicked() {
        // `select-dns-detail`.
        app.s.dns.server = name.clone();
        app.persist();
        app.configure();
        app.go("protection/dns/server");
        app.notify(format!("DNS server: {}", app.s.dns.server));
    }
    page.y += 40.0;
}

/// A rule row of `.rules-list`: text plus the ✕ button. Returns true when
/// the delete button was clicked.
fn rule_row(page: &mut Page, x: f32, w: f32, text: &str, check: bool, del: bool, salt: (&str, usize)) -> bool {
    let p = page.p;
    let rect = Rect::from_min_size(pos2(x, page.y), vec2(w, 38.0));
    hline(page.ui, rect.left(), rect.right(), rect.bottom() - 1.0, p.line);
    let mut tx = rect.left();
    if check {
        fe_check(page.ui, &p, pos2(tx, rect.center().y - 8.5), true, Color32::WHITE, None);
        tx += 17.0 + 12.0;
    }
    let tw = rect.right() - tx - if del { 36.0 } else { 0.0 };
    text_clip(page.ui, tx, rect.center().y + 3.0, tw, txt(text, 13.0, W::Mono, p.text)); // Consolas: +3 px vs text_mid (measured)
    let mut clicked = false;
    if del {
        let r = Rect::from_min_size(pos2(rect.right() - 24.0, rect.center().y - 12.0), vec2(24.0, 24.0));
        clicked = del_button(page.ui, &p, r, page.id.with(salt));
    }
    page.y += 38.0;
    clicked
}

/// `renderDnsRules()`.
pub fn dns_rules(app: &mut App, page: &mut Page) {
    let p = page.p;
    let back_top = page.y;
    page.gap(5.0);
    if page.back() {
        app.back();
    }
    let id = page.next_id("dns-rules-switch");
    if switch_at(page.ui, &p, pos2(page.x + page.w - 38.0, back_top + 6.0), app.s.dns.user_rules_enabled, id).clicked() {
        app.s.dns.user_rules_enabled = !app.s.dns.user_rules_enabled;
        app.persist();
        app.configure();
    }
    page.gap(5.0);
    page.title("DNS user rules");
    page.subtitle("Block, unblock, or redirect domains with your user rules");
    let mut q = st(|s| std::mem::take(&mut s.rule_query));
    search_box(page, &mut q, "Search", "dns-rule-search");
    st(|s| s.rule_query = q.clone());
    page.y += 14.0;
    let at = pos2(page.x, page.y);
    let (create, _) = link_row(page, at, "+ Create rule", 14.0);
    page.y += 20.3;
    if create {
        create_dns_rule(app);
    }
    let ql = q.to_lowercase();
    let shown: Vec<(usize, String)> = app.s.dns_rules.iter().enumerate().filter(|(_, r)| ql.is_empty() || r.to_lowercase().contains(&ql)).map(|(i, r)| (i, r.clone())).collect();
    if shown.is_empty() {
        dns_empty(page);
        return;
    }
    page.y += 4.0;
    let mut delete = None;
    for (i, r) in &shown {
        let (rx, rw) = (page.x + 18.0, page.w - 36.0);
        if rule_row(page, rx, rw, r, false, true, ("del", *i)) {
            delete = Some(*i);
        }
    }
    page.y += 12.0;
    if let Some(i) = delete {
        delete_dns_rule(app, i);
    }
}

/// `renderParental()`.
pub fn parental(app: &mut App, page: &mut Page) {
    migrate_legacy_password(app);
    page.row_gap = 6.0;
    protection_header(app, page, "parental", "Parental control", "Blocks access to undesirable content for selected users", None);
    let pr = app.s.parental.clone();
    let mut toggle: Option<&'static str> = None;
    let mut go: Option<&'static str> = None;
    let mut prow = |page: &mut Page, key: &'static str, on: bool, title: &str, desc: &str, screen: Option<&'static str>| {
        let mut spec = Row::new(title).desc(desc).ctl(Ctl::Switch(on));
        if screen.is_some() {
            spec = spec.clickable();
        }
        let h = row(page, spec);
        if h.ctl {
            toggle = Some(key);
        } else if h.row {
            go = screen;
        }
    };
    let adult_desc = match (app.parental_counts.get("parental-adult").copied(), app.parental_downloading.contains("parental-adult")) {
        (_, true) => "Downloading the adult site list (OISD NSFW)…".to_string(),
        (Some(n), _) => format!("Blocks {} adult websites (OISD NSFW list, updated automatically)", group_thousands(n)),
        (None, _) => "Blocks adult websites using the OISD NSFW list, updated automatically".to_string(),
    };
    prow(page, "blockAdult", pr.block_adult, "Block adult websites", &adult_desc, None);
    prow(page, "familyDns", pr.family_dns, "Family-safe DNS", "Looks up websites through Cloudflare for Families, which blocks adult and malware sites by category, including new ones", None);
    prow(page, "blockGambling", pr.block_gambling, "Block gambling and poker websites", "Blocks poker, casino and sports-betting websites (HaGeZi gambling list, updated automatically)", None);
    let count = |n: usize, one: &str, many: &str| if n == 0 { "Nothing blocked yet".to_string() } else { format!("{n} {} blocked", if n == 1 { one } else { many }) };
    let svc_desc = count(pr.services.len(), "website, app or game", "websites, apps and games");
    let cat_desc = count(pr.categories.len(), "category", "categories");
    let days_on = pr.recreation.iter().filter(|d| d.on).count();
    let rec_desc = if days_on == 0 { "Not set: blocked entries stay blocked every day".to_string() } else { format!("Set for {days_on} {}", if days_on == 1 { "day" } else { "days" }) };
    let mut nav: Option<&'static str> = None;
    for (title, desc, screen) in [
        ("Websites, apps & games", svc_desc.as_str(), "protection/parental/services"),
        ("Categories", cat_desc.as_str(), "protection/parental/categories"),
        ("Recreation time", rec_desc.as_str(), "protection/parental/recreation"),
    ] {
        if row(page, Row::new(title).desc(desc).ctl(Ctl::Chevron).clickable()).row {
            nav = Some(screen);
        }
    }
    prow(page, "safeSearch", pr.safe_search, "Safe search", "Forces SafeSearch on Google, Bing and DuckDuckGo, including over HTTPS", None);
    prow(page, "youtubeRestricted", pr.youtube_restricted, "YouTube Restricted Mode", "Hides mature videos and comments on YouTube, including in embedded players", None);
    prow(page, "blockBypass", pr.block_bypass, "Block bypass methods", "Blocks VPN, proxy and Tor websites, turns the system proxy back on if it is switched off, and asks for the password to quit CleanNet or turn protection off", None);
    prow(page, "blockExe", pr.block_exe, "Block downloading .exe files", "Prevents downloading and installing software on this computer", None);
    prow(page, "passwordProtected", pr.password_protected, "Protect settings with a password", "Requires a password to change Parental control settings in CleanNet", None);
    // `.parental-password`.
    let p = page.p;
    page.y += -4.0 + 40.0;
    let id = page.next_id("set-password");
    let label = if pr.password_hash.is_empty() { "Set password" } else { "Change password" };
    let set_pw = outline_button(page.ui, &p, Rect::from_min_size(pos2(page.x, page.y), vec2(200.0, 40.0)), label, 14.0, id);
    page.y += 40.0 + 22.0;
    prow(page, "allowlistEnabled", pr.allowlist_enabled, "Allowlist", "These websites aren't blocked", Some("protection/parental/allowlist"));
    prow(page, "blocklistEnabled", pr.blocklist_enabled, "Blocklist", "These websites are blocked", Some("protection/parental/blocklist"));
    let h = row(page, Row::new("Users").desc("These users are protected by Parental control").ctl(Ctl::Chevron).clickable());
    if h.row {
        go = Some("protection/parental/users");
    }
    page.hint("Adult and gambling/poker categories and custom lists are enforced through the proxy while Parental control is on. The adult list can't be lifted by the general allowlist or the browser extension, only by the Parental allowlist. The blocklist accepts name.* to block a site under every ending (pornhub.* covers .com, .org, .net and so on). No list catches every site, and explicit content on mainstream sites such as Reddit or X is not blocked. Safe search and YouTube Restricted Mode send those sites to the providers' own restricted servers, so they work over HTTPS without decryption. .exe/.msi downloads are refused over HTTP; over HTTPS the CleanNet Shield extension cancels executable downloads. The password is stored locally as a salted hash and gates this app's Parental control settings only; it cannot stop someone with direct access to the system proxy or local storage.");
    if let Some(key) = toggle {
        toggle_parental(app, key);
    }
    if let Some(s) = nav {
        app.go(s);
    }
    if set_pw {
        // `case "set-parental-password"`.
        if parental_locked(app) {
            ask_password(app, "Parental control password", Rc::new(open_password_modal));
        } else {
            open_password_modal(app);
        }
    }
    if let Some(s) = go {
        app.go(s);
    }
}

pub fn parental_allowlist(app: &mut App, page: &mut Page) {
    parental_list(app, page, false);
}

pub fn parental_blocklist(app: &mut App, page: &mut Page) {
    parental_list(app, page, true);
}

/// `renderParentalList(kind)`.
fn parental_list(app: &mut App, page: &mut Page, block: bool) {
    migrate_legacy_password(app);
    page.row_gap = 6.0;
    let kind = if block { "blocklist" } else { "allowlist" };
    let (title, sub) = if block { ("Blocklist", "These websites are blocked") } else { ("Allowlist", "These websites aren't blocked") };
    protection_header(app, page, "parental", title, sub, None);
    let mut q = st(|s| std::mem::take(&mut s.list_query));
    search_box(page, &mut q, "Search", "parental-search");
    st(|s| s.list_query = q.clone());
    page.y += 14.0;
    let at = pos2(page.x, page.y);
    let (add, _) = link_row(page, at, "+ Add website", 14.0);
    page.y += 20.3;
    let ql = q.to_lowercase();
    let list = if block { app.s.parental.blocklist.clone() } else { app.s.parental.allowlist.clone() };
    let shown: Vec<&String> = list.iter().filter(|d| ql.is_empty() || d.contains(&ql)).collect();
    let mut delete: Option<String> = None;
    if shown.is_empty() {
        list_empty(page);
    } else {
        page.y += 4.0;
        for (i, d) in shown.iter().enumerate() {
            let (rx, rw) = (page.x, page.w);
            if rule_row(page, rx, rw, d, false, true, (kind, i)) {
                delete = Some((*d).clone());
            }
        }
        page.y += 12.0;
    }
    // `.parental-banner`: fixed to the bottom of the window.
    if !app.s.module_on("parental") && !st(|s| s.banner_closed) {
        let p = page.p;
        let clip = page.ui.clip_rect();
        let win = page.ui.ctx().screen_rect();
        let r = Rect::from_min_max(pos2(win.left() + 280.0, clip.bottom() - 16.0 - 70.0), pos2(win.right() - 45.0, clip.bottom() - 16.0));
        let ui = &*page.ui;
        let _ = ui.interact(r, page.id.with("banner"), Sense::click());
        frame(ui, r, 8.0, p.s2, p.line_strong);
        let ic = pos2(r.left() + 19.0 + 11.0, r.center().y);
        ui.painter().circle_stroke(ic, 10.2, Stroke::new(1.6_f32, p.warn));
        crate::widgets::label_center(ui, Rect::from_center_size(ic, vec2(22.0, 22.0)), txt("!", 14.0, W::Bold, p.warn));
        let tx = r.left() + 19.0 + 22.0 + 14.0;
        let ty = r.center().y - 20.0;
        rich(ui, pos2(tx, ty), r.width() - 120.0, &[("This setting isn't applied because ", W::Regular, p.text), ("Parental control", W::Bold, p.text), (" is disabled", W::Regular, p.text)], 13.5);
        let enable = inline_link(ui, &p, pos2(tx, ty + 21.0), "Enable", 13.5, page.id.with("banner-enable"));
        let xr = Rect::from_min_size(pos2(r.right() - 19.0 - 26.0, r.center().y - 12.0), vec2(26.0, 24.0));
        let xid = page.id.with("banner-close");
        let xresp = hit(ui, xr, xid);
        let xh = anim::hover(ui.ctx(), xid, xresp.hovered(), 0.15);
        crate::widgets::label_center(ui, xr, txt("✕", 17.0, W::Regular, mix(Color32::WHITE, p.text2, xh)));
        if xresp.clicked() {
            st(|s| s.banner_closed = true);
        }
        if enable {
            // `case "enable-parental"`.
            with_password(app, |app| {
                app.s.set_module("parental", true);
                app.persist();
                app.push_flags();
                app.configure();
                app.notify("Parental control enabled");
            });
        }
    }
    if add {
        // `case "add-parental-site"`.
        with_password(app, move |app| {
            st(|s| {
                s.site.clear();
                s.site_block = block;
                s.focus = true;
            });
            app.custom_dialog(if block { "Add website to blocklist" } else { "Add website to allowlist" }, 440.0, draw_add_site);
        });
    }
    if let Some(site) = delete {
        // `case "delete-parental-site"`.
        with_password(app, move |app| {
            let list = if block { &mut app.s.parental.blocklist } else { &mut app.s.parental.allowlist };
            list.retain(|d| d != &site);
            app.persist();
            app.configure();
        });
    }
}

/// `renderParentalUsers()`.
pub fn parental_users(app: &mut App, page: &mut Page) {
    migrate_legacy_password(app);
    page.row_gap = 6.0;
    sub_header(app, page, "Users", "These users are protected by Parental control");
    let name = if app.windows_user.is_empty() { "This account".to_string() } else { app.windows_user.clone() };
    let h = row(page, Row::new(&name).desc("The current Windows user").ctl(Ctl::Switch(app.s.parental.user_selected)));
    page.hint("Only the current account is listed. Filtering is applied to this account's traffic through the local proxy.");
    if h.ctl {
        // `case "toggle-parental-user"`.
        with_password(app, |app| {
            app.s.parental.user_selected = !app.s.parental.user_selected;
            app.persist();
        });
    }
}

// ---------------------------------------------------------------------------
// DNS filter editor (`renderDnsEditor`)
// ---------------------------------------------------------------------------

enum EdAct {
    SelectUser,
    SelectDns,
    ToggleUser,
    ToggleFilters,
    Create,
    Import,
    Toast(&'static str),
    Close,
    Syntax,
    SaveInline,
    Delete(usize),
    More,
}

/// `renderDnsEditor()`: a full-window two-pane editor.
pub fn dns_editor(app: &mut App, page: &mut Page) {
    let p = page.p;
    let ctx = page.ui.ctx().clone();
    let now = app.time;
    // go() into the editor: `dnsSelected = "user"`, `dnsEditorAdding = false`,
    // `ruleView = null`.
    let start = app.screen_start;
    st(|s| {
        if s.editor_start != Some(start) {
            s.editor_start = Some(start);
            s.selected_dns = false;
            s.adding = false;
            s.view = None;
            s.reload_at = None;
        }
    });
    // Esc cancels the inline rule when no dialog or menu took it.
    let overlay = app.modal.is_some() || app.menu.is_some();
    if ctx.input(|i| i.key_pressed(Key::Escape)) && !st(|s| s.overlay_last) {
        st(|s| s.adding = false);
    }
    st(|s| s.overlay_last = overlay);
    // Debounced search reload (`queueRuleReload`).
    if let Some(at) = st(|s| s.reload_at) {
        if now >= at {
            load_rules(app, &ctx, false);
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(at - now));
        }
    }

    let clip = page.ui.clip_rect();
    let lay = Rect::from_min_max(pos2(clip.left() + 24.0, clip.top() + 18.0), pos2(clip.right() - 34.0, clip.bottom() - 24.0));
    let left = Rect::from_min_size(lay.min, vec2(300.0, lay.height()));
    let right = Rect::from_min_max(pos2(left.right() + 14.0, lay.top()), lay.max);
    let mut acts: Vec<EdAct> = Vec::new();
    let selected_dns = st(|s| s.selected_dns);
    let user_count = app.s.dns_rules.len();

    // ---- left pane ----
    {
        let ui = &mut *page.ui;
        frame(ui, left, 14.0, p.bg, p.line2);
        let inner = left.shrink(1.0);
        // .fe-search
        let sr = Rect::from_min_size(inner.min, vec2(inner.width(), 60.0));
        hline(ui, sr.left(), sr.right(), sr.bottom() - 1.0, p.line);
        icon(ui, "search", pos2(sr.left() + 18.0 + 9.0, sr.center().y), 18.0, p.accent_text);
        let mut fq = st(|s| std::mem::take(&mut s.filter_query));
        plain_input(ui, &p, Rect::from_min_max(pos2(sr.left() + 51.0, sr.top()), pos2(sr.right() - 18.0, sr.bottom())), &mut fq, "Search filter", 14.0, Id::new("dns-filter-search"));
        st(|s| s.filter_query = fq);
        // .fe-installed
        let ir = Rect::from_min_size(pos2(inner.left(), sr.bottom()), vec2(inner.width(), 56.0));
        hline(ui, ir.left(), ir.right(), ir.bottom() - 1.0, p.line);
        text_mid(ui, ir.left() + 18.0, ir.center().y, txt("Installed filters", 14.0, W::Regular, p.text));
        let mut y = ir.bottom();
        let groups: [(&str, bool); 2] = [("Custom filters", false), ("General", true)];
        for (gi, (gtitle, is_dns)) in groups.iter().enumerate() {
            let sel = selected_dns == *is_dns;
            let hr = Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), 40.0));
            fill(ui, hr, 0.0, p.s2);
            hline(ui, hr.left(), hr.right(), hr.bottom() - 1.0, p.line);
            text_mid(ui, hr.left() + 16.0, hr.center().y, txt(gtitle, 12.0, W::Semibold, if sel { p.text } else { p.text2 }));
            y = hr.bottom();
            let (name, meta, count, on) = if *is_dns {
                (
                    "AdGuard DNS filter",
                    Some(format!("{} updated 12/8/2026 8:24:44 PM", if app.s.dns.filter_version.is_empty() { "1.0.89.29" } else { &app.s.dns.filter_version })),
                    format!("{} rules", if app.s.dns.filter_rules == 0 { 202102 } else { app.s.dns.filter_rules }),
                    app.s.dns.filters,
                )
            } else {
                ("User rules", None, format!("{user_count} rule{}", if user_count == 1 { "" } else { "s" }), app.s.dns.user_rules_enabled)
            };
            let h = 9.0 + 17.0 + if meta.is_some() { 17.0 } else { 0.0 } + 15.0 + 17.0 + 10.0;
            let fr = Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), h));
            let fid = Id::new(("dns-fe-filter", gi));
            let resp = hit(ui, fr, fid);
            let hov = anim::hover(&ctx, fid, resp.hovered(), 0.15);
            fill(ui, fr, 0.0, if sel { p.accent_soft } else { crate::theme::fade(p.s1, hov) });
            hline(ui, fr.left(), fr.right(), fr.bottom() - 1.0, p.line);
            let check = fe_check(ui, &p, pos2(fr.left() + 14.0, fr.top() + 11.0), on, p.accent_contrast, Some(fid.with("check")));
            let tx = fr.left() + 14.0 + 17.0 + 10.0;
            let mut ty = fr.top() + 9.0;
            text_at(ui, pos2(tx, ty), txt(name, 13.0, W::Semibold, p.text).lh(17.0));
            ty += 17.0;
            if let Some(m) = &meta {
                text_at(ui, pos2(tx, ty + 2.0), txt(m, 11.0, W::Regular, p.text2).lh(15.0));
                ty += 17.0;
            }
            text_at(ui, pos2(tx, ty), txt(&count, 11.0, W::Regular, p.text2).lh(15.0));
            ty += 15.0;
            text_at(ui, pos2(tx, ty + 2.0), txt("#trusted", 11.0, W::Regular, p.accent_text).lh(15.0));
            if check {
                acts.push(if *is_dns { EdAct::ToggleFilters } else { EdAct::ToggleUser });
            } else if resp.clicked() {
                acts.push(if *is_dns { EdAct::SelectDns } else { EdAct::SelectUser });
            }
            y = fr.bottom();
        }
        // .fe-footer
        let fr = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 48.0), inner.max);
        hline(ui, fr.left(), fr.right(), fr.top(), p.line2);
        let by = fr.center().y - 18.0 + 0.5;
        if fe_icon_btn(ui, &p, pos2(fr.left() + 8.0, by), "plus", "Add rule", Id::new("dns-fe-add")) {
            acts.push(EdAct::Create);
        }
        if fe_icon_btn(ui, &p, pos2(fr.left() + 48.0, by), "settings2", "Settings", Id::new("dns-fe-settings")) {
            acts.push(EdAct::Toast("DNS filter settings"));
        }
    }

    // ---- right pane ----
    let inner = right.shrink(1.0);
    {
        let ui = &mut *page.ui;
        frame(ui, right, 14.0, p.bg, p.line2);
        // .fe-search-rule
        let sr = Rect::from_min_size(inner.min, vec2(inner.width(), 60.0));
        hline(ui, sr.left(), sr.right(), sr.bottom() - 1.0, p.line2);
        icon(ui, "search", pos2(sr.left() + 20.0 + 9.5, sr.center().y), 19.0, p.accent_text);
        let mut rq = st(|s| std::mem::take(&mut s.rule_query));
        let changed = plain_input(ui, &p, Rect::from_min_max(pos2(sr.left() + 53.0, sr.top()), pos2(sr.right() - 20.0 - 28.0 - 14.0, sr.bottom())), &mut rq, "Search rule", 14.0, Id::new("dns-rule-search-ed")).changed();
        st(|s| {
            s.rule_query = rq;
            if changed && s.selected_dns {
                s.reload_at = Some(now + 0.35);
            }
        });
        let xr = Rect::from_min_size(pos2(sr.right() - 20.0 - 28.0, sr.center().y - 14.0), vec2(28.0, 28.0));
        let xid = Id::new("dns-fe-close");
        let xresp = hit(ui, xr, xid);
        let xh = anim::hover(&ctx, xid, xresp.hovered(), 0.15);
        if xh > 0.01 {
            frame(ui, xr, 7.0, crate::theme::fade(p.s2, xh), crate::theme::fade(p.line2, xh));
        }
        // The web svg: 19 px (a 9.5 px cross), accent text colour.
        icon(ui, "close", xr.center(), 19.0, mix(Color32::WHITE, p.accent_text, xh));
        if xresp.on_hover_text("Close DNS filter editor").clicked() {
            acts.push(EdAct::Close);
        }
        // .fe-rules-head
        let hr = Rect::from_min_size(pos2(inner.left(), sr.bottom()), vec2(inner.width(), 50.0));
        text_mid(ui, hr.left() + 22.0, hr.center().y, txt("Filtering rules", 14.0, W::Regular, p.text));
        let syn = txt("Filtering rules syntax", 13.0, W::Regular, p.accent_text);
        let sw = text_size(ui, &syn).x;
        if inline_link(ui, &p, pos2(hr.right() - 22.0 - sw, hr.center().y - 10.0), "Filtering rules syntax", 13.0, Id::new("dns-fe-syntax")) {
            acts.push(EdAct::Syntax);
        }
        // .fe-toolbar
        let tr = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 48.0), inner.max);
        hline(ui, tr.left(), tr.right(), tr.top(), p.line2);
        let by = tr.center().y - 18.0 + 0.5;
        let mut x = tr.left() + 8.0;
        if fe_icon_btn(ui, &p, pos2(x, by), "plus", "Add rule", Id::new("dns-tb-add")) {
            acts.push(EdAct::Create);
        }
        x += 40.0;
        if fe_icon_btn(ui, &p, pos2(x, by), "minus", "Remove rule", Id::new("dns-tb-remove")) {
            acts.push(EdAct::Toast("Select a user rule to remove it."));
        }
        x += 40.0 + 4.0;
        fill(ui, Rect::from_min_size(pos2(x - 2.0, tr.center().y - 13.0), vec2(1.0, 26.0)), 0.0, p.s3);
        x += 1.0 + 4.0 + 2.0 - 2.0;
        if fe_icon_btn(ui, &p, pos2(x, by), "settings2", "Settings", Id::new("dns-tb-settings")) {
            acts.push(EdAct::Toast("DNS rule editor settings"));
        }
        x += 40.0;
        if fe_icon_btn(ui, &p, pos2(x, by), "pencil", "Edit rule", Id::new("dns-tb-edit")) {
            acts.push(EdAct::Create);
        }
    }
    // Body between the head and the toolbar.
    let body = Rect::from_min_max(pos2(inner.left(), inner.top() + 110.0), pos2(inner.right(), inner.bottom() - 48.0));
    editor_body(app, page.ui, &p, body, &mut acts);

    page.y = page.top;

    for a in acts {
        match a {
            EdAct::SelectUser => st(|s| {
                s.selected_dns = false;
                s.adding = false;
            }),
            EdAct::SelectDns => {
                st(|s| {
                    s.selected_dns = true;
                    s.adding = false;
                });
                load_rules(app, &ctx, false);
            }
            EdAct::ToggleUser => {
                app.s.dns.user_rules_enabled = !app.s.dns.user_rules_enabled;
                app.persist();
                app.configure();
            }
            EdAct::ToggleFilters => {
                app.s.dns.filters = !app.s.dns.filters;
                app.persist();
                app.configure();
            }
            EdAct::Create => create_dns_rule(app),
            EdAct::Import => import_dns_rules(app, &ctx),
            EdAct::Toast(m) => app.notify(m),
            EdAct::Close => app.go("protection/dns"),
            EdAct::Syntax => app.custom_dialog("Filtering rules syntax", 440.0, crate::screens::protection::filtering_syntax_dialog),
            EdAct::SaveInline => {
                let v = st(|s| s.inline.clone());
                add_dns_rule(app, &v);
            }
            EdAct::Delete(i) => delete_dns_rule(app, i),
            EdAct::More => load_rules(app, &ctx, true),
        }
    }
}

fn editor_body(app: &mut App, ui: &mut Ui, p: &Palette, body: Rect, acts: &mut Vec<EdAct>) {
    let (selected_dns, adding) = st(|s| (s.selected_dns, s.adding));
    let user_count = app.s.dns_rules.len();
    if !selected_dns && user_count == 0 && !adding {
        // .fe-empty with the illustration and two buttons.
        let cx = body.center().x;
        paint_illustration(ui, Rect::from_center_size(pos2(cx, body.top() + 48.0 + 90.0), vec2(180.0, 180.0)));
        let t = txt("There are no DNS user rules yet", 14.0, W::Regular, p.text2);
        let w = text_size(ui, &t).x;
        let ty = body.top() + 48.0 + 180.0 + 6.0;
        text_at(ui, pos2(cx - w / 2.0, ty), t);
        let by = ty + 20.3 + 26.0;
        let b1 = Rect::from_min_size(pos2(cx - 15.0 - 196.0, by), vec2(196.0, 36.0));
        let b2 = Rect::from_min_size(pos2(cx + 15.0, by), vec2(196.0, 36.0));
        if button_at(ui, p, b1, "Add a rule", None, Kind::Primary, true, Id::new("dns-fe-empty-add")).clicked() {
            acts.push(EdAct::Create);
        }
        if button_at(ui, p, b2, "Import rules", None, Kind::Primary, true, Id::new("dns-fe-empty-import")).clicked() {
            acts.push(EdAct::Import);
        }
        return;
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
    child.set_clip_rect(body.intersect(ui.clip_rect()));
    egui::ScrollArea::vertical().id_salt("dns-fe-rules").auto_shrink([false, false]).show(&mut child, |ui| {
        let origin = ui.max_rect().min;
        let w = body.width();
        let mut y = origin.y;
        let visible = ui.clip_rect();
        if selected_dns {
            let view = st(|s| s.view.clone()).unwrap_or(RuleView { loading: true, ..Default::default() });
            if view.loading || !view.error.is_empty() {
                let msg = if view.loading { "Loading rules…".to_string() } else { view.error.clone() };
                text_at(ui, pos2(origin.x + 18.0, y + 22.0), txt(&msg, 13.0, W::Regular, p.text2));
                y += 22.0 + 18.0 + 22.0;
            } else {
                y += 4.0;
                let x = origin.x + 18.0;
                let rw = w - 36.0;
                for line in &view.lines {
                    let comment = line.starts_with('!');
                    let h = if comment { 33.0 } else { 38.0 };
                    let r = Rect::from_min_size(pos2(x, y), vec2(rw, h));
                    if r.intersects(visible) {
                        hline(ui, r.left(), r.right(), r.bottom() - 1.0, p.line);
                        if comment {
                            text_clip(ui, r.left() + 12.0, r.center().y + 3.0, rw - 24.0, txt(line, 13.0, W::Mono, p.text2));
                        } else {
                            rule_check(ui, p, pos2(r.left(), r.center().y - 9.0));
                            text_clip(ui, r.left() + 29.0, r.center().y + 3.0, rw - 29.0, txt(line, 13.0, W::Mono, p.text));
                        }
                    }
                    y += h;
                }
                if view.next < view.total {
                    let r = Rect::from_min_size(pos2(x, y), vec2(rw, 41.0));
                    let id = Id::new("dns-fe-more");
                    let resp = hit(ui, r, id);
                    let t = txt("Show more rules", 13.0, W::Regular, p.accent_text);
                    let s = text_mid(ui, r.left() + 12.0, r.center().y, t);
                    if resp.hovered() {
                        hline(ui, r.left() + 12.0, r.left() + 12.0 + s.x, r.center().y + 8.0, p.accent_text);
                    }
                    if resp.clicked() {
                        acts.push(EdAct::More);
                    }
                    y += 41.0;
                }
                let count = format!("Showing {} of {} rules", group_thousands(view.lines.len()), group_thousands(view.total));
                text_at(ui, pos2(x + 12.0, y + 10.0), txt(&count, 11.0, W::Regular, p.text2));
                y += 39.9 + 12.0;
            }
        } else {
            if adding {
                // .rule-edit-row
                let r = Rect::from_min_size(pos2(origin.x, y), vec2(w, 59.0));
                hline(ui, r.left(), r.right(), r.bottom() - 1.0, p.line);
                if fe_check(ui, p, pos2(r.left() + 18.0, r.center().y - 8.5), true, p.accent_contrast, Some(Id::new("dns-inline-save"))) {
                    acts.push(EdAct::SaveInline);
                }
                let ir = Rect::from_min_max(pos2(r.left() + 47.0, r.top() + 10.0), pos2(r.right() - 18.0, r.bottom() - 11.0));
                let (mut v, focus) = st(|s| (std::mem::take(&mut s.inline), std::mem::take(&mut s.focus)));
                let resp = text_input_ex(ui, p, ir, &mut v, "Enter a DNS rule, e.g. ||ads.example.com^", Id::new("dns-inline-input"), true, false);
                if focus {
                    resp.request_focus();
                }
                if enter_pressed(ui, &resp) {
                    acts.push(EdAct::SaveInline);
                }
                st(|s| s.inline = v);
                y += 59.0;
            }
            if user_count > 0 {
                let q = st(|s| s.rule_query.to_lowercase());
                let rules: Vec<(usize, String)> = app.s.dns_rules.iter().enumerate().filter(|(_, r)| q.is_empty() || r.to_lowercase().contains(&q)).map(|(i, r)| (i, r.clone())).collect();
                if rules.is_empty() {
                    text_at(ui, pos2(origin.x + 18.0, y + 22.0), txt("No rules match that search.", 13.0, W::Regular, p.text2));
                    y += 62.0;
                } else {
                    y += 4.0;
                    let x = origin.x + 18.0;
                    let rw = w - 36.0;
                    for (i, rule) in &rules {
                        let r = Rect::from_min_size(pos2(x, y), vec2(rw, 38.0));
                        if r.intersects(visible) {
                            hline(ui, r.left(), r.right(), r.bottom() - 1.0, p.line);
                            rule_check(ui, p, pos2(r.left(), r.center().y - 9.0));
                            // Consolas: +3 px vs text_mid (measured).
                            text_clip(ui, r.left() + 29.0, r.center().y + 3.0, rw - 29.0 - 36.0, txt(rule, 13.0, W::Mono, p.text));
                            let dr = Rect::from_min_size(pos2(r.right() - 24.0, r.center().y - 12.0), vec2(24.0, 24.0));
                            if del_button(ui, p, dr, Id::new(("dns-fe-del", *i))) {
                                acts.push(EdAct::Delete(*i));
                            }
                        }
                        y += 38.0;
                    }
                    y += 12.0;
                }
            }
        }
        ui.advance_cursor_after_rect(Rect::from_min_size(origin, vec2(w, (y - origin.y).max(1.0))));
    });
}

/// `toLocaleString("en-US")` for counts.
fn group_thousands(n: usize) -> String {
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
// Open-file dialog for "Import rules" (the web build's <input type=file>).
// ---------------------------------------------------------------------------

fn pick_text_file(owner: isize) -> Option<std::path::PathBuf> {
    crate::filedlg::run(owner, "Import rules", "Text files (*.txt)\0*.txt\0All files (*.*)\0*.*", "", false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_web_crypto() {
        // crypto.subtle.digest("SHA-256", "abc")
        assert_eq!(password_digest("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn fallback_digest_is_stable() {
        assert_eq!(fallback_digest("").len(), 16);
        assert_eq!(fallback_digest(""), "811c9dc501000193");
        // Values computed with parental.js in Node.
        assert_eq!(fallback_digest("0011aabb:pässwörd✓"), "7c9ab60933896772");
        assert_eq!(password_digest("0011aabb:pässwörd✓"), "1450f356ee8fb906e7f9935fa92aaeb384f95fa9c871bc9346b3cf6167567a72");
    }

    #[test]
    fn websites_normalize_like_the_web_ui() {
        assert_eq!(normalize_website("https://www.Example.com/path?q=1"), "example.com");
        assert_eq!(normalize_website("example.com:8080"), "example.com");
        assert_eq!(normalize_website("  sub.site.org  "), "sub.site.org");
        assert_eq!(normalize_website("user@host.net/x"), "host.net");
        assert_eq!(normalize_website(""), "");
    }

    #[test]
    fn thousands() {
        assert_eq!(group_thousands(202102), "202,102");
        assert_eq!(group_thousands(400), "400");
    }
}
