//! Statistics, App management, App settings, Network, HTTPS filtering,
//! Advanced, Support, About and Updates (`renderStatistics`,
//! `renderStatsApp`, `renderApps`, `renderAppSettings`, `renderNetwork`,
//! `renderHttpsFiltering`, `renderAdvanced`, `renderSupport`, `renderAbout`,
//! `renderUpdates` in ui/app.js) with their action handlers.

use crate::anim::{self, ease_out, progress, tween};
use crate::app::{btn, run, App, MenuItem, ModalAct};
use crate::backend::{Job, Msg};
use crate::theme::{alpha, fade, fmt, font, hex, mix, normalized_accent, txt, Palette, W};
use crate::widgets::{
    button_at, button_width, chevron, cr, fill, frame, hit, hline, icon, label_center, link_at, spinner, switch_at, text_area_look, text_at, AreaLook, text_clip,
    text_input_ex, text_mid, text_size, vline, Kind, Page, RowSpec, Trailing,
};
use cleannet::blocker;
use eframe::egui::{self, epaint::RectShape, pos2, vec2, Color32, Id, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui};

const CATEGORIES: [&str; 3] = ["Browsers", "Other", "System apps"];
const ACCENT_PRESETS: [(&str, &str); 5] = [("Mint", "#3ddc97"), ("Blue", "#4c8dff"), ("Violet", "#a78bfa"), ("Orange", "#ff9f43"), ("Rose", "#ff6b9d")];
const PLATFORM: &str = if cfg!(target_os = "linux") {
    "Linux"
} else if cfg!(target_os = "macos") {
    "macOS"
} else {
    "Windows"
};

// ---------------------------------------------------------------------------
// Small shared pieces
// ---------------------------------------------------------------------------

/// `.back-row` (38 px tall, the link centred in it, 14 px below).
fn back_row(app: &mut App, page: &mut Page) -> bool {
    page.y += 5.0;
    let clicked = page.back();
    page.y += 5.0;
    if clicked {
        app.back();
    }
    clicked
}

/// `.net-hint` placed `gap` px below the cursor.
fn hint(page: &mut Page, gap: f32, text: &str) {
    page.y += gap;
    let width = page.w.min(72.0 * 7.0);
    let s = text_at(page.ui, pos2(page.x, page.y), txt(text, 12.5, W::Regular, page.p.text3).wrap(width).lh(19.0));
    page.y += s.y;
}

/// `.adv-section-title` / section labels (13/600 text2, 18 px line).
fn section_at(page: &mut Page, text: &str) {
    text_at(page.ui, pos2(page.x, page.y), txt(text, 13.0, W::Semibold, page.p.text2).lh(18.0));
    page.y += 18.0;
}

/// Reserve a background shape now and fill it in once the height is known.
fn bg_slot(ui: &Ui) -> egui::layers::ShapeIdx {
    ui.painter().add(Shape::Noop)
}

fn bg_fill(ui: &Ui, idx: egui::layers::ShapeIdx, rect: Rect, r: f32, bg: Color32, border: Color32) {
    ui.painter().set(idx, Shape::Rect(RectShape::new(rect, cr(r), bg, Stroke::new(1.0_f32, border), StrokeKind::Inside)));
}

/// A secondary/primary button of at least `min_w`; returns (response, width).
fn button(page: &mut Page, x: f32, y: f32, label: &str, kind: Kind, min_w: f32, salt: &str) -> (Response, f32) {
    let w = crate::widgets::button_width_for(page.ui, label, None, 13.5, kind).max(min_w);
    let id = page.next_id(salt);
    let p = page.p;
    let r = button_at(page.ui, &p, Rect::from_min_size(pos2(x, y), vec2(w, 36.0)), label, None, kind, true, id);
    (r, w)
}

/// A wrapped row of buttons (`.adv-actions`, `.support-actions`); returns
/// the index clicked.
fn button_row(page: &mut Page, x: f32, y: f32, items: &[(&str, Kind, f32)], gap: f32) -> Option<usize> {
    let mut bx = x;
    let mut clicked = None;
    for (i, (label, kind, min_w)) in items.iter().enumerate() {
        let (r, w) = button(page, bx, y, label, *kind, *min_w, "btn");
        if r.clicked() {
            clicked = Some(i);
        }
        bx += w + gap;
    }
    clicked
}

/// A round icon button (`.kebab`, `.tool-btn`).
fn round_button(page: &mut Page, rect: Rect, icon_name: &str, icon_size: f32, color: Color32, salt: &str) -> Response {
    let id = page.next_id(salt);
    let p = page.p;
    let r = hit(page.ui, rect, id);
    let h = anim::hover(page.ui.ctx(), id, r.hovered(), 0.15);
    if h > 0.01 {
        page.ui.painter().circle_filled(rect.center(), rect.width() / 2.0, fade(p.s2, h));
    }
    icon(page.ui, icon_name, rect.center(), icon_size, color);
    r
}

/// `.net-row` / `.adv-row`: a card row with text on the left and a switch
/// behind a divider on the right. Returns (row, switch).
fn net_row(page: &mut Page, title: &str, desc: &str, warn: Option<&str>, on: bool, clickable: bool) -> (Response, Response) {
    let p = page.p;
    let id = page.next_id("net-row");
    let ctx = page.ui.ctx().clone();
    let tx = page.x + 17.0;
    let title_g = txt(title, 14.0, W::Semibold, p.text).wrap(687.0f32.min(page.w - 144.0)).lh(20.0).galley(&ctx);
    let desc_g = (!desc.is_empty()).then(|| txt(desc, 12.5, W::Regular, p.text2).wrap(431.3f32.min(page.w - 144.0)).lh(18.0).galley(&ctx));
    let warn_g = warn.map(|w| txt(w, 12.5, W::Regular, p.warn).wrap(689.0f32.min(page.w - 142.0)).lh(17.0).galley(&ctx));
    let mut text_h = title_g.size().y.max(20.0);
    if let Some(g) = &desc_g {
        text_h += 2.0 + g.size().y;
    }
    if let Some(g) = &warn_g {
        text_h += 6.0 + g.size().y;
    }
    let h = (text_h + 26.0).max(60.0);
    let rect = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, h));
    let resp = if clickable { hit(page.ui, rect, id) } else { page.ui.interact(rect, id, Sense::hover()) };
    let hov = anim::hover(&ctx, id, clickable && resp.hovered(), 0.15);
    frame(page.ui, rect, 8.0, mix(p.s2, p.s1, hov), mix(p.line2, p.line, hov));
    let mut ty = rect.center().y - text_h / 2.0;
    let th = title_g.size().y.max(20.0);
    page.ui.painter().galley(pos2(tx, ty), title_g, p.text);
    ty += th;
    if let Some(g) = desc_g {
        ty += 2.0;
        let gh = g.size().y;
        page.ui.painter().galley(pos2(tx, ty), g, p.text2);
        ty += gh;
    }
    if let Some(g) = warn_g {
        ty += 6.0;
        page.ui.painter().galley(pos2(tx, ty), g, p.warn);
    }
    vline(page.ui, rect.right() - 83.0, rect.top() + 13.0, rect.bottom() - 13.0, p.line2);
    let sw = switch_at(page.ui, &p, pos2(rect.right() - 17.0 - 38.0, rect.center().y - 11.0), on, id.with("sw"));
    page.y += h;
    (resp, sw)
}

// ---- data rows (`.data-row`) and app icons ----

#[derive(Clone, Copy)]
enum DataIcon<'a> {
    None,
    App(&'a str, &'a str),
    Dns,
    Company,
}

/// `statAppIcon()`: a coloured disc with a globe or the app's initial.
fn app_badge(ui: &Ui, c: Pos2, size: f32, category: &str, name: &str) {
    let s = size / 24.0;
    let color = match category {
        "Browsers" => hex("#2f7de1"),
        "System apps" => hex("#4a4f52"),
        _ => hex("#67b279"),
    };
    if category == "System apps" {
        // `sysgrid`: four 5.5 px outlined squares (rx .8), green, no disc.
        let green = hex("#67b279");
        for (x0, y0) in [(4.6, 4.6), (13.9, 4.6), (4.6, 13.9), (13.9, 13.9)] {
            let r = Rect::from_min_size(c + vec2((x0 - 12.0) * s, (y0 - 12.0) * s), vec2(5.5 * s, 5.5 * s));
            ui.painter().rect_stroke(r, 0.8 * s, Stroke::new(1.5 * s, green), egui::StrokeKind::Middle);
        }
        return;
    }
    ui.painter().circle_filled(c, 10.0 * s, color);
    if category == "Browsers" {
        let white = Color32::WHITE;
        ui.painter().circle_stroke(c, 7.2 * s, Stroke::new(1.3 * s, alpha(white, 0.9)));
        let line = alpha(white, 0.8);
        ui.painter().line_segment([c + vec2(-7.1 * s, 0.0), c + vec2(7.1 * s, 0.0)], Stroke::new(1.2 * s, line));
        let pts: Vec<Pos2> = (0..=24)
            .map(|i| {
                let a = i as f32 / 24.0 * std::f32::consts::TAU;
                c + vec2(3.0 * s * a.cos(), 7.2 * s * a.sin())
            })
            .collect();
        ui.painter().add(Shape::line(pts, Stroke::new(1.2 * s, line)));
    } else {
        let letter = name.trim().chars().next().map(|ch| ch.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
        label_center(ui, Rect::from_center_size(c + vec2(0.0, 0.5 * s), vec2(size, size)), txt(&letter, 12.0 * s, W::Bold, Color32::WHITE));
    }
}

fn paint_data_icon(ui: &Ui, c: Pos2, ic: DataIcon) {
    let green = hex("#67b279");
    match ic {
        DataIcon::None => {}
        DataIcon::App(cat, name) => app_badge(ui, c, 23.0, cat, name),
        DataIcon::Dns => icon(ui, "dns", c, 23.0, green),
        DataIcon::Company => {
            let s = 23.0 / 24.0;
            let o = c - vec2(11.5, 11.5);
            for (y, w) in [(5.0, 16.0), (10.7, 12.0), (16.4, 8.0)] {
                let r = Rect::from_min_size(o + vec2(4.0 * s, y * s), vec2(w * s, 2.7 * s));
                fill(ui, r, 1.35 * s, green);
            }
        }
    }
}

/// One metrics segment: text, colour, and whether it is a `.sep` (3 px
/// padding each side).
type Seg = (String, Color32, bool);

fn metric_segs(p: &Palette, ads: u64, trackers: u64, total: u64) -> Vec<Seg> {
    vec![
        (fmt(ads), p.bad, false),
        ("/".into(), p.text2, true),
        (fmt(trackers), p.warn, false),
        ("/".into(), p.text2, true),
        (fmt(total), p.text2, false),
    ]
}

fn segs_width(ui: &Ui, segs: &[Seg], size: f32, gap: f32) -> f32 {
    let mut w = 0.0;
    for (i, (t, _, sep)) in segs.iter().enumerate() {
        w += text_size(ui, &txt(t, size, W::Regular, Color32::WHITE)).x + if *sep { 6.0 } else { 0.0 };
        if i > 0 {
            w += gap;
        }
    }
    w
}

fn paint_segs(ui: &Ui, x: f32, cy: f32, segs: &[Seg], size: f32, gap: f32) {
    let mut x = x;
    for (t, c, sep) in segs {
        if *sep {
            x += 3.0;
        }
        let s = text_mid(ui, x, cy, txt(t, size, W::Regular, *c));
        x += s.x + if *sep { 3.0 } else { 0.0 } + gap;
    }
}

/// `.data-row`: returns the response and the row height.
fn data_row(page: &mut Page, x: f32, y: f32, w: f32, ic: DataIcon, name: &str, segs: &[Seg], chev: bool, clickable: bool) -> (Response, f32) {
    let p = page.p;
    let id = page.next_id("data-row");
    let h = if matches!(ic, DataIcon::None) { 45.0 } else { 49.0 };
    let rect = Rect::from_min_size(pos2(x, y), vec2(w, h));
    let resp = if clickable { hit(page.ui, rect, id) } else { page.ui.interact(rect, id, Sense::hover()) };
    let hov = anim::hover(page.ui.ctx(), id, resp.hovered(), 0.15);
    frame(page.ui, rect, 10.0, mix(p.s1, p.bg, hov), mix(p.line2, p.line, hov));
    let cy = rect.center().y;
    let mut nx = rect.left() + 15.0;
    if !matches!(ic, DataIcon::None) {
        paint_data_icon(page.ui, pos2(nx + 11.5, cy), ic);
        nx += 23.0 + 13.0;
    }
    let mut right = rect.right() - 15.0;
    if chev {
        chevron(page.ui, pos2(right - 4.5, cy), p.text2, 0.0);
        right -= 9.0 + 14.0;
    }
    let mw = segs_width(page.ui, segs, 13.0, 0.0);
    paint_segs(page.ui, right - mw, cy, segs, 13.0, 0.0);
    let name_w = (right - mw - 16.0 - nx).max(20.0);
    text_clip(page.ui, nx, cy, name_w, txt(name, 14.0, W::Semibold, p.text));
    (resp, h)
}

/// `.dc-empty` inside a block.
fn dc_empty(page: &mut Page, x: f32, y: f32, text: &str) -> f32 {
    text_at(page.ui, pos2(x, y + 12.0), txt(text, 13.0, W::Regular, page.p.text3).lh(19.0));
    41.0
}

/// `.stats-block`: title, the three counters and their bars. Returns the
/// bottom of the bars.
fn stats_counters(page: &mut Page, x: f32, top: f32, w: f32, ads: u64, trackers: u64, total: u64) -> f32 {
    let p = page.p;
    text_at(page.ui, pos2(x, top), txt("Requests", 15.0, W::Heading, p.text).lh(20.0).spacing(-0.2));
    let col_w = w / 3.0;
    let vy = top + 35.0;
    for (i, (v, label, c)) in [(ads, "ads", p.bad), (trackers, "trackers", p.warn), (total, "requests", p.text2)].iter().enumerate() {
        let cx = x + col_w * i as f32;
        text_at(page.ui, pos2(cx, vy), txt(&fmt(*v), 26.0, W::Bold, *c).spacing(-0.2).lh(31.0));
        text_at(page.ui, pos2(cx, vy + 32.0), txt(label, 13.0, W::Regular, *c).lh(18.85));
    }
    let by = vy + 32.0 + 18.85 + 14.0;
    let bw = (w - 18.0) / 3.0;
    for (i, c) in [p.bad, p.warn, p.text2].iter().enumerate() {
        fill(page.ui, Rect::from_min_size(pos2(x + (bw + 9.0) * i as f32, by), vec2(bw, 8.0)), 4.0, *c);
    }
    by + 8.0
}

fn block_title(page: &mut Page, x: f32, y: f32, text: &str) {
    text_at(page.ui, pos2(x, y), txt(text, 15.0, W::Heading, page.p.text).lh(20.0).spacing(-0.2));
}

/// `statsSnapshot().apps`.
fn live_apps(app: &App) -> Vec<blocker::AppStat> {
    app.live.as_ref().map(|l| l.apps.clone()).unwrap_or_default()
}

fn app_category(a: &blocker::AppStat) -> &str {
    if a.category.is_empty() {
        "Other"
    } else {
        &a.category
    }
}

/// Screenshot seeds: the app `stats-app` shows.
pub(crate) fn seed_stats_app(ctx: &egui::Context, name: &str) {
    ctx.data_mut(|d| d.insert_temp(stats_app_id(), name.to_string()));
}

fn stats_app_id() -> Id {
    Id::new("stats-app-id")
}

/// The `stats-app` action.
fn open_stats_app(app: &mut App, ctx: &egui::Context, name: &str) {
    ctx.data_mut(|d| d.insert_temp(stats_app_id(), name.to_string()));
    app.go("stats-app");
}

// ---------------------------------------------------------------------------
// Statistics
// ---------------------------------------------------------------------------

fn refresh_status(app: &App) {
    if !app.shot_mode() {
        app.backend.call(blocker::status, |app, st| app.live = Some(st));
    }
}

fn stats_menu(app: &mut App, anchor: Rect) {
    app.open_menu(
        anchor,
        220.0,
        vec![
            MenuItem::new(
                "Refresh",
                run(|app| {
                    refresh_status(app);
                    app.notify("Statistics refreshed");
                }),
            ),
            MenuItem::new(
                "Why it's safe",
                run(|app| {
                    app.dialog(
                        "Why it's safe",
                        &["Statistics are calculated locally from requests handled by the CleanNet proxy. They contain request counts and domain categories, not page content or personal data. Nothing is uploaded."],
                        vec![btn("Close", Kind::Secondary, ModalAct::Close)],
                    );
                }),
            ),
            MenuItem::new("Filtering log", run(open_filtering_log)),
            MenuItem::sep(),
            MenuItem::new("Clear statistics", run(confirm_clear_stats)).danger(),
        ],
    );
}

fn confirm_clear_stats(app: &mut App) {
    app.confirm("Clear statistics", "All statistics will be cleared. This cannot be undone.", "Clear statistics", true, |app| {
        if app.shot_mode() {
            return;
        }
        app.backend.call(
            || {
                blocker::reset_statistics();
                blocker::status()
            },
            |app, st| {
                app.live = Some(st);
                app.notify("Statistics reset");
            },
        );
    });
}

pub fn statistics(app: &mut App, page: &mut Page) {
    let p = page.p;
    let ctx = page.ui.ctx().clone();
    let (x, w, top) = (page.x, page.w, page.y);
    let live = app.live.clone();
    let (ads, trackers, annoyances, dns, requests) = live.as_ref().map(|l| (l.ads, l.trackers, l.annoyances, l.dns, l.requests)).unwrap_or_default();
    let apps = live_apps(app);
    let domains = live.as_ref().map(|l| l.top_domains.clone()).unwrap_or_default();

    // .page-head: title and the kebab.
    text_at(page.ui, pos2(x, top + 0.5), txt("Statistics", 26.0, W::Heading, p.text).spacing(-0.39));
    let kb = Rect::from_min_size(pos2(x + w - 46.0, top + 1.0), vec2(38.0, 38.0));
    if round_button(page, kb, "kebab", 21.0, p.text2, "stats-menu").clicked() {
        stats_menu(app, kb);
    }
    text_at(page.ui, pos2(x, top + 43.0), txt("Real traffic counters grouped by app category.", 14.0, W::Regular, p.text2).lh(20.0));

    let ix = x + 23.0;
    let iw = w - 46.0;

    // Requests.
    let btop = top + 85.0;
    let slot = bg_slot(page.ui);
    let bars = stats_counters(page, ix, btop + 21.0, iw, ads, trackers, requests);
    let note = format!("Saved locally across sessions. {} annoyances and {} DNS requests are included in the total.", fmt(annoyances), fmt(dns));
    let nh = text_at(page.ui, pos2(ix, bars + 2.0), txt(&note, 12.5, W::Regular, p.text2).wrap(iw).lh(18.125)).y;
    let bbottom = bars + 2.0 + nh + 31.0;
    bg_fill(page.ui, slot, Rect::from_min_max(pos2(x, btop), pos2(x + w, bbottom)), 14.0, p.bg, p.line);

    // Apps by category.
    let btop = bbottom + 22.0;
    let slot = bg_slot(page.ui);
    block_title(page, ix, btop + 21.0, "Apps by category");
    let mut y = btop + 21.0 + 32.0;
    let mut any = false;
    let mut last_bottom: Option<f32> = None;
    let mut open_app: Option<String> = None;
    for cat in CATEGORIES {
        let list: Vec<&blocker::AppStat> = apps.iter().filter(|a| app_category(a) == cat).take(5).collect();
        if list.is_empty() {
            continue;
        }
        any = true;
        let cy = match last_bottom {
            Some(b) => b + 12.0,
            None => y,
        };
        text_at(page.ui, pos2(ix, cy), txt(&cat.to_uppercase(), 11.5, W::Regular, p.text3).spacing(0.92).lh(16.675));
        let mut ry = cy + 16.675 + 2.0;
        for a in list {
            let segs = metric_segs(&p, a.ads, a.trackers, a.requests);
            let (r, h) = data_row(page, ix, ry, iw, DataIcon::App(app_category(a), &a.name), &a.name, &segs, true, true);
            if r.clicked() {
                open_app = Some(a.name.clone());
            }
            last_bottom = Some(ry + h);
            ry += h + 8.0;
        }
    }
    if any {
        y = last_bottom.unwrap_or(y) + 8.0;
    } else {
        y += dc_empty(page, ix, y, "No app traffic yet. Turn on protection and browse.");
    }
    y += 14.0;
    let lid = page.next_id("view-all");
    if link_at(page.ui, &p, pos2(ix, y), "View all apps", 14.0, lid).clicked() {
        app.go("apps");
    }
    let bbottom = y + 20.3 + 21.0;
    bg_fill(page.ui, slot, Rect::from_min_max(pos2(x, btop), pos2(x + w, bbottom)), 14.0, p.bg, p.line);

    // DNS.
    let btop = bbottom + 22.0;
    let slot = bg_slot(page.ui);
    block_title(page, ix, btop + 21.0, "DNS");
    let ry = btop + 21.0 + 32.0;
    let (r, h) = data_row(page, ix, ry, iw, DataIcon::Dns, "DNS requests blocked", &[(fmt(dns), p.text, false)], true, true);
    if r.clicked() {
        app.toast(&ctx, "DNS-level blocks counted by the local proxy");
    }
    let bbottom = ry + h + 8.0 + 21.0;
    bg_fill(page.ui, slot, Rect::from_min_max(pos2(x, btop), pos2(x + w, bbottom)), 14.0, p.bg, p.line);

    // Top blocked domains.
    let btop = bbottom + 22.0;
    let slot = bg_slot(page.ui);
    block_title(page, ix, btop + 21.0, "Top blocked domains");
    let mut ry = btop + 21.0 + 32.0;
    let bbottom = if domains.is_empty() {
        ry + dc_empty(page, ix, ry, "No blocked domains yet.") + 21.0
    } else {
        for d in &domains {
            let segs = vec![(fmt(d.count), p.bad, false), (" ".into(), p.text, false), ("/".into(), p.text2, true), (format!(" {}", d.category), p.text, false)];
            let (r, h) = data_row(page, ix, ry, iw, DataIcon::Company, &d.domain, &segs, true, true);
            if r.clicked() {
                app.toast(&ctx, format!("{} · {}", d.domain, d.category));
            }
            ry += h + 8.0;
        }
        ry + 21.0
    };
    bg_fill(page.ui, slot, Rect::from_min_max(pos2(x, btop), pos2(x + w, bbottom)), 14.0, p.bg, p.line);
    page.y = bbottom;

    if let Some(name) = open_app {
        open_stats_app(app, &ctx, &name);
    }
}

pub fn stats_app(app: &mut App, page: &mut Page) {
    let p = page.p;
    let ctx = page.ui.ctx().clone();
    if back_row(app, page) {
        return;
    }
    let id: String = ctx.data(|d| d.get_temp(stats_app_id())).unwrap_or_default();
    let found = live_apps(app).into_iter().find(|a| a.name == id);
    let Some(a) = found else {
        page.title("App statistics");
        let (x, y) = (page.x, page.y);
        page.y += dc_empty(page, x, y, "This app has no recorded traffic yet.");
        return;
    };
    let (x, w) = (page.x, page.w);
    page.title(&a.name);
    page.subtitle(&format!("{} · {} requests since statistics were last cleared", app_category(&a), fmt(a.requests)));
    let ix = x + 23.0;
    let iw = w - 46.0;
    let btop = page.y;
    let slot = bg_slot(page.ui);
    let bars = stats_counters(page, ix, btop + 21.0, iw, a.ads, a.trackers, a.requests);
    let bbottom = bars + 21.0;
    bg_fill(page.ui, slot, Rect::from_min_max(pos2(x, btop), pos2(x + w, bbottom)), 14.0, p.bg, p.line);

    let btop = bbottom + 22.0;
    let slot = bg_slot(page.ui);
    block_title(page, ix, btop + 21.0, "Details");
    let mut ry = btop + 21.0 + 32.0;
    for (name, value) in [("Annoyances blocked", fmt(a.annoyances)), ("DNS requests blocked", fmt(a.dns)), ("Executable", a.name.clone())] {
        let (_, h) = data_row(page, ix, ry, iw, DataIcon::None, name, &[(value, p.text, false)], false, false);
        ry += h + 8.0;
    }
    let bbottom = ry + 21.0;
    bg_fill(page.ui, slot, Rect::from_min_max(pos2(x, btop), pos2(x + w, bbottom)), 14.0, p.bg, p.line);
    page.y = bbottom;
    hint(
        page,
        18.0,
        "Per-app counters come from looking up which program owns each connection to the local proxy. HTTPS domains are counted at CONNECT; request paths inside HTTPS are not visible.",
    );
}

// ---------------------------------------------------------------------------
// App management
// ---------------------------------------------------------------------------

pub fn apps(app: &mut App, page: &mut Page) {
    let p = page.p;
    let ctx = page.ui.ctx().clone();
    let (x, w, top) = (page.x, page.w, page.y);
    page.title("App management");
    text_at(page.ui, pos2(x, top + 36.0), txt("Live traffic seen by the local proxy, grouped by category.", 14.0, W::Regular, p.text2).lh(20.0));

    // .apps-note with the inline link.
    let ny = top + 72.0;
    let s = text_at(page.ui, pos2(x, ny), txt("Apps seen by the local proxy, grouped by category. ", 14.0, W::Regular, p.text2).lh(20.3));
    let lt = txt("How attribution works", 14.0, W::Regular, p.accent_text).lh(20.3);
    let ls = text_size(page.ui, &lt);
    let lr = Rect::from_min_size(pos2(x + s.x, ny), ls);
    let lid = page.next_id("attribution");
    let lresp = hit(page.ui, lr, lid);
    text_at(page.ui, lr.min, lt);
    hline(page.ui, lr.left(), lr.right(), lr.top() + 18.0, p.accent_text);
    if lresp.clicked() {
        app.toast(&ctx, "CleanNet looks up which program owns each connection to its local proxy. Apps that ignore the system proxy do not appear.");
    }

    // .search-box
    let qid = Id::new("apps-query");
    let mut q: String = ctx.data(|d| d.get_temp(qid)).unwrap_or_default();
    let sb = Rect::from_min_size(pos2(x, top + 122.3), vec2(w, 46.0));
    let eid = Id::new("app-search");
    let focused = ctx.memory(|m| m.has_focus(eid));
    frame(page.ui, sb, 10.0, p.bg, if focused { p.line_strong } else { p.line2 });
    icon(page.ui, "search", pos2(sb.left() + 15.0 + 9.0, sb.center().y), 18.0, p.text);
    let inner = Rect::from_min_max(pos2(sb.left() + 47.0, sb.center().y - 10.0), pos2(sb.right() - 17.0, sb.center().y + 11.0));
    let fid = font(14.0, W::Regular);
    let edit = egui::TextEdit::singleline(&mut q)
        .id(eid)
        .frame(false)
        .font(fid.clone())
        .text_color(p.text)
        .hint_text(egui::RichText::new("Search").color(p.text2).font(fid))
        .margin(egui::Margin::ZERO)
        .desired_width(inner.width());
    page.ui.put(inner, edit);
    ctx.data_mut(|d| d.insert_temp(qid, q.clone()));
    let ql = q.to_lowercase();

    let apps = live_apps(app);
    let mut y = sb.bottom();
    let mut any = false;
    let mut open_app: Option<String> = None;
    for cat in CATEGORIES {
        let list: Vec<&blocker::AppStat> = apps.iter().filter(|a| app_category(a) == cat && (ql.is_empty() || a.name.to_lowercase().contains(&ql))).collect();
        if list.is_empty() {
            continue;
        }
        any = true;
        let gid = Id::new(("app-group-open", cat));
        let stored: bool = ctx.data(|d| d.get_temp(gid)).unwrap_or(true);
        let open = !ql.is_empty() || stored;
        y += 12.0;
        // .app-group-head
        let head = Rect::from_min_size(pos2(x, y), vec2(w, 51.0));
        let hid = page.next_id("app-group");
        let hr = hit(page.ui, head, hid);
        hline(page.ui, head.left(), head.right(), head.bottom() - 1.0, p.line);
        let rot = tween(&ctx, hid.with("rot"), if open { 0.0 } else { 1.0 }, 0.12, ease_out) * -std::f32::consts::FRAC_PI_2;
        let c = pos2(head.left() + 6.5, head.center().y - 0.5);
        let (sn, cs) = rot.sin_cos();
        let pts: Vec<Pos2> = [(-5.5, -3.5), (0.0, 2.5), (5.5, -3.5)].iter().map(|(dx, dy)| c + vec2(dx * cs - dy * sn, dx * sn + dy * cs)).collect();
        page.ui.painter().add(Shape::line(pts, Stroke::new(1.4_f32, p.text2)));
        text_mid(page.ui, head.left() + 31.0, head.center().y, txt(cat, 22.0, W::Bold, p.text));
        let count = list.len().to_string();
        let ct = txt(&count, 12.0, W::Regular, p.text3);
        let cw = text_size(page.ui, &ct).x;
        text_mid(page.ui, head.right() - cw, head.center().y, ct);
        if hr.clicked() {
            ctx.data_mut(|d| d.insert_temp(gid, !stored));
        }
        y = head.bottom();
        if open {
            for a in list {
                y += 6.0;
                let r = Rect::from_min_size(pos2(x, y), vec2(w, 60.0));
                let iid = page.next_id("app-item");
                let resp = hit(page.ui, r, iid);
                let h = anim::hover(&ctx, iid, resp.hovered(), 0.15);
                frame(page.ui, r, 10.0, mix(p.s2, p.bg, h), p.line);
                app_badge(page.ui, pos2(r.left() + 32.0 + 12.0, r.center().y), 24.0, app_category(a), &a.name);
                let nx = r.left() + 68.0;
                text_clip(page.ui, nx, r.top() + 7.2 + 10.15, r.right() - 30.0 - nx, txt(&a.name, 14.0, W::Semibold, p.text));
                // `.app-item-marks`: the ads / trackers colours apply only
                // inside `.data-metrics`, so here every figure is text-2.
                let segs: Vec<Seg> = metric_segs(&p, a.ads, a.trackers, a.requests).into_iter().map(|(t, _, sep)| (t, p.text2, sep)).collect();
                paint_segs(page.ui, nx, r.top() + 32.5 + 10.15, &segs, 14.0, 10.0);
                chevron(page.ui, pos2(r.right() - 1.0 - 4.5, r.center().y), mix(p.text, p.text2, h), 0.0);
                if resp.clicked() {
                    open_app = Some(a.name.clone());
                }
                y = r.bottom();
            }
        }
        // Collapsed margins: the last item's 6, the group's 10 and the next
        // group's 12 give 12 between groups (added at the next head) and 10
        // after the last one.
    }
    if any {
        page.y = y + 10.0;
    } else {
        text_at(page.ui, pos2(x, sb.bottom() + 20.0), txt("No app traffic yet. Turn on protection and browse.", 12.5, W::Regular, p.text3).lh(19.0));
        page.y = sb.bottom() + 39.0;
    }
    if let Some(name) = open_app {
        open_stats_app(app, &ctx, &name);
    }
}

// ---------------------------------------------------------------------------
// App settings
// ---------------------------------------------------------------------------

fn settings_menu(app: &mut App, anchor: Rect) {
    app.open_menu(
        anchor,
        210.0,
        vec![
            MenuItem::new("Import settings", run(import_settings)),
            MenuItem::new("Export settings", run(export_settings)),
            MenuItem::sep(),
            MenuItem::new(
                "Reset all",
                run(|app| {
                    app.dialog(
                        "Reset all settings",
                        &["All CleanNet settings will be reset to their default values. This cannot be undone."],
                        vec![btn("Cancel", Kind::Secondary, ModalAct::Close), btn("Reset all", Kind::Danger, run(|app| with_parental_password(app, reset_all)))],
                    );
                }),
            )
            .danger(),
        ],
    );
}

/// The `reset-all` confirmation.
fn reset_all(app: &mut App) {
    let shot = app.shot_mode();
    app.s = crate::state::Settings::default();
    app.persist();
    app.close_modal();
    app.go("settings/app");
    if !shot {
        // Reset returns protection to its opt-in default instead of
        // silently starting the proxy again.
        app.stop_blocking();
        app.configure();
    }
    app.notify("All settings were reset");
}

fn parental_locked(app: &App) -> bool {
    app.s.parental.password_protected && !app.s.parental.password_hash.is_empty()
}

fn password_digest(text: &str) -> String {
    ring::digest::digest(&ring::digest::SHA256, text.as_bytes()).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// `withParentalPassword(action)` for the reset: asks for the parental
/// control password first when one is set.
fn with_parental_password(app: &mut App, action: fn(&mut App)) {
    if !parental_locked(app) {
        action(app);
        return;
    }
    app.custom_dialog("Parental control password", 440.0, password_dialog);
}

fn password_dialog(app: &mut App, ui: &mut Ui) {
    let p = app.p;
    let ctx = ui.ctx().clone();
    let did = draft_id(app, "parental-password-check-draft");
    let mut value: String = ctx.data(|d| d.get_temp(did)).unwrap_or_default();
    let x = ui.max_rect().left();
    let w = ui.max_rect().width();
    let y0 = ui.max_rect().top();
    let mut page = Page::new(ui, p, x, w, y0, Id::new("parental-password-check-dlg"));
    let s = text_at(page.ui, pos2(x, page.y), txt("Enter the Parental control password.", 14.0, W::Regular, p.text2).wrap(w).lh(20.0));
    page.y += s.y + 12.0;
    let eid = Id::new("parental-password-check");
    let resp = text_input_ex(page.ui, &p, Rect::from_min_size(pos2(x, page.y), vec2(w, 38.0)), &mut value, "Password", eid, false, true);
    if !ctx.memory(|m| m.focused().is_some()) {
        resp.request_focus();
    }
    let enter = resp.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter));
    page.y += 38.0;
    let clicked = page.actions(&[("Cancel", Kind::Secondary), ("Continue", Kind::Primary)]);
    page.finish();
    ctx.data_mut(|d| d.insert_temp(did, value.clone()));
    if clicked == Some(0) {
        ctx.data_mut(|d| d.remove::<String>(did));
        app.close_modal();
    } else if clicked == Some(1) || enter {
        let ok = !app.s.parental.password_salt.is_empty() && password_digest(&format!("{}:{}", app.s.parental.password_salt, value)) == app.s.parental.password_hash;
        if ok {
            ctx.data_mut(|d| d.remove::<String>(did));
            app.close_modal();
            reset_all(app);
        } else {
            app.toast(&ctx, "Incorrect password");
        }
    }
}

fn export_text(app: &App) -> String {
    // Keys in the web's order (`json!` would sort them).
    #[derive(serde::Serialize)]
    struct Module<'a> {
        id: &'a str,
        on: bool,
    }
    #[derive(serde::Serialize)]
    struct Export<'a> {
        version: &'a str,
        settings: &'a crate::state::AppSettings,
        modules: Vec<Module<'a>>,
        protection: bool,
    }
    let data = Export {
        version: &app.version,
        settings: &app.s.settings,
        modules: app.s.modules.iter().map(|m| Module { id: &m.id, on: m.on }).collect(),
        protection: app.s.protection,
    };
    serde_json::to_string_pretty(&data).unwrap_or_default()
}

/// `exportSettings()`.
pub(crate) fn export_settings(app: &mut App) {
    app.custom_dialog_plain("Export settings", 440.0, export_dialog);
}

/// Per-opening key for a dialog draft (drafts start fresh each time).
fn draft_id(app: &App, name: &str) -> Id {
    Id::new((name.to_string(), app.modal.as_ref().map(|m| m.opened.to_bits()).unwrap_or(0)))
}

fn export_dialog(app: &mut App, ui: &mut Ui) {
    let p = app.p;
    let ctx = ui.ctx().clone();
    let did = draft_id(app, "export-text");
    if ctx.data(|d| d.get_temp::<String>(did)).is_none() {
        let t = export_text(app);
        ctx.data_mut(|d| d.insert_temp(did, t));
    }
    let mut text: String = ctx.data(|d| d.get_temp(did)).unwrap_or_default();
    let x = ui.max_rect().left();
    let w = ui.max_rect().width();
    let y0 = ui.max_rect().top();
    let mut page = Page::new(ui, p, x, w, y0, Id::new("export-dlg"));
    let s = text_at(page.ui, pos2(x, page.y), txt("Copy this configuration and keep it somewhere safe.", 14.0, W::Regular, p.text2).wrap(w).lh(20.0));
    page.y += s.y + 16.0; // p margin 8 + textarea margin-top 8
    text_area_look(page.ui, &p, Rect::from_min_size(pos2(x, page.y), vec2(w, 180.0)), &mut text, "", Id::new("export-text-area"), AreaLook::legacy_grey());
    page.y += 180.0 + 5.3; // an inline-block textarea sits on a text baseline
    let clicked = page.actions(&[("Close", Kind::Secondary), ("Copy", Kind::Primary)]);
    page.finish();
    ctx.data_mut(|d| d.insert_temp(did, text.clone()));
    match clicked {
        Some(0) => app.close_modal(),
        Some(1) => {
            ctx.copy_text(text);
            app.toast(&ctx, "Settings copied to clipboard");
        }
        _ => {}
    }
}

/// `importSettings()`: pick a JSON export and merge it.
fn import_settings(app: &mut App) {
    if app.shot_mode() {
        return;
    }
    let owner = crate::win::hwnd();
    let tx = app.backend.tx.clone();
    std::thread::spawn(move || {
        let Some(path) = pick_json_file(owner) else { return };
        let text = std::fs::read_to_string(&path);
        let _ = tx.send(Msg::Apply(Box::new(move |app| match text {
            Ok(t) => apply_import(app, &t),
            Err(_) => app.notify("That file is not a valid settings export."),
        })));
    });
}

fn apply_import(app: &mut App, text: &str) {
    let Ok(data) = serde_json::from_str::<serde_json::Value>(text) else {
        app.notify("That file is not a valid settings export.");
        return;
    };
    let launch_before = app.s.settings.launch;
    if let Some(new) = data.get("settings").and_then(|v| v.as_object()) {
        let mut cur = serde_json::to_value(&app.s.settings).unwrap_or_else(|_| serde_json::json!({}));
        if let Some(obj) = cur.as_object_mut() {
            for (k, v) in new {
                obj.insert(k.clone(), v.clone());
            }
        }
        match serde_json::from_value::<crate::state::AppSettings>(cur) {
            Ok(s) => app.s.settings = s,
            Err(_) => {
                app.notify("That file is not a valid settings export.");
                return;
            }
        }
    }
    if let Some(mods) = data.get("modules").and_then(|v| v.as_array()) {
        for m in app.s.modules.iter_mut() {
            if let Some(f) = mods.iter().find(|x| x.get("id").and_then(|i| i.as_str()) == Some(m.id.as_str())) {
                m.on = f.get("on").and_then(|o| o.as_bool()).unwrap_or(false);
            }
        }
    }
    let protection_before = app.s.protection;
    if let Some(on) = data.get("protection").and_then(|v| v.as_bool()) {
        app.s.protection = on;
    }
    app.persist();
    app.push_flags();
    app.configure();
    if app.s.protection != protection_before {
        if app.s.protection {
            app.start_blocking();
        } else {
            app.stop_blocking();
        }
    }
    if app.s.settings.launch != launch_before {
        let on = app.s.settings.launch;
        app.backend.call(move || cleannet::system::set_launch_at_startup(on), move |app, r| match r {
            Ok(()) => app.launch_at_startup = on,
            Err(e) => app.notify(e),
        });
    }
    app.notify("Settings imported");
}

/// The Windows "Open" dialog, filtered to JSON files.
fn pick_json_file(owner: isize) -> Option<std::path::PathBuf> {
    crate::filedlg::run(owner, "Import settings", "Settings (*.json)\0*.json\0All files (*.*)\0*.*", "", false)
}

/// `.pref-row` frame; returns its rect.
fn pref_row(page: &mut Page, h: f32, title: &str) -> Rect {
    let p = page.p;
    let r = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, h));
    frame(page.ui, r, 13.0, p.s1, p.line);
    text_mid(page.ui, r.left() + 19.0, r.center().y, txt(title, 15.0, W::Regular, p.text));
    page.y += h + 10.0;
    r
}

fn set_accent(app: &mut App, color: &str) {
    app.s.settings.accent = normalized_accent(color);
    app.persist();
}

fn toggle_launch(app: &mut App, ctx: &egui::Context) {
    let next = !app.s.settings.launch;
    if app.shot_mode() {
        app.s.settings.launch = next;
        app.persist();
        return;
    }
    let _ = ctx;
    app.backend.call(move || cleannet::system::set_launch_at_startup(next), move |app, r| match r {
        Ok(()) => {
            app.s.settings.launch = next;
            app.launch_at_startup = next;
            app.persist();
            app.notify(if next { format!("CleanNet will start with {PLATFORM}") } else { "Startup entry removed".to_string() });
        }
        Err(e) => app.notify(e),
    });
}

pub fn app_settings(app: &mut App, page: &mut Page) {
    let p = page.p;
    let ctx = page.ui.ctx().clone();
    let kb = Rect::from_min_size(pos2(page.x + page.w - 36.0, page.y + 1.0), vec2(36.0, 36.0));
    if back_row(app, page) {
        return;
    }
    if round_button(page, kb, "kebab", 18.0, p.text, "settings-menu").clicked() {
        settings_menu(app, kb);
    }
    page.title("App settings");
    page.subtitle("Appearance, startup and maintenance.");

    // Launch at startup.
    let r = pref_row(page, 54.0, "Launch CleanNet at system startup");
    let sid = page.next_id("launch");
    if switch_at(page.ui, &p, pos2(r.right() - 19.0 - 38.0, r.center().y - 11.0), app.s.settings.launch, sid).clicked() {
        toggle_launch(app, &ctx);
    }

    // Theme.
    let r = pref_row(page, 61.0, "Theme");
    let themes = ["System", "Light", "Dark"];
    let widths: Vec<f32> = themes.iter().map(|t| text_size(page.ui, &txt(t, 13.0, W::Semibold, p.text)).x + 24.0).collect();
    let total = widths.iter().sum::<f32>() + 4.0 * (themes.len() as f32 - 1.0) + 10.0;
    let seg = Rect::from_min_size(pos2(r.right() - 19.0 - total, r.center().y - 19.5), vec2(total, 39.0));
    frame(page.ui, seg, 10.0, p.bg, p.line);
    let mut sx = seg.left() + 5.0;
    let mut picked: Option<&str> = None;
    for (i, t) in themes.iter().enumerate() {
        let br = Rect::from_min_size(pos2(sx, seg.top() + 5.0), vec2(widths[i], 29.0));
        let id = page.next_id("seg");
        let resp = hit(page.ui, br, id);
        let active = app.s.settings.theme == *t;
        let k = tween(&ctx, id.with("on"), if active { 1.0 } else { 0.0 }, 0.18, ease_out);
        let h = anim::hover(&ctx, id, resp.hovered() && !active, 0.15);
        if h > 0.01 {
            fill(page.ui, br, 7.0, fade(p.s2, h));
        }
        if k > 0.01 {
            fill(page.ui, br, 7.0, fade(p.accent, k));
        }
        label_center(page.ui, br, txt(t, 13.0, W::Semibold, mix(p.accent_contrast, mix(p.text, p.text2, h), k)));
        if resp.clicked() {
            picked = Some(t);
        }
        sx += widths[i] + 4.0;
    }
    if let Some(t) = picked {
        app.s.settings.theme = t.to_string();
        app.persist();
    }

    // Accent colour.
    let r = pref_row(page, 54.0, "Accent color");
    let current = normalized_accent(&app.s.settings.accent).to_lowercase();
    let custom = Rect::from_center_size(pos2(r.right() - 19.0 - 14.0, r.center().y), vec2(28.0, 28.0));
    let mut cx = custom.left() - 8.0 - 12.0 - (ACCENT_PRESETS.len() as f32 - 1.0) * 32.0;
    let mut chosen: Option<&str> = None;
    for (name, color) in ACCENT_PRESETS {
        let c = pos2(cx, r.center().y);
        let id = page.next_id("swatch");
        let resp = hit(page.ui, Rect::from_center_size(c, vec2(24.0, 24.0)), id).on_hover_text(name);
        let col = hex(color);
        let sel = current == color;
        let k = tween(&ctx, id.with("sel"), if sel { 1.0 } else { 0.0 }, 0.18, ease_out);
        let hv = anim::hover(&ctx, id, resp.hovered(), 0.15);
        let grow = 1.0 + 0.08 * hv;
        if k > 0.01 {
            page.ui.painter().circle_filled(c, 14.0 * grow, fade(col, k));
            page.ui.painter().circle_filled(c, 12.0 * grow, fade(Color32::WHITE, k));
        }
        page.ui.painter().circle_filled(c, (12.0 - 2.0 * k) * grow, col);
        if resp.clicked() {
            chosen = Some(color);
        }
        cx += 32.0;
    }
    let cid = page.next_id("accent-custom");
    let cresp = hit(page.ui, custom, cid).on_hover_text("Custom accent color");
    page.ui.painter().circle_filled(custom.center(), 14.0, p.line2);
    page.ui.painter().circle_filled(custom.center(), 13.0, hex(&current));
    if let Some(c) = chosen {
        set_accent(app, c);
    }
    if cresp.clicked() {
        ctx.data_mut(|d| d.insert_temp(Id::new("accent-custom-draft"), hex(&current)));
        app.custom_dialog("Custom accent color", 360.0, accent_dialog);
    }

    page.y -= 10.0;
    hint(page, 18.0, "This build has no automatic update service. Filter subscriptions are refreshed from the Updates screen.");
    page.y += 16.0;

    // .settings-group: two columns.
    let (x0, w0, gap0) = (page.x, page.w, page.row_gap);
    let cw = (w0 - 10.0) / 2.0;
    page.row_gap = 10.0;
    let rows: [(&str, &str, &str, &str); 3] = [
        ("filter-editor", "code", "Filter editor", "Manage filters and user rules"),
        ("settings/network", "globe", "Network", "Set up proxy server and HTTPS filtering"),
        ("settings/advanced", "settings2", "Advanced", "For expert users only"),
    ];
    let y0 = page.y;
    let mut target: Option<&str> = None;
    for (i, (screen, ic, title, desc)) in rows.iter().enumerate() {
        page.x = x0 + (i % 2) as f32 * (cw + 10.0);
        page.w = cw;
        page.y = y0 + (i / 2) as f32 * 79.0;
        if page.row(RowSpec::new(title).desc(desc).icon(ic, false).trailing(Trailing::Chevron).clickable()).clicked() {
            target = Some(screen);
        }
    }
    page.x = x0;
    page.w = w0;
    page.row_gap = gap0;
    page.y = y0 + 79.0 + 69.0;
    if let Some(s) = target {
        app.go(s);
    }
}

fn accent_dialog(app: &mut App, ui: &mut Ui) {
    let p = app.p;
    let ctx = ui.ctx().clone();
    let did = Id::new("accent-custom-draft");
    let mut color: Color32 = ctx.data(|d| d.get_temp(did)).unwrap_or(p.accent);
    let x = ui.max_rect().left();
    let w = ui.max_rect().width();
    let y0 = ui.max_rect().top();
    let picker = Rect::from_min_size(pos2(x, y0), vec2(w, 230.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(picker), |ui| {
        ui.spacing_mut().slider_width = w - 40.0;
        egui::widgets::color_picker::color_picker_color32(ui, &mut color, egui::widgets::color_picker::Alpha::Opaque);
    });
    ctx.data_mut(|d| d.insert_temp(did, color));
    let mut page = Page::new(ui, p, x, w, y0 + 230.0, Id::new("accent-dlg"));
    let hexs = format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b());
    page.ui.painter().circle_filled(pos2(x + 12.0, page.y + 12.0), 12.0, color);
    text_mid(page.ui, x + 34.0, page.y + 12.0, txt(&hexs, 13.5, W::Mono, p.text));
    page.y += 24.0;
    let clicked = page.actions(&[("Cancel", Kind::Secondary), ("Apply", Kind::Primary)]);
    page.finish();
    match clicked {
        Some(0) => app.close_modal(),
        Some(1) => {
            set_accent(app, &hexs);
            app.close_modal();
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Network and HTTPS filtering
// ---------------------------------------------------------------------------

fn system_proxy_active(app: &App) -> bool {
    app.live.as_ref().is_some_and(|l| l.system_proxy)
}

/// `toggle-system-proxy`.
fn toggle_system_proxy(app: &mut App) {
    if app.shot_mode() {
        return;
    }
    if system_proxy_active(app) {
        app.guard(|app| app.backend.send(Job::SystemProxy(false)));
    } else if !app.s.protection || !app.live.as_ref().is_some_and(|l| l.running) {
        app.s.protection = true;
        app.persist();
        app.start_blocking();
    } else {
        app.backend.send(Job::SystemProxy(true));
    }
}

/// `set_proxy_port` and its toast.
fn set_port(app: &mut App, wanted: u16, reset: bool) {
    if app.shot_mode() {
        app.s.network.port = wanted;
        app.persist();
        return;
    }
    app.backend.call(
        move || blocker::rebind(wanted),
        move |app, r| match r {
            Ok(st) => {
                if st.port != 0 {
                    app.s.network.port = st.port;
                }
                let got = st.port;
                app.live = Some(st);
                let msg = if reset {
                    format!("Proxy port reset to {}.", app.s.network.port)
                } else if got != wanted {
                    format!("Port {wanted} is busy; using {got}.")
                } else {
                    format!("Proxy port changed to {}.", app.s.network.port)
                };
                app.persist();
                app.notify(msg);
            }
            Err(e) => app.notify(e),
        },
    );
}

fn set_https_filtering(app: &mut App, on: bool) {
    app.s.network.https_filtering = on;
    app.persist();
    if !app.shot_mode() {
        app.backend.call(move || blocker::set_https_filtering(on), |app, st| app.live = Some(st));
    }
}

pub fn network(app: &mut App, page: &mut Page) {
    let p = page.p;
    let ctx = page.ui.ctx().clone();
    if back_row(app, page) {
        return;
    }
    page.title("Network");
    let active = system_proxy_active(app);
    let port = if app.s.network.port == 0 { 49037 } else { app.s.network.port };
    let (_, sw) = net_row(
        page,
        "Use CleanNet as an HTTP proxy",
        "All traffic passing through this proxy will be filtered. The proxy binds to 127.0.0.1 only, so other devices on the local network cannot use it.",
        None,
        active,
        false,
    );
    if sw.clicked() {
        toggle_system_proxy(app);
    }
    page.y += 38.0;
    text_at(page.ui, pos2(page.x, page.y), txt("Port", 13.0, W::Regular, p.text2).lh(18.85));
    page.y += 35.8;

    // .port-wrap
    let r = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, 48.0));
    let eid = Id::new("network-port");
    let did = Id::new("network-port-draft");
    let focused = ctx.memory(|m| m.has_focus(eid));
    let mut draft: String = if focused { ctx.data(|d| d.get_temp(did)).unwrap_or_else(|| port.to_string()) } else { port.to_string() };
    let f = anim::hover(&ctx, eid.with("focus"), focused, 0.15);
    if f > 0.01 {
        page.ui.painter().rect_filled(r.expand(3.0), cr(13.0), fade(p.accent_soft, f));
    }
    frame(page.ui, r, 10.0, p.bg, mix(p.accent, p.line2, f));
    let inner = Rect::from_min_max(pos2(r.left() + 16.0, r.center().y - 10.0), pos2(r.right() - 46.0, r.center().y + 11.0));
    let edit = egui::TextEdit::singleline(&mut draft).id(eid).frame(false).font(font(15.0, W::Regular)).text_color(p.text).margin(egui::Margin::ZERO).desired_width(inner.width());
    let resp = page.ui.put(inner, edit);
    ctx.data_mut(|d| d.insert_temp(did, draft.clone()));
    if resp.lost_focus() {
        if let Ok(v) = draft.trim().parse::<f64>() {
            if v.is_finite() && (1024.0..=65535.0).contains(&v) {
                let wanted = v.floor() as u16;
                if wanted != port {
                    set_port(app, wanted, false);
                }
            }
        }
    }
    let cb = Rect::from_min_size(pos2(r.right() - 8.0 - 32.0, r.top() + 8.0), vec2(32.0, 32.0));
    let cid = page.next_id("reset-port");
    let cr_ = hit(page.ui, cb, cid).on_hover_text("Reset port");
    let ch = anim::hover(&ctx, cid, cr_.hovered(), 0.15);
    fill(page.ui, cb, 6.0, fade(p.s2, ch));
    icon(page.ui, "close", cb.center(), 18.0, mix(p.text, p.text2, ch));
    if cr_.clicked() {
        set_port(app, 49037, true);
    }
    page.y += 48.0 + 10.0;

    let (row, sw) = net_row(page, "HTTPS filtering", "Filters traffic sent over HTTPS", None, app.s.network.https_filtering, true);
    if sw.clicked() {
        let on = !app.s.network.https_filtering;
        set_https_filtering(app, on);
    } else if row.clicked() {
        app.go("settings/network/https");
    }
    let text = if active {
        format!("Filtering through 127.0.0.1:{port} with the {PLATFORM} system proxy.")
    } else {
        "The system proxy is not applied. Turn on protection or the proxy switch to filter browser traffic.".to_string()
    };
    hint(page, 18.0, &text);
}

/// Run a certificate command off the UI thread and store the new info.
fn ca_command(app: &mut App, ctx: &egui::Context, f: fn() -> Result<cleannet::certs::CaInfo, String>, ok: fn(&cleannet::certs::CaInfo) -> String, err_prefix: &'static str) {
    if app.shot_mode() {
        return;
    }
    app.backend.spawn(ctx, f, move |app, r| match r {
        Ok(info) => {
            app.notify(ok(&info));
            app.ca_info = Some(info);
            refresh_status(app);
        }
        Err(e) => app.notify(format!("{err_prefix}{e}")),
    });
}

pub fn https_filtering(app: &mut App, page: &mut Page) {
    let p = page.p;
    let ctx = page.ui.ctx().clone();
    if back_row(app, page) {
        return;
    }
    let filtering = app.s.network.https_filtering;
    if page.title_switch("HTTPS filtering", filtering).clicked() {
        set_https_filtering(app, !filtering);
    }
    page.y += 4.0;
    page.subtitle("Filters traffic sent over HTTPS");
    let (x, w) = (page.x, page.w);

    if !filtering {
        let r = Rect::from_min_size(pos2(x, page.y), vec2(w, 70.0));
        frame(page.ui, r, 12.0, alpha(p.warn, 0.08), alpha(p.warn, 0.38));
        let bw = button_width(page.ui, "Enable", None, 13.5);
        let tw = r.width() - 38.0 - 16.0 - bw;
        text_at(page.ui, pos2(r.left() + 19.0, r.top() + 15.0), txt("HTTPS filtering is off. Enable it for the best ad blocking quality", 14.0, W::Semibold, p.text).wrap(tw).lh(20.0));
        text_at(page.ui, pos2(r.left() + 19.0, r.top() + 37.0), txt("Turn on HTTPS filtering above to block ads and trackers over HTTPS.", 12.5, W::Regular, p.text2).wrap(tw).lh(18.0));
        let id = page.next_id("enable-https");
        if button_at(page.ui, &p, Rect::from_min_size(pos2(r.right() - 19.0 - bw, r.center().y - 18.0), vec2(bw, 36.0)), "Enable", None, Kind::Primary, true, id).clicked() {
            set_https_filtering(app, true);
        }
        page.y += 70.0 + 16.0;
    }

    let decrypt = app.s.network.https_decrypt;
    let (_, sw) = net_row(
        page,
        "Decrypt HTTPS traffic",
        "Inspects HTTPS requests using CleanNet's local root certificate to block URL-path ads, strip tracking parameters, enforce SafeSearch, apply privacy headers, and block malicious downloads.",
        None,
        decrypt,
        false,
    );
    if sw.clicked() {
        let on = !decrypt;
        app.s.network.https_decrypt = on;
        app.persist();
        if !app.shot_mode() {
            app.backend.call(move || blocker::set_https_decrypt(on), |app, st| app.live = Some(st));
        }
    }

    // Security certificate.
    page.y += 24.0;
    text_at(page.ui, pos2(x, page.y), txt("Security certificate", 16.0, W::Semibold, p.text).lh(21.0));
    page.y += 29.0;
    let ca = app.ca_info.clone().unwrap_or(cleannet::certs::CaInfo {
        exists: false,
        installed: false,
        subject: "CleanNet Personal CA".into(),
        fingerprint: String::new(),
        pem_path: String::new(),
        cer_path: String::new(),
        install_note: String::new(),
    });
    let decrypt_active = filtering && decrypt && ca.installed;
    let ctop = page.y;
    let slot = bg_slot(page.ui);
    let ix = x + 19.0;
    let iw = w - 38.0;
    let mut y = ctop + 17.0;
    let (badge, bfg) = if ca.installed {
        ("Installed & trusted", p.accent_text)
    } else if ca.exists {
        ("Generated, not trusted yet", p.bad)
    } else {
        ("Not installed", p.bad)
    };
    let base = if ca.installed { p.accent } else { p.bad };
    let bt = txt(badge, 12.0, W::Semibold, bfg);
    let bw = text_size(page.ui, &bt).x + 22.0;
    let br = Rect::from_min_size(pos2(ix, y), vec2(bw, 25.4));
    frame(page.ui, br, 12.7, alpha(base, 0.14), alpha(base, 0.32));
    label_center(page.ui, br, bt);
    let mode = if decrypt_active {
        "Full HTTPS decryption active"
    } else if filtering {
        "Domain-level CONNECT blocking active"
    } else {
        "HTTPS filtering off"
    };
    text_mid(page.ui, br.right() + 10.0, br.center().y, txt(mode, 12.5, W::Regular, p.text2));
    y += 25.4 + 10.0;
    // .cert-meta
    let meta = |page: &mut Page, y: f32, label: &str, value: &str, code: bool| -> f32 {
        let lt = txt(label, 12.5, W::Bold, p.text);
        let ls = text_at(page.ui, pos2(ix, y), lt.lh(18.125));
        let vx = ix + ls.x + 4.0;
        let vt = if code { txt(value, 11.5, W::Mono, p.text2).lh(16.675) } else { txt(value, 12.5, W::Regular, p.text).lh(18.125) };
        let vs = text_at(page.ui, pos2(vx, y + if code { 2.0 } else { 0.0 }), vt.wrap(ix + iw - vx));
        vs.y.max(18.1)
    };
    let subject = if ca.subject.is_empty() { "CleanNet Personal CA".to_string() } else { ca.subject.clone() };
    y += meta(page, y, "Authority:", &subject, false);
    if !ca.fingerprint.is_empty() {
        y += 4.0;
        y += meta(page, y, "SHA-256:", &ca.fingerprint, true) + 0.6;
    }
    if !ca.pem_path.is_empty() {
        y += 4.0;
        y += meta(page, y, "Certificate file:", &ca.pem_path, true) + 0.6;
    }
    if !ca.install_note.is_empty() {
        y += 8.0;
        y += text_at(page.ui, pos2(ix, y), txt(&ca.install_note, 12.5, W::Regular, p.text3).wrap(iw.min(504.0)).lh(19.0)).y;
    }
    y += 14.0;
    let install_label = if ca.installed { "Reinstall certificate" } else { "Install certificate" };
    let mut items: Vec<(&str, Kind, f32)> = vec![(install_label, Kind::Primary, 196.0)];
    if ca.installed {
        items.push(("Remove certificate", Kind::Secondary, 0.0));
    }
    items.push(("Open certificate folder", Kind::Secondary, 0.0));
    items.push(("Regenerate CA", Kind::Secondary, 0.0));
    let clicked = button_row(page, ix, y, &items, 8.0).map(|i| items[i].0);
    let cbottom = y + 36.0 + 17.0;
    bg_fill(page.ui, slot, Rect::from_min_max(pos2(x, ctop), pos2(x + w, cbottom)), 12.0, Color32::TRANSPARENT, p.line);
    match clicked {
        Some("Install certificate") | Some("Reinstall certificate") => {
            if !app.shot_mode() {
                app.toast(&ctx, "Installing CleanNet Personal CA certificate...");
                ca_command(
                    app,
                    &ctx,
                    cleannet::certs::install_ca,
                    |info| {
                        if info.installed {
                            "CleanNet Personal CA installed and trusted.".into()
                        } else {
                            "Certificate generated. Review the note to finish trusting it.".into()
                        }
                    },
                    "Certificate install: ",
                );
            }
        }
        Some("Remove certificate") => ca_command(app, &ctx, cleannet::certs::remove_ca, |_| "CleanNet Personal CA removed from the trust store.".into(), "Remove certificate: "),
        Some("Regenerate CA") => ca_command(
            app,
            &ctx,
            cleannet::certs::regenerate_ca,
            |_| "Generated a new CleanNet Personal CA. Install it to enable HTTPS decryption.".into(),
            "Regenerate CA: ",
        ),
        Some("Open certificate folder") => {
            if !app.shot_mode() {
                app.backend.call(cleannet::system::open_ca_folder, |app, r| {
                    if let Err(e) = r {
                        app.notify(e);
                    }
                });
            }
        }
        _ => {}
    }

    // .section-sep and the allowlist.
    page.y = cbottom + 26.0;
    fill(page.ui, Rect::from_min_size(pos2(x, page.y), vec2(w, 1.0)), 0.0, p.s2);
    page.y += 7.0;
    let n = app.s.network.allowlist.len();
    let desc = if app.s.network.allowlist_enabled { format!("HTTPS traffic isn't filtered for {n} websites") } else { "Website allowlisting is disabled".to_string() };
    let (_, sw) = net_row(page, "Website allowlist", &desc, None, app.s.network.allowlist_enabled, false);
    if sw.clicked() {
        app.s.network.allowlist_enabled = !app.s.network.allowlist_enabled;
        app.persist();
        app.configure();
    }
    page.y += 14.0;
    let lid = page.next_id("edit-allowlist");
    if link_at(page.ui, &p, pos2(x, page.y), "Edit website allowlist", 13.0, lid).clicked() {
        let text = app.s.network.allowlist.join("\n");
        ctx.data_mut(|d| d.insert_temp(Id::new("allowlist-text"), text));
        app.custom_dialog_plain("Website allowlist", 440.0, allowlist_dialog);
    }
    page.y += 18.85;
}

fn allowlist_dialog(app: &mut App, ui: &mut Ui) {
    let p = app.p;
    let ctx = ui.ctx().clone();
    let did = Id::new("allowlist-text");
    let mut text: String = ctx.data(|d| d.get_temp(did)).unwrap_or_default();
    let x = ui.max_rect().left();
    let w = ui.max_rect().width();
    let y0 = ui.max_rect().top();
    let mut page = Page::new(ui, p, x, w, y0, Id::new("allowlist-dlg"));
    let s = text_at(page.ui, pos2(x, page.y), txt("One domain per line. Domains listed here are allowed through the proxy.", 14.0, W::Regular, p.text2).wrap(w).lh(20.0));
    page.y += s.y + 16.0; // p margin 8 + textarea margin-top 8
    text_area_look(page.ui, &p, Rect::from_min_size(pos2(x, page.y), vec2(w, 160.0)), &mut text, "", Id::new("allowlist-text-area"), AreaLook::legacy_grey());
    page.y += 160.0 + 5.3; // an inline-block textarea sits on a text baseline
    let clicked = page.actions(&[("Cancel", Kind::Secondary), ("Save", Kind::Primary)]);
    page.finish();
    ctx.data_mut(|d| d.insert_temp(did, text.clone()));
    match clicked {
        Some(0) => app.close_modal(),
        Some(1) => {
            let mut list: Vec<String> = Vec::new();
            for line in text.lines() {
                let s = line.trim().to_lowercase();
                if !s.is_empty() && !list.contains(&s) {
                    list.push(s);
                }
            }
            app.s.network.allowlist = list;
            app.persist();
            app.close_modal();
            app.configure();
            app.toast(&ctx, "Website allowlist saved");
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Advanced
// ---------------------------------------------------------------------------

fn push_advanced(app: &App) {
    if !app.shot_mode() {
        let a = &app.s.advanced;
        app.backend.send(Job::Advanced { java: a.block_java, flash: a.block_flash, har: a.capture_har });
    }
}

/// `open-data`.
fn open_data(app: &App, kind: &'static str) {
    if app.shot_mode() {
        return;
    }
    app.backend.call(
        move || cleannet::system::open_data_folder(kind.to_string()),
        |app, r| match r {
            Ok(path) if !path.is_empty() => app.notify(format!("Opened {path}")),
            Ok(_) => app.notify("Data folder opened"),
            Err(e) => app.notify(e),
        },
    );
}

/// `create-diagnostic`.
fn create_diagnostic(app: &App) {
    if app.shot_mode() {
        // Screenshots show the dialog without writing a report.
        app.backend.call(String::new, |app, path| open_diagnostic(app, path));
        return;
    }
    app.backend.call(cleannet::system::create_diagnostic_report, |app, r| match r {
        Ok(path) => open_diagnostic(app, path),
        Err(e) => app.notify(e),
    });
}

/// The report's path, for the open "Diagnostic report" dialog.
static DIAGNOSTIC_PATH: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn open_diagnostic(app: &mut App, path: String) {
    *DIAGNOSTIC_PATH.lock().unwrap_or_else(|e| e.into_inner()) = path;
    app.custom_dialog_plain("Diagnostic report", 440.0, diagnostic_dialog);
}

fn diagnostic_dialog(app: &mut App, ui: &mut Ui) {
    let p = app.p;
    let path = DIAGNOSTIC_PATH.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let shown = if path.is_empty() { "support folder".to_string() } else { path };
    let x = ui.max_rect().left();
    let w = ui.max_rect().width();
    let y0 = ui.max_rect().top();
    let mut page = Page::new(ui, p, x, w, y0, Id::new("diagnostic-dlg"));
    let para = |page: &mut Page, t: &str| {
        let s = text_at(page.ui, pos2(x, page.y), txt(t, 14.0, W::Regular, p.text2).wrap(w).lh(20.0));
        page.y += s.y + 8.0;
    };
    para(&mut page, "The report was written locally. Use the button below to open the support folder.");
    // `p.page-note > code`: Consolas 14 grows the line box to 21 px.
    let s = text_at(page.ui, pos2(x, page.y + 2.0), txt(&shown, 14.0, W::Mono, p.text2).wrap(w));
    page.y += (s.y + 4.0).max(21.0) + 8.0;
    para(&mut page, "The report contains proxy counters, app names and recent blocked domains. It is not uploaded.");
    page.y -= 8.0;
    let act = page.actions(&[("Open support folder", Kind::Secondary), ("Close", Kind::Primary)]);
    page.finish();
    match act {
        Some(0) => app.backend.call(
            || cleannet::system::open_data_folder("support".into()),
            |app, r| {
                if let Err(e) = r {
                    app.notify(e);
                }
            },
        ),
        Some(_) => app.close_modal(),
        None => {}
    }
}

/// `openFilteringLog()`.
pub(crate) fn open_filtering_log(app: &mut App) {
    app.custom_dialog_plain("Filtering log", 440.0, log_dialog);
}

fn log_dialog(app: &mut App, ui: &mut Ui) {
    let p = app.p;
    let recent: Vec<blocker::Activity> = app.live.as_ref().map(|l| l.recent.clone()).unwrap_or_default();
    let x = ui.max_rect().left();
    let w = ui.max_rect().width();
    let y0 = ui.max_rect().top();
    let mut page = Page::new(ui, p, x, w, y0, Id::new("log-dlg"));
    let intro = if recent.is_empty() { "No blocked requests have been recorded yet." } else { "Most recent requests blocked by the local proxy." };
    let s = text_at(page.ui, pos2(x, page.y), txt(intro, 14.0, W::Regular, p.text2).wrap(w).lh(20.0));
    page.y += s.y;
    if !recent.is_empty() {
        // `.log-list`: 10 px margin, scrolls past 300 px. `.log-row`: flex,
        // gap 12, padding 7 0, 12 / 17.4, line under; the domain fills and
        // ellipsizes, category · app wraps in 80 px, the time sits right in 80 px.
        page.y += 10.0;
        let lh = 17.4;
        let rows: Vec<_> = recent
            .iter()
            .map(|item| {
                let cat = if item.app.is_empty() { item.category.clone() } else { format!("{} · {}", item.category, item.app) };
                let cg = txt(&cat, 12.0, W::Regular, p.warn).wrap(80.0).lh(lh).galley(page.ui.ctx());
                let tg = txt(&local_time(item.at), 12.0, W::Regular, p.text2).wrap(80.0).lh(lh).galley(page.ui.ctx());
                let lines = cg.rows.len().max(tg.rows.len()).max(1) as f32;
                (item.domain.clone(), cg, tg, lines * lh + 14.0 + 1.0)
            })
            .collect();
        let total: f32 = rows.iter().map(|r| r.3).sum();
        let list_h = total.min(300.0);
        let rect = Rect::from_min_size(pos2(x, page.y), vec2(w, list_h));
        let mut child = page.ui.new_child(egui::UiBuilder::new().max_rect(rect));
        child.set_clip_rect(rect.intersect(child.clip_rect()));
        egui::ScrollArea::vertical().id_salt("log-list").max_height(list_h).auto_shrink([false, false]).show(&mut child, |ui| {
            let mut y = ui.max_rect().top();
            for (domain, cg, tg, h) in rows {
                let r = Rect::from_min_size(pos2(x, y), vec2(w, h));
                let top = r.top() + 7.0;
                let dw = w - 80.0 - 80.0 - 24.0;
                text_clip(ui, r.left(), top + lh / 2.0, dw, txt(&domain, 12.0, W::Regular, p.text));
                ui.painter().galley(pos2(r.left() + dw + 12.0, top), cg, p.warn);
                ui.painter().galley(pos2(r.right() - tg.size().x, top), tg, p.text2);
                hline(ui, r.left(), r.right(), r.bottom() - 1.0, p.line);
                y += h;
            }
            ui.advance_cursor_after_rect(Rect::from_min_max(pos2(x, ui.max_rect().top()), pos2(x + w, y)));
        });
        page.y += list_h;
    }
    let clicked = page.actions(&[("Close", Kind::Secondary)]);
    page.finish();
    if clicked.is_some() {
        app.close_modal();
    }
}

/// `toLocaleTimeString()` for a unix time: "2:03:45 PM".
fn local_time(at: u64) -> String {
    let secs = at as i64 + local_offset_secs();
    let tod = secs.rem_euclid(86_400);
    let h24 = tod / 3600;
    let h = if h24 % 12 == 0 { 12 } else { h24 % 12 };
    format!("{}:{:02}:{:02} {}", h, (tod % 3600) / 60, tod % 60, if h24 < 12 { "AM" } else { "PM" })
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
    // SAFETY: `tz` is a correctly sized TIME_ZONE_INFORMATION buffer.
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

pub fn advanced(app: &mut App, page: &mut Page) {
    if back_row(app, page) {
        return;
    }
    page.title("Advanced");
    page.subtitle("Options that affect the local proxy, plus diagnostics.");
    page.y += 28.0 - 22.0;
    section_at(page, "Content blocking");
    page.y += 10.0;
    let (_, sw) = net_row(page, "Block Java downloads", "Refuses .jar requests over plain HTTP through the proxy. JavaScript is not affected.", None, app.s.advanced.block_java, false);
    if sw.clicked() {
        app.s.advanced.block_java = !app.s.advanced.block_java;
        app.persist();
        push_advanced(app);
    }
    page.y += 6.0;
    let (_, sw) = net_row(page, "Block Flash downloads", "Refuses .swf requests over plain HTTP through the proxy.", None, app.s.advanced.block_flash, false);
    if sw.clicked() {
        app.s.advanced.block_flash = !app.s.advanced.block_flash;
        app.persist();
        push_advanced(app);
    }
    page.y += 28.0;
    section_at(page, "Traffic capture");
    page.y += 10.0;
    let (_, sw) = net_row(
        page,
        "Capture HAR",
        "Writes plain HTTP requests and HTTPS CONNECT metadata to %LOCALAPPDATA%\\CleanNet\\har\\cleannet.har. Contents inside HTTPS are never captured.",
        Some("May grow while enabled; use for debugging."),
        app.s.advanced.capture_har,
        false,
    );
    if sw.clicked() {
        app.s.advanced.capture_har = !app.s.advanced.capture_har;
        app.persist();
        push_advanced(app);
    }
    page.y += 10.0;
    let (x, y) = (page.x, page.y);
    match button_row(page, x, y, &[("Open HAR folder", Kind::Secondary, 0.0), ("Filtering log", Kind::Secondary, 0.0), ("Create diagnostic report", Kind::Secondary, 0.0)], 10.0) {
        Some(0) => open_data(app, "har"),
        Some(1) => open_filtering_log(app),
        Some(2) => create_diagnostic(app),
        _ => {}
    }
    page.y += 36.0 + 28.0;
    section_at(page, "Maintenance");
    page.y += 10.0;
    let (x, y) = (page.x, page.y);
    match button_row(page, x, y, &[("Open data folder", Kind::Secondary, 0.0), ("Clear statistics", Kind::Secondary, 0.0), ("Network settings", Kind::Secondary, 0.0)], 10.0) {
        Some(0) => open_data(app, "root"),
        Some(1) => confirm_clear_stats(app),
        Some(2) => app.go("settings/network"),
        _ => {}
    }
    page.y += 36.0 + 2.0;
    hint(
        page,
        18.0,
        "Kernel drivers, TLS decryption, certificate checks, a system DNS proxy and page-script injection are not part of this build. Those placeholder controls were removed instead of being stored without effect.",
    );
}

// ---------------------------------------------------------------------------
// Support and About
// ---------------------------------------------------------------------------

fn open_doc(app: &App, name: &'static str) {
    if app.shot_mode() {
        return;
    }
    app.backend.call(
        move || cleannet::system::open_project_document(name.to_string()),
        |app, r| {
            if let Err(e) = r {
                app.notify(e);
            }
        },
    );
}

/// `.info-card`: heading, paragraph and a row of buttons.
fn info_card(page: &mut Page, title: &str, body: &str, buttons: &[&str]) -> Option<usize> {
    let p = page.p;
    let (x, w) = (page.x, page.w);
    let top = page.y;
    let slot = bg_slot(page.ui);
    let ix = x + 23.0;
    let iw = w - 46.0;
    text_at(page.ui, pos2(ix, top + 21.0), txt(title, 19.0, W::Semibold, p.text).lh(27.5));
    let ph = text_at(page.ui, pos2(ix, top + 21.0 + 33.5), txt(body, 13.0, W::Regular, p.text2).wrap(iw).lh(19.0)).y;
    // A lone button has a 12 px margin; `.support-actions` adds 12 more.
    let by = top + 21.0 + 33.5 + ph + if buttons.len() > 1 { 24.0 } else { 12.0 };
    let items: Vec<(&str, Kind, f32)> = buttons.iter().map(|b| (*b, Kind::Secondary, 0.0)).collect();
    let clicked = button_row(page, ix, by, &items, 8.0);
    let bottom = by + 36.0 + 21.0;
    bg_fill(page.ui, slot, Rect::from_min_max(pos2(x, top), pos2(x + w, bottom)), 13.0, p.s1, p.line);
    page.y = bottom + 20.0;
    clicked
}

pub fn support(app: &mut App, page: &mut Page) {
    let p = page.p;
    if back_row(app, page) {
        return;
    }
    page.title("Support");
    page.subtitle("Diagnostics, local data and documentation.");
    if info_card(
        page,
        "Diagnostic report",
        "Creates a local text report with the app version, proxy status, filter counts, per-app counters and recent blocked domains. Nothing is uploaded.",
        &["Create diagnostic report"],
    )
    .is_some()
    {
        create_diagnostic(app);
    }
    match info_card(page, "Local data", "HAR captures, custom filters and userscripts are stored in the CleanNet data folder.", &["Open data folder", "Open HAR folder"]) {
        Some(0) => open_data(app, "root"),
        Some(1) => open_data(app, "har"),
        _ => {}
    }
    match info_card(page, "Documentation", "Read the local project documents for usage, security and third-party notices.", &["README", "Security", "Notices"]) {
        Some(0) => open_doc(app, "README.md"),
        Some(1) => open_doc(app, "SECURITY.md"),
        Some(2) => open_doc(app, "THIRD_PARTY_NOTICES.md"),
        _ => {}
    }
    // .info-grid ends 10 px below the last card; the list block is 22 below.
    page.y += -20.0 + 10.0 + 22.0;
    let (x, w) = (page.x, page.w);
    let ix = x + 23.0;
    let iw = w - 46.0;
    let btop = page.y;
    let slot = bg_slot(page.ui);
    block_title(page, ix, btop + 21.0, "Troubleshooting");
    let mut ry = btop + 21.0 + 32.0;
    let proxy_note = format!("Apps must use the {PLATFORM} system proxy and open a connection");
    let rows: [(&str, &str); 4] = [
        ("Protection is on but nothing is blocked", "Check Network → system proxy and the filtering log"),
        ("HTTPS ads remain", "Install CleanNet Shield for page-level and cosmetic blocking"),
        ("No apps appear in Statistics", &proxy_note),
        ("Filter catalogue is empty", "Add public HTTPS filter subscriptions in Filter Editor"),
    ];
    for (name, value) in rows {
        let (_, h) = data_row(page, ix, ry, iw, DataIcon::None, name, &[(value.to_string(), p.text, false)], false, false);
        ry += h + 8.0;
    }
    let bottom = ry + 21.0;
    bg_fill(page.ui, slot, Rect::from_min_max(pos2(x, btop), pos2(x + w, bottom)), 14.0, p.bg, p.line);
    page.y = bottom;
    hint(page, 18.0, "Support is local to this build. Online issue tracking is not configured.");
}

pub fn about(app: &mut App, page: &mut Page) {
    let p = page.p;
    let ctx = page.ui.ctx().clone();
    if back_row(app, page) {
        return;
    }
    page.title("About");
    page.subtitle("Version, licences and project documents.");
    let (x, w) = (page.x, page.w);

    // .about-hero
    let top = page.y;
    let slot = bg_slot(page.ui);
    let tx = x + 93.0;
    let tw = (w - 93.0 - 23.0).min(434.5);
    let name = format!("CleanNet for {PLATFORM}");
    let nt = txt(&name, 18.0, W::Heading, p.text).lh(24.0);
    let ns = text_at(page.ui, pos2(tx, top + 23.0), nt);
    let ver = format!("Version {}", app.version);
    let vt = txt(&ver, 12.0, W::Semibold, p.accent_text);
    let vw = text_size(page.ui, &vt).x + 18.0;
    let vr = Rect::from_min_size(pos2(tx + ns.x + 10.0, top + 21.0), vec2(vw, 28.0));
    fill(page.ui, vr, 14.0, p.accent_soft);
    label_center(page.ui, vr, vt);
    let ph = text_at(
        page.ui,
        pos2(tx, top + 21.0 + 28.0 + 6.0),
        txt(
            "A local-first protection manager that blocks ads, trackers and malicious requests through a proxy on this computer. Your settings, rules and statistics stay on this device.",
            13.0,
            W::Regular,
            p.text2,
        )
        .wrap(tw)
        .lh(19.0),
    )
    .y;
    let bottom = top + 21.0 + 28.0 + 6.0 + ph + 21.0;
    let hero = Rect::from_min_max(pos2(x, top), pos2(x + w, bottom));
    bg_fill(page.ui, slot, hero, 12.0, p.s1, p.line);
    // The shield mark; its check draws in (.6 s, .2 s delay).
    let mark = Rect::from_min_size(pos2(x + 23.0, hero.center().y - 30.0), vec2(52.0, 60.0));
    crate::icons::paint(page.ui, "logo", mark, p.accent);
    let k = if app.shot_mode() || anim::reduced_motion() { 1.0 } else { ease_out(progress(&ctx, app.screen_start + 0.2, 0.6)) };
    if k > 0.0 {
        let clip = Rect::from_min_max(mark.min, pos2(mark.left() + mark.width() * (0.3 + 0.45 * k), mark.bottom()));
        let mut child = page.ui.new_child(egui::UiBuilder::new().max_rect(mark));
        child.set_clip_rect(clip.intersect(page.ui.clip_rect()));
        crate::icons::paint(&child, "logo-check", mark, p.accent_contrast);
    }
    page.y = bottom + 10.0;

    // .about-facts
    let fr = Rect::from_min_size(pos2(x, page.y), vec2(w, 65.0));
    frame(page.ui, fr, 12.0, p.s1, p.line);
    let colw = (w - 2.0) / 3.0;
    for (i, (dt, dd)) in [("Engine", "Rust proxy on 127.0.0.1"), ("Interface", "Native egui window"), ("Licence", "Open source")].iter().enumerate() {
        let cx = fr.left() + 1.0 + colw * i as f32;
        if i > 0 {
            vline(page.ui, cx, fr.top() + 1.0, fr.bottom() - 1.0, p.line);
        }
        let ox = if i > 0 { 1.0 } else { 0.0 };
        text_clip(page.ui, cx + 18.0 + ox, fr.top() + 13.0 + 8.7, colw - 36.0, txt(dt, 12.0, W::Semibold, p.text3));
        text_clip(page.ui, cx + 18.0 + ox, fr.top() + 32.4 + 9.8, colw - 36.0, txt(dd, 13.5, W::Regular, p.text));
    }
    page.y = fr.bottom() + 28.0;
    section_at(page, "Documents");
    page.y += 10.0;
    let gap0 = page.row_gap;
    page.row_gap = 10.0;
    let docs: [(&'static str, &str, &str, &str); 5] = [
        ("README.md", "info", "Read me", "Features, how filtering works and how to get started"),
        ("CHANGELOG.md", "refresh", "What's new", "Changes in each release"),
        ("LICENSE", "code", "Licence", "The terms CleanNet is distributed under"),
        ("THIRD_PARTY_NOTICES.md", "grid", "Third-party notices", "Open-source components and their licences"),
        ("SECURITY.md", "shield", "Security policy", "How to report a vulnerability"),
    ];
    for (name, ic, title, desc) in docs {
        if page.row(RowSpec::new(title).desc(desc).icon(ic, false).trailing(Trailing::Chevron).clickable()).clicked() {
            open_doc(app, name);
        }
    }
    page.y -= page.row_gap;
    page.row_gap = gap0;
    hint(page, 18.0, "CleanNet is an independent open-source project and is not affiliated with, endorsed by or sponsored by any ad-blocking vendor.");
}

// ---------------------------------------------------------------------------
// Updates
// ---------------------------------------------------------------------------

/// ISO 8601 UTC ("2026-12-20T10:11:12.000Z"), as `toISOString()` writes it.
fn iso_utc(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z", tod / 3600, (tod % 3600) / 60, tod % 60)
}

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

struct UpdateResult {
    custom: Vec<(String, Option<blocker::CustomFilterInfo>)>,
    failed: Vec<String>,
    catalog: Result<Vec<blocker::FilterInfo>, String>,
}

/// `updateAllFilters()` + `refreshFilterMetadata()`.
fn update_all_filters(app: &mut App, ctx: &egui::Context) {
    if app.busy.get("update-filters").copied().unwrap_or(false) {
        return;
    }
    app.toast(ctx, "Updating filters…");
    if app.shot_mode() {
        return;
    }
    app.busy.insert("update-filters".into(), true);
    let custom: Vec<(String, String)> =
        app.s.filters.iter().flat_map(|g| g.filters.iter()).filter(|f| f.custom && !f.url.is_empty()).map(|f| (f.file_id.clone(), f.url.clone())).collect();
    app.backend.spawn(
        ctx,
        move || {
            let custom = custom
                .into_iter()
                .filter_map(|(id, url)| match blocker::download_filter(&id, &url) {
                    Ok(_) => {
                        let info = blocker::custom_filter_info(&id).ok();
                        Some((id, info))
                    }
                    Err(_) => None,
                })
                .collect();
            let report = blocker::update_filters(true);
            UpdateResult { custom, failed: report.failed, catalog: blocker::filter_catalog() }
        },
        |app, r| {
            app.busy.remove("update-filters");
            let stamp = iso_utc(now_secs());
            for (id, info) in &r.custom {
                for f in app.s.filters.iter_mut().flat_map(|g| g.filters.iter_mut()).filter(|f| f.custom && &f.file_id == id) {
                    if let Some(info) = info {
                        f.rules = info.rules as u64;
                        if let Some(v) = &info.version {
                            f.version = v.clone();
                        }
                        if let Some(e) = info.expires {
                            f.expires = e;
                        }
                    }
                    f.updated = stamp.clone();
                }
            }
            if !r.failed.is_empty() {
                app.notify(format!("Some filters could not be updated: {}", r.failed.iter().take(2).cloned().collect::<Vec<_>>().join("; ")));
            }
            if let Ok(catalog) = r.catalog {
                for info in &catalog {
                    if info.database == "standard" {
                        for f in app.s.filters.iter_mut().flat_map(|g| g.filters.iter_mut()).filter(|f| f.db_id == Some(info.filter_id)) {
                            f.version = info.version.clone();
                            f.rules = info.rules.max(0) as u64;
                            if info.updated != 0 {
                                f.updated = iso_utc(info.updated);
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

pub fn updates(app: &mut App, page: &mut Page) {
    let p = page.p;
    let ctx = page.ui.ctx().clone();
    page.title("Updates");
    page.subtitle("Refresh downloaded filter subscriptions. This build has no application updater.");
    let (x, w) = (page.x, page.w);
    // The subtitle reserves 22 px; .updates-list sits 22 px below too.
    let top = page.y;
    let list = Rect::from_min_size(pos2(x, top), vec2(w, 178.0));
    frame(page.ui, list, 14.0, p.bg, p.line);
    let rows = [
        ("refresh", "Filter subscriptions", "Downloaded subscriptions are refreshed from their HTTPS source."),
        ("shield", "Application and extensions", "This build has no update service. Install new releases and userscripts manually."),
    ];
    for (i, (ic, title, state)) in rows.iter().enumerate() {
        let ry = top + 9.0 + 80.0 * i as f32;
        icon(page.ui, ic, pos2(x + 23.0 + 12.0, ry + 9.0 + 12.0), 22.0, p.accent_text);
        text_at(page.ui, pos2(x + 64.0, ry + 8.0), txt(title, 16.0, W::Semibold, p.text).lh(21.0));
        text_at(page.ui, pos2(x + 64.0, ry + 35.0), txt(state, 13.0, W::Regular, p.text2).wrap(w - 64.0 - 23.0).lh(18.85));
    }
    page.y = list.bottom() + 40.0;
    let busy = app.busy.get("update-filters").copied().unwrap_or(false);
    let bw = crate::widgets::button_width_for(page.ui, "Update filters", None, 13.5, Kind::Secondary).max(200.0);
    let br = Rect::from_min_size(pos2(x, page.y), vec2(bw, 36.0));
    let id = page.next_id("update-filters");
    let label = if busy { "Updating filters…" } else { "Update filters" };
    if button_at(page.ui, &p, br, label, None, Kind::Secondary, !busy, id).clicked() {
        update_all_filters(app, &ctx);
    }
    if busy {
        spinner(page.ui, pos2(br.left() + 20.0, br.center().y), 6.0, p.accent);
    }
    page.y += 36.0;
    hint(page, 18.0, "Only downloaded filter subscriptions can be refreshed. The installed filter database and browsing-security lists come from the local filter source.");
}
