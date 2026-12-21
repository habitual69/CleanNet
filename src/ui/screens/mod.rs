//! Screens, ported from the render* functions of ui/app.js.

mod dns_parental;
pub(crate) use dns_parental::{ask_password, migrate_legacy_password};
pub mod filters;
mod home;
mod pages;
pub mod protection;
pub(crate) mod settings;

use crate::app::{App, Modal, ModalAct, ModalBody, ModalButton};
use crate::data::GLOBAL_PAGES;
use crate::widgets::{Kind, Page};
use eframe::egui;

pub fn render(app: &mut App, page: &mut Page) {
    let screen = app.screen.clone();
    match screen.as_str() {
        "home" => home::render(app, page),
        "protection" => pages::protection(app, page),
        "settings" => pages::settings(app, page),
        "tools" => pages::tools(app, page),
        "protection/tracking" | "privacy" => protection::tracking(app, page),
        "protection/tracking/custom" => protection::custom_tracking(app, page),
        "protection/adblocking" => protection::adblocking(app, page),
        "protection/adblocking/rules" => protection::user_rules(app, page),
        "protection/adblocking/rules/create" => protection::create_rule(app, page),
        "protection/adblocking/language" => protection::language_filters(app, page),
        "protection/annoyances" => protection::annoyances(app, page),
        "protection/browsing" => protection::browsing(app, page),
        "protection/extensions" => protection::extensions(app, page),
        "protection/parental" => dns_parental::parental(app, page),
        "protection/parental/allowlist" => dns_parental::parental_allowlist(app, page),
        "protection/parental/blocklist" => dns_parental::parental_blocklist(app, page),
        "protection/parental/users" => dns_parental::parental_users(app, page),
        "protection/parental/services" => dns_parental::parental_services(app, page),
        "protection/parental/categories" => dns_parental::parental_categories(app, page),
        "protection/parental/recreation" => dns_parental::parental_recreation(app, page),
        "protection/dns" => dns_parental::dns(app, page),
        "protection/dns/server" => dns_parental::dns_server(app, page),
        "protection/dns/server/detail" => dns_parental::dns_server_detail(app, page),
        "protection/dns/rules" => dns_parental::dns_rules(app, page),
        "protection/dns/editor" => dns_parental::dns_editor(app, page),
        "statistics" => settings::statistics(app, page),
        "stats-app" => settings::stats_app(app, page),
        "apps" => settings::apps(app, page),
        "settings/app" => settings::app_settings(app, page),
        "settings/network" => settings::network(app, page),
        "settings/network/https" => settings::https_filtering(app, page),
        "settings/advanced" => settings::advanced(app, page),
        "settings/support" => settings::support(app, page),
        "settings/about" => settings::about(app, page),
        "updates" => settings::updates(app, page),
        "filter-editor" => filters::filter_editor(app, page),
        _ => home::render(app, page),
    }
}

/// `GLOBAL_PAGES` filtered by the query (title or group), at most 10.
pub fn search_matches(q: &str) -> Vec<(&'static str, &'static str, &'static str)> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    GLOBAL_PAGES
        .iter()
        .filter(|(title, _, group)| title.to_lowercase().contains(&q) || group.to_lowercase().contains(&q))
        .take(10)
        .copied()
        .collect()
}

/// `showNotifications()`.
pub fn notifications(app: &mut App, ctx: &egui::Context) {
    let recent: Vec<(String, String)> = app
        .live
        .as_ref()
        .map(|l| {
            l.recent
                .iter()
                .take(8)
                .map(|r| (r.domain.clone(), if r.app.is_empty() { r.category.clone() } else { format!("{} · {}", r.category, r.app) }))
                .collect()
        })
        .unwrap_or_default();
    let body = if recent.is_empty() {
        ModalBody::Text(vec!["No blocked requests yet. Turn on protection and browse.".into()])
    } else {
        ModalBody::Lines(recent)
    };
    app.modal = Some(Modal {
        title: "Notifications".into(),
        body,
        buttons: vec![
            ModalButton { label: "Open Statistics".into(), kind: Kind::Secondary, act: ModalAct::Go("statistics".into()) },
            ModalButton { label: "Close".into(), kind: Kind::Primary, act: ModalAct::Close },
        ],
        close_x: true,
        opened: ctx.input(|i| i.time),
        style: crate::app::DialogStyle::GENERIC,
    });
}

/// "June 5, 2026 at 14:03", the web UI's update stamp.
pub fn format_now() -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) + local_offset_secs();
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{} {}, {} at {:02}:{:02}", MONTHS[(m - 1) as usize], d, y, tod / 3600, (tod % 3600) / 60)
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
    // StandardBias at offset 84, DaylightBias at offset 168 of the struct.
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

/// Screenshot mode (`--dialog name`): open a dialog that has its own opener,
/// to compare it with the web UI's.
pub fn open_named(app: &mut App, name: &str) {
    match name {
        "hotkeys" => protection::open_rule_hotkeys(app),
        "export-rules" => protection::open_export(app),
        "custom-referer" => protection::open_custom_value(app, "referer"),
        "custom-ua" => protection::open_custom_value(app, "userAgent"),
        "custom-ip" => protection::open_custom_value(app, "ip"),
        "import-extension" => protection::open_import_extension(app),
        "install-chrome" => protection::open_install_steps(app, "chrome"),
        "install-firefox" => protection::open_install_steps(app, "firefox"),
        "create-dns-rule" => dns_parental::create_dns_rule(app),
        "set-password" => dns_parental::open_password_modal(app),
        "ask-password" => dns_parental::ask_password(app, "Parental control password", std::rc::Rc::new(|_| {})),
        "export-settings" => settings::export_settings(app),
        "filtering-log" => settings::open_filtering_log(app),
        // The same call as the rules menu's "Delete all" (a danger confirmation).
        "delete-all-rules" => app.confirm("Delete all user rules", "Every user rule will be removed. This cannot be undone.", "Delete all", true, |_| {}),
        _ => {
            if let Some(id) = name.strip_prefix("storage:") {
                protection::open_storage(app, id);
            }
        }
    }
}
