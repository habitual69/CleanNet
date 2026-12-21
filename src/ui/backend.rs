//! The bridge between the window and the engine. Engine calls run in order
//! on one worker thread (as the web UI chained them through `configuring`),
//! so a slow filter reload never stalls a frame. Results, live status and
//! events from the browser extension arrive as `Msg`s.

use crate::state::Settings;
use cleannet::{blocker, dns, userscripts};
use eframe::egui;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

/// Parental control's downloaded lists (catalog.rs) are refreshed when
/// older than this.
pub const PARENTAL_LIST_MAX_AGE: Duration = Duration::from_secs(4 * 24 * 3600);
/// The DNS server Parental control switches to (see `dns::KNOWN`).
pub const FAMILY_DNS: &str = "Cloudflare for Families – Malware and Adult Content";

/// Everything `configureBlocker()` pushes to the engine, captured from the
/// settings at one moment.
#[derive(Clone)]
pub struct Config {
    filters: Vec<i64>,
    rules: Vec<String>,
    allow: Vec<String>,
    dns_filters: bool,
    dns_rules: Vec<String>,
    custom: Vec<String>,
    strip: bool,
    extreme: bool,
    safe_search: bool,
    block_exe: bool,
    gambling: bool,
    popup_guard: bool,
    assistant: bool,
    flags: [bool; 5],
    privacy: blocker::PrivacyOptions,
    dns: DnsChoice,
    scripts: Vec<userscripts::Input>,
    https_filtering: bool,
    https_decrypt: bool,
    parental: blocker::ParentalConfig,
}

#[derive(Clone)]
pub struct DnsChoice {
    name: String,
    protocol: String,
    address: String,
    bootstrap: Vec<String>,
}

impl Config {
    pub fn from(s: &Settings) -> Config {
        let rules = s.user_rules_payload();
        Config {
            filters: s.filter_ids(),
            rules,
            allow: s.allow_payload(),
            dns_filters: s.dns.filters,
            dns_rules: if s.dns.user_rules_enabled { s.dns_rules.clone() } else { Vec::new() },
            custom: s.custom_filter_payload(),
            strip: s.strip_tracking_enabled(),
            extreme: s.tracking_level == "Extreme",
            safe_search: s.module_on("parental") && s.parental.safe_search,
            block_exe: s.module_on("parental") && s.parental.block_exe,
            gambling: s.module_on("parental") && s.parental.block_gambling,
            popup_guard: s.popup_guard_enabled(),
            assistant: s.adblocking.assistant,
            flags: module_flags(s),
            privacy: s.privacy_options(),
            dns: dns_choice(s),
            scripts: userscript_inputs(s),
            https_filtering: s.network.https_filtering,
            https_decrypt: s.network.https_decrypt,
            parental: s.parental_config(),
        }
    }
}

pub fn module_flags(s: &Settings) -> [bool; 5] {
    [s.module_on("ads"), s.trackers_enabled(), s.module_on("annoyance"), s.module_on("dns"), s.module_on("browsing")]
}

/// `pushDnsServer()`: the chosen server, or the system resolver with the
/// DNS module off.
pub fn dns_choice(s: &Settings) -> DnsChoice {
    if s.parental_family_dns_on() {
        return DnsChoice {
            name: FAMILY_DNS.to_string(),
            protocol: "DNS-over-HTTPS".into(),
            address: String::new(),
            bootstrap: s.advanced.bootstrap.split([' ', ',', '\n', '\t']).filter(|x| !x.is_empty()).map(String::from).collect(),
        };
    }
    let name = if s.module_on("dns") {
        if s.dns.server.is_empty() { "System DNS".to_string() } else { s.dns.server.clone() }
    } else {
        "System DNS".to_string()
    };
    let address = s.dns.custom_servers.iter().find(|c| c.name == name).map(|c| c.address.clone()).unwrap_or_default();
    DnsChoice {
        name,
        protocol: if s.dns.protocol.is_empty() { "DNS-over-HTTPS".into() } else { s.dns.protocol.clone() },
        address,
        bootstrap: s.advanced.bootstrap.split([' ', ',', '\n', '\t']).filter(|x| !x.is_empty()).map(String::from).collect(),
    }
}

/// `pushUserscripts()`'s list.
pub fn userscript_inputs(s: &Settings) -> Vec<userscripts::Input> {
    let on = s.module_on("extensions") && s.extensions.enabled;
    if !on {
        return Vec::new();
    }
    s.extensions
        .items
        .iter()
        .filter(|it| it.on && it.id != "reputation")
        .map(|it| userscripts::Input {
            id: it.id.clone(),
            name: it.name.clone(),
            code: it.code.clone(),
            kind: if it.kind == "Userstyle" { "Userstyle".into() } else { "Userscript".into() },
        })
        .collect()
}

pub enum Job {
    Configure(Box<Config>),
    Start { port: u16, system: bool },
    Stop,
    Flags([bool; 5]),
    Dns(DnsChoice),
    Advanced { java: bool, flash: bool, har: bool },
    SystemProxy(bool),
    /// Run any engine call off the UI thread; its message comes back.
    Call(Box<dyn FnOnce() -> Msg + Send>),
}

pub enum Msg {
    Status(blocker::Status),
    Started(Result<blocker::Status, String>),
    Configured {
        status: Result<blocker::Status, String>,
        dns_error: Option<String>,
        missing_scripts: Vec<String>,
        running_scripts: usize,
        /// Parental lists in use: domains loaded, or why not.
        parental_lists: Vec<(String, Result<usize, String>)>,
        /// Parental lists missing or due for a refresh.
        stale_lists: Vec<String>,
    },
    DnsApplied(Result<serde_json::Value, String>),
    SystemProxy(Result<blocker::Status, String>),
    Toast(String),
    ExtRule(String),
    ExtAllow { host: String, allow: bool },
    FiltersUpdated,
    Tray(crate::tray::TrayCmd),
    /// A finished `Job::Call`: the closure applies itself to the app.
    Apply(Box<dyn FnOnce(&mut crate::app::App) + Send>),
}

pub struct Backend {
    jobs: Sender<Job>,
    pub msgs: Receiver<Msg>,
    pub tx: Sender<Msg>,
}

impl Backend {
    pub fn start(ctx: egui::Context, poll: bool) -> Backend {
        let (jobs, job_rx) = channel::<Job>();
        let (tx, msgs) = channel::<Msg>();
        // Engine worker.
        {
            let tx = tx.clone();
            let ctx = ctx.clone();
            std::thread::Builder::new()
                .name("cleannet-engine".into())
                .spawn(move || {
                    for job in job_rx {
                        let msg = run(job);
                        if let Some(m) = msg {
                            let _ = tx.send(m);
                            ctx.request_repaint();
                            crate::win::wake();
                        }
                    }
                })
                .expect("engine thread");
        }
        // Live status, once a second (the web UI's refreshStatus interval).
        if poll {
            let tx = tx.clone();
            let ctx = ctx.clone();
            std::thread::Builder::new()
                .name("cleannet-status".into())
                .spawn(move || loop {
                    std::thread::sleep(Duration::from_millis(1000));
                    if blocker::guard_system_proxy() {
                        let _ = tx.send(Msg::Toast("The system proxy was switched off outside CleanNet; Parental control turned it back on.".into()));
                    }
                    if tx.send(Msg::Status(blocker::status())).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                    crate::win::wake();
                })
                .expect("status thread");
        }
        // Rules and allowlist entries sent by the CleanNet Shield extension.
        {
            let tx = std::sync::Mutex::new(tx.clone());
            let ctx = ctx.clone();
            blocker::set_event_sink(Box::new(move |name, payload| {
                let msg = match name {
                    "cleannet-ext-rule" => payload.get("rule").and_then(|r| r.as_str()).map(|r| Msg::ExtRule(r.trim().to_string())),
                    "cleannet-ext-allowlist" => payload.get("host").and_then(|h| h.as_str()).map(|h| Msg::ExtAllow {
                        host: h.to_string(),
                        allow: payload.get("allow").and_then(|a| a.as_bool()).unwrap_or(false),
                    }),
                    "cleannet-filters-updated" => Some(Msg::FiltersUpdated),
                    _ => None,
                };
                if let (Some(m), Ok(tx)) = (msg, tx.lock()) {
                    let _ = tx.send(m);
                    ctx.request_repaint();
                    crate::win::wake();
                }
            }));
        }
        Backend { jobs, msgs, tx }
    }

    pub fn send(&self, job: Job) {
        let _ = self.jobs.send(job);
    }

    /// Run `f` on the engine thread and apply its result on the UI thread.
    pub fn call<R: Send + 'static>(
        &self,
        f: impl FnOnce() -> R + Send + 'static,
        apply: impl FnOnce(&mut crate::app::App, R) + Send + 'static,
    ) {
        self.send(Job::Call(Box::new(move || {
            let r = f();
            Msg::Apply(Box::new(move |app| apply(app, r)))
        })));
    }

    /// Run `f` on its own thread (downloads), applying the result afterwards.
    pub fn spawn<R: Send + 'static>(
        &self,
        ctx: &egui::Context,
        f: impl FnOnce() -> R + Send + 'static,
        apply: impl FnOnce(&mut crate::app::App, R) + Send + 'static,
    ) {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = f();
            let _ = tx.send(Msg::Apply(Box::new(move |app| apply(app, r))));
            ctx.request_repaint();
            crate::win::wake();
        });
    }
}

fn apply_dns(d: &DnsChoice) -> Result<serde_json::Value, String> {
    dns::configure(&d.name, &d.protocol, &d.address, &d.bootstrap)?;
    Ok(dns::describe())
}

fn run(job: Job) -> Option<Msg> {
    match job {
        Job::Configure(c) => {
            blocker::set_assistant(c.assistant);
            let status = blocker::configure(
                c.filters,
                c.rules,
                c.allow,
                c.dns_filters,
                c.dns_rules,
                c.custom,
                c.strip,
                c.extreme,
                c.safe_search,
                c.block_exe,
                c.gambling,
                c.popup_guard,
            );
            let [a, t, n, d, b] = c.flags;
            blocker::set_module_flags(a, t, n, d, b);
            blocker::set_privacy_options(c.privacy);
            let dns_error = apply_dns(&c.dns).err();
            let (running, missing) = userscripts::configure(c.scripts);
            blocker::set_https_filtering(c.https_filtering);
            let parental_lists = blocker::set_parental(&c.parental);
            let stale_lists = c
                .parental
                .always_lists
                .iter()
                .chain(c.parental.recreation_lists.iter())
                .filter(|id| blocker::filter_list_stale(id, PARENTAL_LIST_MAX_AGE))
                .cloned()
                .collect();
            let st = blocker::set_https_decrypt(c.https_decrypt);
            Some(Msg::Configured { status: status.map(|_| st), dns_error, missing_scripts: missing, running_scripts: running, parental_lists, stale_lists })
        }
        Job::Start { port, system } => Some(Msg::Started(blocker::start(port, system))),
        Job::Stop => Some(Msg::Status(blocker::stop())),
        Job::Flags([a, t, n, d, b]) => Some(Msg::Status(blocker::set_module_flags(a, t, n, d, b))),
        Job::Dns(d) => Some(Msg::DnsApplied(apply_dns(&d))),
        Job::Advanced { java, flash, har } => Some(Msg::Status(blocker::set_advanced_options(java, flash, har))),
        Job::SystemProxy(on) => Some(Msg::SystemProxy(blocker::set_system_proxy(on))),
        Job::Call(f) => Some(f()),
    }
}
