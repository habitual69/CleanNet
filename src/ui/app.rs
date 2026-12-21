//! The application: state, the protection flow (startBlocking /
//! configureBlocker in app.js), the frame loop and the overlays.

use crate::backend::{self, Backend, Config, Job, Msg};
use crate::state::Settings;
use crate::theme::{self, Palette};
use crate::tray::{Tray, TrayCmd};
use crate::{shell, win};
use cleannet::blocker;
use eframe::egui::{self, Color32};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

#[derive(Clone, Copy, Default)]
pub struct Sample {
    pub blocked: u64,
    pub other: u64,
}

pub struct Toast {
    pub text: String,
    pub at: f64,
}

#[derive(Clone)]
pub enum ModalAct {
    Close,
    Go(String),
    Run(std::sync::Arc<dyn Fn(&mut App)>),
}

pub fn btn(label: &str, kind: crate::widgets::Kind, act: ModalAct) -> ModalButton {
    ModalButton { label: label.into(), kind, act }
}

/// Wrap a closure as a dialog/menu action.
pub fn run(f: impl Fn(&mut App) + 'static) -> ModalAct {
    ModalAct::Run(std::sync::Arc::new(f))
}

pub struct ModalButton {
    pub label: String,
    pub kind: crate::widgets::Kind,
    pub act: ModalAct,
}

pub enum ModalBody {
    /// Free-form content drawn by `draw` under the title (it draws its own
    /// action buttons, e.g. with `widgets::actions_row`). Keep drafts in
    /// egui temp data (`ctx.data_mut`).
    Custom { width: f32, draw: fn(&mut App, &mut egui::Ui) },
    Text(Vec<String>),
    Lines(Vec<(String, String)>),
}

/// The `.modal` variants of the web UI (class on the dialog box).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DialogStyle {
    /// `bg` instead of `s1` for the box.
    pub dark: bool,
    pub border: bool,
    pub radius: f32,
    pub pad_x: f32,
    pub pad_top: f32,
    pub title_size: f32,
    pub title_lh: f32,
    /// Space between the title line box and the content.
    pub gap: f32,
    /// Title position (x, y) from the box corner when it differs from the
    /// content padding (`.add-filters`).
    pub title_at: Option<(f32, f32)>,
    /// `.modal-x` inset from the right and top edges.
    pub close_inset: (f32, f32),
    /// `.modal.assistant` close: a borderless 32 px round button with ✕.
    pub close_round: bool,
    /// CSS bottom padding (inside the border).
    pub pad_bottom: f32,
}

impl DialogStyle {
    /// `.modal`: s1, line2 border, r12, padding 22/24/18, 18/650 title.
    pub const GENERIC: DialogStyle = DialogStyle { dark: false, border: true, radius: 12.0, pad_x: 24.0, pad_top: 22.0, title_size: 18.0, title_lh: 24.0, gap: 10.0, pad_bottom: 18.0, title_at: None, close_inset: (15.0, 13.0), close_round: false };
    /// `.modal.assistant`: bg, no border, r8, padding 24/28/22, 24/700 title.
    pub const ASSISTANT: DialogStyle = DialogStyle { dark: true, border: false, radius: 8.0, pad_x: 28.0, pad_top: 24.0, title_size: 24.0, title_lh: 30.0, gap: 14.0, pad_bottom: 22.0, title_at: None, close_inset: (18.0, 16.0), close_round: true };
    /// `.modal.custom-server`: s1, r10, padding 30/32/32, 24/700 title, 26 gap.
    pub const CUSTOM_SERVER: DialogStyle = DialogStyle { dark: false, border: true, radius: 10.0, pad_x: 32.0, pad_top: 30.0, title_size: 24.0, title_lh: 30.0, gap: 26.0, pad_bottom: 32.0, title_at: None, close_inset: (15.0, 13.0), close_round: false };
    /// `.modal.script-editor`: bg, line2 border, 24/700 title, 18 gap.
    pub const SCRIPT_EDITOR: DialogStyle = DialogStyle { dark: true, border: true, radius: 12.0, pad_x: 24.0, pad_top: 22.0, title_size: 24.0, title_lh: 30.0, gap: 12.0, pad_bottom: 18.0, title_at: None, close_inset: (15.0, 13.0), close_round: false };
    /// `.modal.add-filters`: no padding; title at 22/18, close at 14/14.
    pub const ADD_FILTERS: DialogStyle = DialogStyle { title_at: Some((22.0, 18.0)), close_inset: (14.0, 14.0), ..DialogStyle::GENERIC };
}

pub struct Modal {
    pub title: String,
    pub body: ModalBody,
    pub buttons: Vec<ModalButton>,
    pub close_x: bool,
    pub opened: f64,
    pub style: DialogStyle,
}

pub struct MenuItem {
    pub label: String,
    pub icon: Option<&'static str>,
    pub checked: bool,
    pub danger: bool,
    pub sep: bool,
    pub act: ModalAct,
}

#[allow(dead_code)]
impl MenuItem {
    pub fn new(label: &str, act: ModalAct) -> MenuItem {
        MenuItem { label: label.into(), icon: None, checked: false, danger: false, sep: false, act }
    }
    pub fn icon(mut self, i: &'static str) -> Self {
        self.icon = Some(i);
        self
    }
    pub fn checked(mut self, c: bool) -> Self {
        self.checked = c;
        self
    }
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    pub fn sep() -> MenuItem {
        MenuItem { label: String::new(), icon: None, checked: false, danger: false, sep: true, act: ModalAct::Close }
    }
}

pub struct Menu {
    pub anchor: egui::Rect,
    pub width: f32,
    pub items: Vec<MenuItem>,
    pub opened: f64,
}

/// Scripted input for screenshot mode: `--click x,y`, `--type text`,
/// `--key Enter|Escape|Tab` steps, run in order before the capture.
#[derive(Clone, Debug)]
pub enum Step {
    Click(f32, f32),
    Type(String),
    Key(egui::Key),
    /// A file dropped on the window.
    Drop(std::path::PathBuf),
    /// Open a dialog by name (`screens::open_named`).
    Dialog(String),
    /// Mouse wheel at (x, y) by `dy` points (negative scrolls down).
    Scroll(f32, f32, f32),
}

pub struct Shot {
    pub path: PathBuf,
    pub frames: u32,
    pub requested: bool,
    pub steps: Vec<Step>,
}

pub struct App {
    pub s: Settings,
    pub p: Palette,
    pub backend: Backend,
    tray: Option<Tray>,
    pub live: Option<blocker::Status>,
    pub history: VecDeque<Sample>,
    last_totals: Option<(u64, u64)>,
    last_sample_ms: u128,
    pub sample_count: u64,
    pub sample_time: f64,
    pub starting: bool,
    pub blocking_error: Option<String>,
    pub screen: String,
    pub return_screen: String,
    fe_prev_hidden: bool,
    pub screen_start: f64,
    last_screen: String,
    pub modal: Option<Modal>,
    pub toast: Option<Toast>,
    pub menu: Option<Menu>,
    pub search: String,
    pub search_focus: bool,
    pub version: String,
    pub ca_info: Option<cleannet::certs::CaInfo>,
    pub windows_user: String,
    /// Parental lists: domains loaded per list id, downloads in flight, and
    /// when a failed download may be retried.
    pub parental_counts: HashMap<String, usize>,
    pub parental_downloading: std::collections::HashSet<String>,
    parental_retry_at: HashMap<String, std::time::Instant>,
    pub launch_at_startup: bool,
    pub shot: Option<Shot>,
    pub demo: bool,
    dark: (bool, f64),
    pub ticks: HashMap<&'static str, (String, f64)>,
    frame_style_dark: Option<bool>,
    pub dns_error: Option<String>,
    scripts_downloading: Vec<String>,
    pub busy: HashMap<String, bool>,
    /// `ctx.input(|i| i.time)` for this frame.
    pub time: f64,
}

pub struct Launch {
    pub screenshot: Option<PathBuf>,
    pub screen: Option<String>,
    pub theme: Option<String>,
    pub collapsed: bool,
    pub demo: bool,
    pub protection_off: bool,
    pub steps: Vec<Step>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, launch: Launch) -> App {
        theme::install_fonts(&cc.egui_ctx);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        #[cfg(windows)]
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(h) = cc.window_handle() {
                if let RawWindowHandle::Win32(w) = h.as_raw() {
                    win::set_hwnd(w.hwnd.get());
                }
            }
        }
        let shot_mode = launch.screenshot.is_some();
        // Screenshot mode may seed content (CLEANNET_SEED: a JSON file with
        // `settings`, `recent`, `apps`, `topDomains`, `statsApp`) for parity
        // checks of data-heavy screens; the real app never reads it.
        let seed: Option<serde_json::Value> = if shot_mode {
            std::env::var_os("CLEANNET_SEED").and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok())
        } else {
            None
        };
        let mut s = if shot_mode {
            Settings::from_json(&seed.as_ref().and_then(|v| v.get("settings")).map(|v| v.to_string()).unwrap_or_else(|| "{}".into()))
        } else {
            Settings::load()
        };
        if shot_mode {
            s.protection = !launch.protection_off;
        }
        if let Some(t) = &launch.theme {
            s.settings.theme = t.clone();
        }
        if launch.collapsed {
            s.sidebar_hidden = true;
        }
        let backend = Backend::start(cc.egui_ctx.clone(), !shot_mode);
        let dark = s.dark();
        let p = Palette::new(dark, &s.settings.accent);
        let mut app = App {
            p,
            backend,
            tray: None,
            live: None,
            history: VecDeque::new(),
            last_totals: None,
            last_sample_ms: 0,
            sample_count: 0,
            sample_time: 0.0,
            starting: false,
            blocking_error: None,
            screen: "home".into(),
            return_screen: "settings".into(),
            fe_prev_hidden: false,
            screen_start: -10.0,
            last_screen: String::new(),
            modal: None,
            toast: None,
            menu: None,
            search: String::new(),
            search_focus: false,
            version: env!("CARGO_PKG_VERSION").to_string(),
            ca_info: None,
            windows_user: String::new(),
            parental_counts: HashMap::new(),
            parental_downloading: Default::default(),
            parental_retry_at: HashMap::new(),
            launch_at_startup: false,
            shot: launch.screenshot.map(|path| Shot { path, frames: 0, requested: false, steps: launch.steps.clone() }),
            demo: launch.demo,
            dark: (dark, 0.0),
            ticks: HashMap::new(),
            frame_style_dark: None,
            dns_error: None,
            scripts_downloading: Vec::new(),
            busy: HashMap::new(),
            time: 0.0,
            s,
        };
        if let Some(screen) = launch.screen {
            if screen == "filter-editor" || screen == "protection/dns/editor" {
                app.return_screen = "settings/app".into();
                app.s.sidebar_hidden = true;
            }
            app.screen = screen;
        }
        app.last_screen = app.screen.clone();
        if app.demo {
            app.load_demo();
        }
        if let Some(seed) = &seed {
            app.apply_seed(&cc.egui_ctx, seed);
        }
        if !shot_mode {
            crate::screens::migrate_legacy_password(&mut app);
        }
        if !shot_mode {
            app.tray = Tray::create(&cc.egui_ctx, app.backend.tx.clone());
            win::listen_for_show(cc.egui_ctx.clone());
            app.backend.send(Job::Advanced {
                java: app.s.advanced.block_java,
                flash: app.s.advanced.block_flash,
                har: app.s.advanced.capture_har,
            });
            app.launch_at_startup = cleannet::system::launch_at_startup();
            if app.s.settings.launch != app.launch_at_startup {
                app.s.settings.launch = app.launch_at_startup;
            }
            app.windows_user = cleannet::system::windows_user();
            app.backend.call(cleannet::certs::ca_info, |app, info| app.ca_info = Some(info));
            if app.s.protection {
                app.start_blocking();
            } else {
                app.live = Some(blocker::status());
                app.configure();
            }
            app.persist();
            // Keep filter lists fresh (the Tauri build's hourly updater).
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_secs(30));
                loop {
                    blocker::auto_update_filters();
                    std::thread::sleep(std::time::Duration::from_secs(3600));
                }
            });
        }
        app
    }

    // ---- dialog / menu helpers ----

    /// A text dialog (`state.modal = {title, bodyHtml, actions}`).
    pub fn dialog(&mut self, title: &str, paras: &[&str], buttons: Vec<ModalButton>) {
        self.modal = Some(Modal {
            title: title.into(),
            body: ModalBody::Text(paras.iter().map(|s| s.to_string()).collect()),
            buttons,
            close_x: false,
            opened: self.time,
            style: DialogStyle::GENERIC,
        });
    }

    /// A dialog with custom content (`draw` is called every frame).
    pub fn custom_dialog(&mut self, title: &str, width: f32, draw: fn(&mut App, &mut egui::Ui)) {
        self.custom_dialog_styled(title, width, DialogStyle::GENERIC, draw);
    }

    /// A custom dialog with one of the web's `.modal.<class>` variants.
    /// A custom dialog without the corner ×, as the web's modals that are
    /// opened without `close: true`.
    pub fn custom_dialog_plain(&mut self, title: &str, width: f32, draw: fn(&mut App, &mut egui::Ui)) {
        self.custom_dialog(title, width, draw);
        if let Some(m) = self.modal.as_mut() {
            m.close_x = false;
        }
    }

    pub fn custom_dialog_styled(&mut self, title: &str, width: f32, style: DialogStyle, draw: fn(&mut App, &mut egui::Ui)) {
        self.modal = Some(Modal { title: title.into(), body: ModalBody::Custom { width, draw }, buttons: Vec::new(), close_x: true, opened: self.time, style });
    }

    /// Yes/no confirmation; `on_yes` runs when the primary button is pressed.
    pub fn confirm(&mut self, title: &str, text: &str, yes: &str, danger: bool, on_yes: impl Fn(&mut App) + 'static) {
        self.dialog(
            title,
            &[text],
            vec![
                btn("Cancel", crate::widgets::Kind::Secondary, ModalAct::Close),
                btn(yes, if danger { crate::widgets::Kind::Danger } else { crate::widgets::Kind::Primary }, run(on_yes)),
            ],
        );
    }

    pub fn close_modal(&mut self) {
        self.modal = None;
    }

    /// `openMenu(anchor, items, width)`: a context menu under `anchor`.
    pub fn open_menu(&mut self, anchor: egui::Rect, width: f32, items: Vec<MenuItem>) {
        self.menu = Some(Menu { anchor, width, items, opened: self.time });
    }

    /// Show a toast without a context (shown next frame).
    pub fn notify(&self, text: impl Into<String>) {
        let _ = self.backend.tx.send(Msg::Toast(text.into()));
    }

    /// The preview's still data set (scratchpad mock.js), for screenshots.
    fn load_demo(&mut self) {
        self.history = (0..60)
            .map(|i| {
                let i = i as f32;
                let r = 6.0 + (14.0 * (i / 6.0).sin().abs()).round() + if (i as i32) % 13 == 0 { 28.0 } else { 0.0 };
                let b = (r * (0.05 + 0.12 * (i / 8.0).cos().abs())).round();
                Sample { blocked: b as u64, other: (r - b) as u64 }
            })
            .collect();
        self.live = Some(blocker::Status {
            running: false,
            port: 49037,
            ads: 80,
            trackers: 44,
            annoyances: 22,
            dns: 0,
            requests: 1800,
            recent: Vec::new(),
            apps: Vec::new(),
            top_domains: Vec::new(),
            https_filtering: true,
            https_decrypt: true,
            ca_installed: false,
            system_proxy: true,
            ad_blocking: true,
            domain_count: 0,
            security_count: 0,
            error: None,
            driver: String::new(),
        });
    }

    /// See `CLEANNET_SEED` in `new`. `recent[].age` is seconds before now.
    fn apply_seed(&mut self, ctx: &egui::Context, seed: &serde_json::Value) {
        use serde_json::from_value;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let Some(live) = self.live.as_mut() else { return };
        if let Some(list) = seed.get("recent").and_then(|v| v.as_array()) {
            live.recent = list
                .iter()
                .map(|r| blocker::Activity {
                    domain: r["domain"].as_str().unwrap_or_default().into(),
                    category: r["category"].as_str().unwrap_or_default().into(),
                    app: r["app"].as_str().unwrap_or_default().into(),
                    at: now.saturating_sub(r["age"].as_u64().unwrap_or(0)),
                })
                .collect();
        }
        if let Some(v) = seed.get("apps") {
            live.apps = from_value(v.clone()).unwrap_or_default();
        }
        if let Some(v) = seed.get("topDomains") {
            live.top_domains = from_value(v.clone()).unwrap_or_default();
        }
        if let Some(name) = seed.get("statsApp").and_then(|v| v.as_str()) {
            crate::screens::settings::seed_stats_app(ctx, name);
        }
    }

    pub fn shot_mode(&self) -> bool {
        self.shot.is_some()
    }

    pub fn persist(&self) {
        if !self.shot_mode() {
            self.s.save();
        }
    }

    pub fn toast(&mut self, ctx: &egui::Context, text: impl Into<String>) {
        self.toast = Some(Toast { text: text.into(), at: ctx.input(|i| i.time) });
    }

    pub fn is_fe(screen: &str) -> bool {
        screen == "filter-editor" || screen == "protection/dns/editor"
    }

    /// `go()`: change screen (the filter editor hides the rail).
    pub fn go(&mut self, screen: &str) {
        let was = Self::is_fe(&self.screen);
        let will = Self::is_fe(screen);
        if will && !was {
            self.return_screen = self.screen.clone();
            self.fe_prev_hidden = self.s.sidebar_hidden;
            self.s.sidebar_hidden = true;
        } else if was && !will {
            self.s.sidebar_hidden = self.fe_prev_hidden;
        }
        self.screen = screen.to_string();
        self.menu = None;
        self.modal = None;
        self.persist();
    }

    /// The "back" action: the parent of the current screen.
    pub fn back(&mut self) {
        let target = match self.screen.as_str() {
            "filter-editor" => self.return_screen.clone(),
            "protection/dns/editor" => "protection/dns".into(),
            s => match s {
                "settings/app" => "settings",
                "settings/network" => "settings/app",
                "settings/network/https" => "settings/network",
                "settings/advanced" => "settings/app",
                "protection/tracking" => "protection",
                "protection/tracking/custom" => "protection/tracking",
                "protection/adblocking" => "protection",
                "protection/adblocking/rules" => "protection/adblocking",
                "protection/adblocking/rules/create" => "protection/adblocking/rules",
                "protection/adblocking/language" => "protection/adblocking",
                "protection/annoyances" => "protection",
                "protection/parental" => "protection",
                "protection/parental/allowlist" | "protection/parental/blocklist" | "protection/parental/users" | "protection/parental/services" | "protection/parental/categories" | "protection/parental/recreation" => "protection/parental",
                "protection/dns" => "protection",
                "protection/dns/server" => "protection/dns",
                "protection/dns/server/detail" => "protection/dns/server",
                "protection/dns/rules" => "protection/dns",
                "protection/browsing" | "protection/extensions" => "protection",
                "stats-app" => "statistics",
                "settings/support" | "settings/about" => "settings",
                _ => "settings",
            }
            .into(),
        };
        let target = if target.is_empty() { "settings/app".to_string() } else { target };
        self.go(&target);
    }

    // ---- protection flow ----

    pub fn configure(&mut self) {
        if self.shot_mode() {
            return;
        }
        self.backend.send(Job::Configure(Box::new(Config::from(&self.s))));
    }

    /// Fetch (or refresh) one of Parental control's lists in the
    /// background, then reload the rules. A failed download is retried after
    /// an hour; the built-in domains keep working meanwhile.
    fn download_parental_list(&mut self, ctx: &egui::Context, id: String) {
        let Some(url) = crate::catalog::list_url(&id) else { return };
        if self.parental_downloading.contains(&id) || self.parental_retry_at.get(&id).is_some_and(|t| *t > std::time::Instant::now()) {
            return;
        }
        self.parental_downloading.insert(id.clone());
        let fid = id.clone();
        self.backend.spawn(
            ctx,
            move || blocker::download_filter(&fid, url),
            move |app, r| {
                app.parental_downloading.remove(&id);
                match r {
                    Ok(_) => {
                        app.parental_retry_at.remove(&id);
                        app.configure();
                    }
                    Err(e) => {
                        app.parental_retry_at.insert(id, std::time::Instant::now() + std::time::Duration::from_secs(3600));
                        app.notify(format!("Parental control list not downloaded: {e}"));
                    }
                }
            },
        );
    }

    pub fn push_flags(&mut self) {
        if !self.shot_mode() {
            self.backend.send(Job::Flags(backend::module_flags(&self.s)));
        }
    }

    pub fn push_dns(&mut self) {
        if !self.shot_mode() {
            self.backend.send(Job::Dns(backend::dns_choice(&self.s)));
        }
    }

    pub fn start_blocking(&mut self) {
        if self.shot_mode() {
            return;
        }
        self.starting = true;
        self.configure();
        self.backend.send(Job::Start { port: if self.s.network.port == 0 { 49037 } else { self.s.network.port }, system: self.s.network.use_system_proxy });
    }

    pub fn stop_blocking(&mut self) {
        if !self.shot_mode() {
            self.backend.send(Job::Stop);
        }
    }

    /// Parental control's "Block bypass methods" with a password: quitting,
    /// turning protection off and removing the system proxy need it.
    pub fn bypass_guarded(&self) -> bool {
        let p = &self.s.parental;
        self.s.module_on("parental") && p.block_bypass && p.password_protected && !p.password_hash.is_empty()
    }

    /// Run `action`, after the Parental control password when bypass
    /// blocking guards it (the window comes forward to ask).
    pub fn guard(&mut self, action: impl Fn(&mut App) + 'static) {
        if self.bypass_guarded() {
            win::show_window();
            crate::screens::ask_password(self, "Parental control password", std::rc::Rc::new(action));
        } else {
            action(self);
        }
    }

    pub fn toggle_protection(&mut self) {
        if self.s.protection && self.bypass_guarded() {
            self.guard(|app| app.toggle_protection_now());
        } else {
            self.toggle_protection_now();
        }
    }

    fn toggle_protection_now(&mut self) {
        self.s.protection = !self.s.protection;
        crate::trace(format!("toggle_protection -> {}", self.s.protection));
        self.persist();
        if self.s.protection {
            self.start_blocking();
        } else {
            self.stop_blocking();
        }
    }

    pub fn toggle_module(&mut self, id: &str) {
        let on = !self.s.module_on(id);
        self.s.set_module(id, on);
        self.persist();
        self.push_flags();
        match id {
            "parental" => self.configure(),
            "dns" => self.push_dns(),
            "extensions" => self.configure(),
            "tracking" => self.configure(),
            _ => {}
        }
    }

    fn handle(&mut self, ctx: &egui::Context, msg: Msg) {
        match msg {
            Msg::Status(st) => {
                if !self.starting {
                    self.s.network.port = if st.port != 0 { st.port } else { self.s.network.port };
                }
                self.live = Some(st);
            }
            Msg::Started(r) => {
                self.starting = false;
                match r {
                    Ok(st) => {
                        if st.port != 0 {
                            self.s.network.port = st.port;
                        }
                        self.blocking_error = st.error.clone();
                        if !st.running {
                            self.s.protection = false;
                            self.blocking_error = Some("The local proxy did not start.".into());
                        }
                        self.live = Some(st);
                    }
                    Err(e) => {
                        self.s.protection = false;
                        self.blocking_error = Some(e.clone());
                        self.toast(ctx, format!("Protection could not start: {e}"));
                    }
                }
                self.persist();
            }
            Msg::Configured { status, dns_error, missing_scripts, running_scripts, parental_lists, stale_lists } => {
                self.parental_counts = parental_lists.into_iter().filter_map(|(id, r)| r.ok().map(|n| (id, n))).collect();
                for id in stale_lists {
                    self.download_parental_list(ctx, id);
                }
                crate::screens::protection::set_userscript_status(running_scripts, missing_scripts.len());
                match status {
                    Ok(st) => {
                        if st.error.is_some() {
                            self.blocking_error = st.error.clone();
                        } else if !self.starting {
                            self.blocking_error = None;
                        }
                        self.live = Some(st);
                    }
                    Err(e) => self.blocking_error = Some(e),
                }
                if let Some(e) = dns_error {
                    self.toast(ctx, format!("DNS server not applied: {e}"));
                    self.dns_error = Some(e);
                } else {
                    self.dns_error = None;
                }
                self.download_missing_scripts(missing_scripts);
            }
            Msg::DnsApplied(r) => match r {
                Ok(_) => self.dns_error = None,
                Err(e) => {
                    self.toast(ctx, format!("DNS server not applied: {e}"));
                    self.dns_error = Some(e);
                }
            },
            Msg::SystemProxy(r) => match r {
                Ok(st) => {
                    let on = st.system_proxy;
                    self.live = Some(st);
                    self.toast(ctx, if on { "System proxy enabled." } else { "System proxy disabled. The local proxy is still running." });
                }
                Err(e) => self.toast(ctx, e),
            },
            Msg::Toast(t) => self.toast(ctx, t),
            Msg::ExtRule(rule) => {
                if !rule.is_empty() && !self.s.user_rules.contains(&rule) {
                    self.s.user_rules.push(rule.clone());
                    self.persist();
                    self.configure();
                    self.toast(ctx, format!("Rule added from the browser: {rule}"));
                }
            }
            Msg::ExtAllow { host, allow } => {
                let list = &mut self.s.network.allowlist;
                if allow && !list.contains(&host) {
                    list.push(host.clone());
                }
                if !allow {
                    let www = format!("www.{host}");
                    list.retain(|h| h != &host && h != &www);
                }
                if allow {
                    self.s.network.allowlist_enabled = true;
                }
                self.persist();
                self.configure();
                self.toast(ctx, if allow { format!("{host} won't be filtered.") } else { format!("Filtering resumed on {host}.") });
            }
            Msg::FiltersUpdated => {}
            Msg::Tray(cmd) => match { crate::trace(format!("ui got tray {cmd:?} protection={}", self.s.protection)); cmd } {
                TrayCmd::Screen(s) => self.go(&s),
                TrayCmd::Protection(on) => {
                    if on != self.s.protection {
                        self.toggle_protection();
                    }
                }
                TrayCmd::AdBlock(on) => {
                    if on != self.s.module_on("ads") {
                        self.toggle_module("ads");
                    }
                }
                TrayCmd::SystemProxy(on) => {
                    if self.live.as_ref().is_some_and(|l| l.running) {
                        if on {
                            self.backend.send(Job::SystemProxy(true));
                        } else {
                            self.guard(|app| app.backend.send(Job::SystemProxy(false)));
                        }
                    }
                }
                TrayCmd::Quit => self.quit(ctx),
            },
            Msg::Apply(f) => f(self),
        }
    }

    /// Third-party userscripts are downloaded the first time they are needed.
    fn download_missing_scripts(&mut self, missing: Vec<String>) {
        let fresh: Vec<String> = missing.into_iter().filter(|id| !self.scripts_downloading.contains(id)).collect();
        if fresh.is_empty() {
            return;
        }
        for id in fresh {
            self.scripts_downloading.push(id.clone());
            let url = self.s.extensions.items.iter().find(|x| x.id == id).and_then(|x| x.url.clone());
            let ctx_id = id.clone();
            self.backend.call(
                move || cleannet::system::update_userscript_blocking(ctx_id, url),
                move |app, r| match r {
                    Ok(_) => {
                        if let Some(it) = app.s.extensions.items.iter_mut().find(|x| x.id == id) {
                            it.updated = crate::screens::format_now();
                        }
                        app.persist();
                        app.configure();
                    }
                    Err(e) => {
                        let name = app.s.extensions.items.iter().find(|x| x.id == id).map(|x| x.name.clone()).unwrap_or(id);
                        app.backend.tx.send(Msg::Toast(format!("{name}: {e}"))).ok();
                    }
                },
            );
        }
    }

    pub fn quit(&mut self, ctx: &egui::Context) {
        if self.bypass_guarded() {
            let ctx = ctx.clone();
            self.guard(move |app| app.quit_now(&ctx));
        } else {
            self.quit_now(ctx);
        }
    }

    fn quit_now(&mut self, ctx: &egui::Context) {
        blocker::shutdown();
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        std::process::exit(0);
    }

    // ---- live data ----

    pub fn totals(&self) -> (u64, u64) {
        match &self.live {
            Some(l) => {
                let blocked = l.ads + l.trackers + l.annoyances + l.dns;
                (blocked, l.requests.saturating_sub(blocked))
            }
            None => (0, 0),
        }
    }

    /// `sampleLiveHistory()`: one column per second while the proxy runs.
    fn sample(&mut self, now: f64) {
        let Some(live) = &self.live else { return };
        if !live.running {
            return;
        }
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        if ms.saturating_sub(self.last_sample_ms) < 900 {
            return;
        }
        self.last_sample_ms = ms;
        let blocked = live.ads + live.trackers + live.annoyances + live.dns;
        let total = live.requests;
        if let Some((pb, pt)) = self.last_totals {
            self.history.push_back(Sample {
                blocked: blocked.saturating_sub(pb),
                other: total.saturating_sub(blocked).saturating_sub(pt.saturating_sub(pb)),
            });
            while self.history.len() > 60 {
                self.history.pop_front();
            }
            self.sample_count += 1;
            self.sample_time = now;
        }
        self.last_totals = Some((blocked, total));
    }

    /// Remember a figure's value; returns the time it last changed (for the
    /// `.tick` flash).
    pub fn tick(&mut self, key: &'static str, value: &str, now: f64) -> f64 {
        match self.ticks.get_mut(key) {
            Some((v, at)) if v == value => *at,
            Some((v, at)) => {
                *v = value.to_string();
                *at = now;
                now
            }
            None => {
                self.ticks.insert(key, (value.to_string(), -10.0));
                -10.0
            }
        }
    }

    fn palette(&mut self, now: f64) -> Palette {
        // Light/Dark apply at once; only "System" polls the registry (2 s).
        match self.s.settings.theme.as_str() {
            "Light" => self.dark = (false, now),
            "Dark" => self.dark = (true, now),
            _ if now - self.dark.1 > 2.0 => self.dark = (self.s.dark(), now),
            _ => {}
        }
        Palette::new(self.dark.0, &self.s.settings.accent)
    }
}

impl eframe::App for App {
    /// Screenshot mode: replay the scripted steps, one every 20 frames.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        let Some(shot) = self.shot.as_ref() else { return };
        // Only scripted input reaches a screenshot: the real mouse over the
        // window would otherwise light up hovers and floating scroll bars,
        // and the same shot would differ from run to run.
        raw.events.retain(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::MouseMoved(_) | egui::Event::PointerButton { .. } | egui::Event::MouseWheel { .. } | egui::Event::PointerGone));
        let f = shot.frames;
        if f < 30 {
            return;
        }
        let i = ((f - 30) / 20) as usize;
        let phase = (f - 30) % 20;
        let Some(step) = shot.steps.get(i).cloned() else { return };
        match &step {
            Step::Click(x, y) => {
                let pos = egui::pos2(*x, *y);
                match phase {
                    0 => raw.events.push(egui::Event::PointerMoved(pos)),
                    2 | 3 => raw.events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: phase == 2, modifiers: Default::default() }),
                    _ => {}
                }
            }
            Step::Type(t) if phase == 0 => raw.events.push(egui::Event::Text(t.clone())),
            Step::Scroll(x, y, dy) if phase == 0 => {
                raw.events.push(egui::Event::PointerMoved(egui::pos2(*x, *y)));
                raw.events.push(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, *dy), modifiers: Default::default() });
            }
            Step::Drop(path) if phase == 0 => raw.dropped_files.push(egui::DroppedFile { path: Some(path.clone()), ..Default::default() }),
            Step::Dialog(name) if phase == 0 => crate::screens::open_named(self, name),
            Step::Key(k) if phase == 0 || phase == 1 => raw.events.push(egui::Event::Key { key: *k, physical_key: None, pressed: phase == 0, repeat: false, modifiers: Default::default() }),
            _ => {}
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.p.bg.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = ctx.input(|i| i.time);
        self.time = now;
        while let Ok(msg) = self.backend.msgs.try_recv() {
            self.handle(ctx, msg);
        }
        self.p = self.palette(now);
        if self.frame_style_dark != Some(self.p.dark) {
            win::apply_frame_style(self.p.dark);
            self.frame_style_dark = Some(self.p.dark);
            let mut v = if self.p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
            v.panel_fill = self.p.bg;
            v.window_fill = self.p.s1;
            v.extreme_bg_color = self.p.bg;
            v.selection.bg_fill = theme::alpha(self.p.accent, 0.35);
            v.selection.stroke = egui::Stroke::new(1.0_f32, self.p.text);
            v.text_cursor.stroke = egui::Stroke::new(1.5_f32, self.p.accent);
            v.widgets.noninteractive.fg_stroke.color = self.p.text;
            ctx.set_visuals(v);
            ctx.style_mut(|s| {
                s.spacing.scroll = egui::style::ScrollStyle {
                    bar_width: 8.0,
                    floating: true,
                    floating_width: 4.0,
                    floating_allocated_width: 0.0,
                    ..egui::style::ScrollStyle::floating()
                };
                s.interaction.tooltip_delay = 0.25;
            });
        }
        if !self.shot_mode() {
            self.sample(now);
            crate::screens::filters::update_stale_custom_lists(self, ctx, now);
            if let (Some(tray), Some(live)) = (self.tray.as_mut(), self.live.as_ref()) {
                tray.refresh(live);
            }
            // In the notification area: keep the logic above running (tray
            // commands, extension events, statistics) but draw nothing.
            if win::is_hidden() {
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
                return;
            }
        }
        if self.screen != self.last_screen {
            self.last_screen = self.screen.clone();
            self.screen_start = now;
        }
        // Close button and Alt+F4 send the window to the tray.
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.tray.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                win::hide_window();
            } else {
                blocker::shutdown();
            }
        }
        // Keyboard: Ctrl+B rail, Ctrl+K search, Esc closes overlays.
        let (ctrl_b, ctrl_k, esc) = ctx.input(|i| {
            (
                i.modifiers.command && i.key_pressed(egui::Key::B),
                i.modifiers.command && i.key_pressed(egui::Key::K),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if ctrl_b && !Self::is_fe(&self.screen) {
            self.s.sidebar_hidden = !self.s.sidebar_hidden;
            self.persist();
        }
        if ctrl_k {
            self.search_focus = true;
        }
        if esc {
            if self.menu.is_some() {
                self.menu = None;
            } else if self.modal.is_some() {
                self.modal = None;
            } else {
                self.search.clear();
            }
        }

        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(self.p.bg)).show(ctx, |ui| {
            shell::draw(self, ui);
        });
        shell::overlays(self, ctx);
        if !self.shot_mode() {
            shell::resize_edges(ctx);
        }

        if let Some(shot) = self.shot.as_mut() {
            shot.frames += 1;
            ctx.request_repaint();
            let capture_at = 40 + 20 * shot.steps.len() as u32;
            if shot.frames == capture_at && !shot.requested {
                shot.requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            let image = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = image {
                let [w, h] = img.size;
                let mut rgba = Vec::with_capacity(w * h * 4);
                for px in &img.pixels {
                    rgba.extend_from_slice(&px.to_srgba_unmultiplied());
                }
                if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, rgba) {
                    let _ = buf.save(&shot.path);
                }
                std::process::exit(0);
            }
        }
        let _ = Color32::TRANSPARENT;
    }
}

