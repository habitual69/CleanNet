//! The protection module screens: `renderTracking`, `renderCustomTracking`,
//! `renderAnnoyances`, `renderAdblocking`, `renderUserRules`,
//! `renderCreateRule`, `renderLanguageFilters`, `renderBrowsing`,
//! `renderExtensions`, their dialogs (custom values, rule syntax / editor /
//! export, extension chooser / import / editor / storage, the CleanNet Shield
//! assistant) and the action handlers they use, from ui/app.js.

use crate::anim::{self, ease_out, tween};
use crate::app::{run, App, MenuItem};
use crate::backend;
use crate::state::{CustomTracking, ExtItem};
use crate::theme::{fade, font, mix, txt, Palette, R, W};
use crate::widgets::{
    button_at, button_width, checkbox_at, chevron, fill, frame, hit, hline, icon, link_at, switch_at, text_area, text_area_look, text_at, text_mid, AreaLook,
    text_size, vline, Kind, Page,
};
use eframe::egui::{self, pos2, text::LayoutJob, vec2, Color32, Galley, Id, Pos2, Rect, Sense, Shape, Stroke, TextFormat, Ui};
use std::sync::{Arc, Mutex, MutexGuard};

// ---------------------------------------------------------------------------
// Screen-local state (the JS `state.*Query`, drafts of open dialogs, ...).
// Kept in one static so dialog `draw` functions and engine callbacks, which
// have no egui context, can reach it.

struct Drafts {
    rule_query: String,
    lang_query: String,
    rule_domain: String,
    rule_priority: bool,
    rule_comment: bool,
    custom_key: &'static str,
    custom_value: String,
    rule_editor: String,
    export_text: String,
    ext_mode: u8,
    ext_name: String,
    ext_url: String,
    ext_code: String,
    ext_file_text: Option<String>,
    se_id: String,
    se_code: String,
    se_wrap: bool,
    assist_other: bool,
    install_path: String,
    install_browser: String,
    us_status: Option<(usize, usize)>,
    downloading: Vec<String>,
    focus: bool,
}

static DRAFTS: Mutex<Drafts> = Mutex::new(Drafts {
    rule_query: String::new(),
    lang_query: String::new(),
    rule_domain: String::new(),
    rule_priority: false,
    rule_comment: false,
    custom_key: "",
    custom_value: String::new(),
    rule_editor: String::new(),
    export_text: String::new(),
    ext_mode: 0,
    ext_name: String::new(),
    ext_url: String::new(),
    ext_code: String::new(),
    ext_file_text: None,
    se_id: String::new(),
    se_code: String::new(),
    se_wrap: false,
    assist_other: false,
    install_path: String::new(),
    install_browser: String::new(),
    us_status: None,
    downloading: Vec::new(),
    focus: false,
});

fn d() -> MutexGuard<'static, Drafts> {
    DRAFTS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Focus the next text field drawn with `take_focus` (the JS
/// `setTimeout(() => input.focus())` after a dialog opens).
fn take_focus(ui: &Ui, id: Id) {
    let want = std::mem::take(&mut d().focus);
    if want {
        ui.memory_mut(|m| m.request_focus(id));
    }
}

/// `.s-desc { max-width: 64ch }` and `.net-hint { max-width: 72ch }`, plus
/// the ~2-3% by which egui's Segoe UI sets wider than the web build's Segoe UI
/// Variable Text, so lines break at the same words.
const DESC_W: f32 = 431.3 * 1.035;
const HINT_W: f32 = 485.2 * 1.02;

fn platform_name() -> &'static str {
    "Windows"
}

// ---------------------------------------------------------------------------
// Layout helpers. Each block leaves `page.y` at its bottom edge; `m` carries
// the CSS bottom margin so the next block can collapse it with its own top
// margin (`at`).

fn at(page: &mut Page, m: &mut f32, top: f32) {
    page.y += m.max(top);
    *m = 0.0;
}

/// Inline text runs: plain, bold, code and `.inline-link`.
#[derive(Clone, Copy)]
enum Seg<'a> {
    T(&'a str),
    B(&'a str),
    C(&'a str),
    /// Code at the text's own size (`.syntax-body code`).
    K(&'a str),
    L(&'a str),
}

fn rich_galley(ctx: &egui::Context, p: &Palette, segs: &[Seg], size: f32, lh: f32, color: Color32, wrap: f32) -> (Arc<Galley>, Vec<usize>) {
    let mut job = LayoutJob::default();
    let mut map = Vec::new();
    for (i, s) in segs.iter().enumerate() {
        let (text, f) = match *s {
            Seg::T(t) => (t, TextFormat { font_id: font(size, W::Regular), color, line_height: Some(lh), ..Default::default() }),
            // `<b>` keeps its paragraph's colour.
            Seg::B(t) => (t, TextFormat { font_id: font(size, W::Bold), color, line_height: Some(lh), ..Default::default() }),
            Seg::C(t) => (t, TextFormat { font_id: font(size - 1.0, W::Mono), color: p.accent_text, line_height: Some(lh), ..Default::default() }),
            Seg::K(t) => (t, TextFormat { font_id: font(size, W::Mono), color: p.accent_text, line_height: Some(lh), ..Default::default() }),
            Seg::L(t) => (
                t,
                TextFormat {
                    font_id: font(size, W::Regular),
                    color: p.accent_text,
                    line_height: Some(lh),
                    underline: Stroke::new(1.0_f32, p.accent_text),
                    ..Default::default()
                },
            ),
        };
        if text.is_empty() {
            continue;
        }
        job.append(text, 0.0, f);
        map.push(i);
    }
    job.wrap.max_width = wrap;
    (ctx.fonts(|f| f.layout_job(job)), map)
}

/// Paint rich text at `pos`; returns its height and the index of a clicked
/// link segment.
#[allow(clippy::too_many_arguments)]
fn rich(ui: &Ui, p: &Palette, pos: Pos2, wrap: f32, size: f32, lh: f32, color: Color32, segs: &[Seg], id: Id) -> (f32, Option<usize>) {
    let (g, map) = rich_galley(ui.ctx(), p, segs, size, lh, color, wrap);
    let h = g.size().y;
    let mut clicked = None;
    for (ri, row) in g.rows.iter().enumerate() {
        let mut spans: Vec<(usize, Rect)> = Vec::new();
        for gl in &row.glyphs {
            let si = map.get(gl.section_index as usize).copied().unwrap_or(usize::MAX);
            if !matches!(segs.get(si), Some(Seg::L(_))) {
                continue;
            }
            let r = gl.logical_rect().translate(pos.to_vec2());
            match spans.last_mut() {
                Some((s, rr)) if *s == si => *rr = rr.union(r),
                _ => spans.push((si, r)),
            }
        }
        for (si, r) in spans {
            if hit(ui, r, id.with(("link", ri, si))).clicked() {
                clicked = Some(si);
            }
        }
    }
    ui.painter().galley(pos, g, color);
    (h, clicked)
}

/// `.back-row`: 38 px tall, the Back link centred, 14 px below.
fn back_row(app: &mut App, page: &mut Page) -> Rect {
    let row = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, 38.0));
    page.y += 5.0;
    if page.back() {
        app.back();
    }
    page.y = row.bottom() + 14.0;
    row
}

/// `.tool-btn.gray` with the kebab glyph (38 px round).
fn tool_kebab(page: &mut Page, rect: Rect) -> egui::Response {
    let p = page.p;
    let id = page.next_id("tool-kebab");
    let resp = hit(page.ui, rect, id);
    let h = anim::hover(page.ui.ctx(), id, resp.hovered(), 0.15);
    fill(page.ui, rect, rect.height() / 2.0, fade(p.s2, h));
    kebab_dots(page.ui, rect.center(), 21.0, p.text2);
    resp
}

/// `protectionHeader()`: back row, title with the module switch, subtitle
/// and an optional `.page-link`. Returns the pending bottom margin.
fn header(app: &mut App, page: &mut Page, module: &str, title: &str, desc: &str, link: Option<(&str, &str)>) -> f32 {
    let p = page.p;
    back_row(app, page);
    let y = page.y;
    text_at(page.ui, pos2(page.x, y - 2.0), txt(title, 26.0, W::Heading, p.text).spacing(-0.39));
    let id = page.next_id("head-switch");
    if switch_at(page.ui, &p, pos2(page.x + page.w - 38.0, y + 7.0), app.s.module_on(module), id).clicked() {
        app.toggle_module(module);
    }
    page.y = y + 40.0;
    let s = text_at(page.ui, pos2(page.x, page.y), txt(desc, 14.0, W::Regular, p.text2).wrap(page.w).lh(20.0));
    page.y += s.y.max(20.0);
    if let Some((label, message)) = link {
        page.y += 6.0;
        let id = page.next_id("page-link");
        let (h, c) = rich(page.ui, &p, pos2(page.x, page.y + 1.0), page.w, 13.0, 17.0, p.text, &[Seg::L(label)], id);
        if c.is_some() {
            app.notify(message);
        }
        page.y += h.max(18.85);
    }
    22.0
}

/// `h1.page-title`: 26/32, 4 px below.
fn title(page: &mut Page, text: &str) {
    text_at(page.ui, pos2(page.x, page.y - 2.0), txt(text, 26.0, W::Heading, page.p.text).spacing(-0.39));
    page.y += 36.0;
}

/// The kebab glyph (three 1.15/24 dots), painted as circles.
fn kebab_dots(ui: &Ui, c: Pos2, size: f32, color: Color32) {
    let k = size / 24.0;
    for dy in [-6.6, 0.0, 6.6] {
        ui.painter().circle_filled(c + vec2(0.0, dy * k), 1.15 * k + 0.2, color);
    }
}

fn section(page: &mut Page, m: &mut f32, text: &str) {
    at(page, m, 28.0);
    text_at(page.ui, pos2(page.x, page.y), txt(text, 13.0, W::Semibold, page.p.text2).lh(18.0));
    page.y += 18.0;
    *m = 10.0;
}

/// `.net-hint`: 12.5/19, text-3, at most 72ch.
fn hint(page: &mut Page, m: &mut f32, text: &str) {
    at(page, m, 18.0);
    let s = text_at(page.ui, pos2(page.x, page.y), txt(text, 12.5, W::Regular, page.p.text3).wrap(page.w.min(HINT_W)).lh(19.0));
    page.y += s.y;
}

#[derive(PartialEq)]
enum Ctl {
    None,
    Switch(bool),
    SwitchChevron(bool),
    Chevron,
    Caret,
}

struct Adv<'a> {
    title: &'a str,
    desc: &'a [Seg<'a>],
    follow: Option<(&'a str, &'a str)>,
    warn: Option<&'a str>,
    ctl: Ctl,
    clickable: bool,
    icon: Option<(&'a str, Color32)>,
}

impl<'a> Adv<'a> {
    fn new(title: &'a str, desc: &'a [Seg<'a>], ctl: Ctl) -> Self {
        Adv { title, desc, follow: None, warn: None, ctl, clickable: false, icon: None }
    }
}

#[derive(Default)]
struct AdvOut {
    clicked: bool,
    toggled: bool,
    link: Option<usize>,
    follow: bool,
}

/// `.adv-row`: title, description (with inline links), `.adv-follow`,
/// `.adv-warning.small` and the `.net-control` cell at the right.
fn adv_row(page: &mut Page, a: Adv) -> AdvOut {
    let p = page.p;
    let id = page.next_id("adv");
    let ctx = page.ui.ctx().clone();
    let icon_w = if a.icon.is_some() { 54.0 } else { 0.0 };
    let tx = page.x + 17.0 + icon_w;
    let ctl_w = if a.ctl == Ctl::None { 0.0 } else { 66.0 + 16.0 };
    let tw = (page.w - 17.0 - icon_w - 17.0 - ctl_w - 26.0).max(80.0);
    let tg = txt(a.title, 14.0, W::Semibold, p.text).wrap(tw).lh(20.0).galley(&ctx);
    let mut th = tg.size().y.max(20.0);
    let desc_w = tw.min(DESC_W);
    if !a.desc.is_empty() {
        th += 2.0 + rich_galley(&ctx, &p, a.desc, 12.5, 18.0, p.text2, desc_w).0.size().y;
    }
    if let Some((_, v)) = a.follow {
        th += 6.0 + 17.0 + 1.0 + if v.is_empty() { 0.0 } else { 17.0 };
    }
    let wg = a.warn.map(|w| txt(w, 12.5, W::Regular, p.warn).wrap(tw).lh(17.0).galley(&ctx));
    if let Some(g) = &wg {
        th += 6.0 + g.size().y;
    }
    let h = (th + 26.0).max(60.0);
    let rect = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, h));
    let resp = if a.clickable { hit(page.ui, rect, id) } else { page.ui.interact(rect, id, Sense::hover()) };
    let hov = anim::hover(&ctx, id, resp.hovered(), 0.15);
    let bg = if a.clickable { mix(p.s2, p.s1, hov) } else { p.s1 };
    frame(page.ui, rect, R, bg, mix(p.line2, p.line, hov));
    if let Some((name, col)) = a.icon {
        icon(page.ui, name, pos2(rect.left() + 17.0 + 12.0, rect.top() + 14.0 + 12.0), 24.0, col);
    }
    let mut out = AdvOut::default();
    let mut y = (rect.center().y - th / 2.0).round();
    page.ui.painter().galley(pos2(tx, y), tg.clone(), p.text);
    y += tg.size().y.max(20.0);
    if !a.desc.is_empty() {
        y += 2.0;
        let (dh, c) = rich(page.ui, &p, pos2(tx, y), desc_w, 12.5, 18.0, p.text2, a.desc, id.with("desc"));
        out.link = c;
        y += dh;
    }
    if let Some((label, value)) = a.follow {
        y += 6.0;
        text_at(page.ui, pos2(tx, y), txt(label, 12.0, W::Regular, p.text2).lh(17.0));
        y += 18.0;
        if !value.is_empty() {
            let (_, c) = rich(page.ui, &p, pos2(tx, y), tw, 12.0, 17.0, p.text2, &[Seg::L(value)], id.with("follow"));
            out.follow = c.is_some();
            y += 17.0;
        }
    }
    if let Some(g) = wg {
        y += 6.0;
        page.ui.painter().galley(pos2(tx, y), g, p.warn);
    }
    let right = rect.right() - 17.0;
    let cy = rect.center().y;
    if a.ctl != Ctl::None {
        vline(page.ui, right - 66.0, rect.top() + 13.0, rect.bottom() - 13.0, p.line2);
    }
    let mut sw = None;
    match a.ctl {
        Ctl::None => {}
        Ctl::Switch(on) => sw = Some(switch_at(page.ui, &p, pos2(right - 38.0, cy - 11.0), on, id.with("sw"))),
        Ctl::SwitchChevron(on) => {
            chevron(page.ui, pos2(right - 3.5, cy), p.text3, hov);
            sw = Some(switch_at(page.ui, &p, pos2(right - 7.0 - 14.0 - 38.0, cy - 11.0), on, id.with("sw")));
        }
        Ctl::Chevron => chevron(page.ui, pos2(right - 3.5, cy), p.text3, hov),
        Ctl::Caret => crate::icons::paint(page.ui, "caret", Rect::from_center_size(pos2(right - 7.0, cy), vec2(14.0, 10.0)), p.accent_text),
    }
    out.toggled = sw.as_ref().is_some_and(|s| s.clicked());
    out.clicked = a.clickable && resp.clicked() && !sw.as_ref().is_some_and(|s| s.hovered());
    page.y += h;
    out
}

/// `radioRow()`: the dot at the left, title, description, warning and an
/// optional chevron.
fn radio_row(page: &mut Page, title: &str, desc: &str, warn: Option<&str>, selected: bool, show_chevron: bool) -> bool {
    let p = page.p;
    let id = page.next_id("radio");
    let ctx = page.ui.ctx().clone();
    let tx = page.x + 17.0 + 22.0 + 16.0;
    let tw = page.w - 55.0 - 17.0 - if show_chevron { 25.0 } else { 0.0 };
    let tg = txt(title, 15.0, W::Semibold, p.text).wrap(tw).lh(20.0).galley(&ctx);
    let dg = txt(desc, 13.0, W::Regular, p.text2).wrap(tw).lh(18.0).galley(&ctx);
    let wg = warn.map(|w| txt(w, 12.5, W::Regular, p.warn).wrap(tw).lh(17.0).galley(&ctx));
    let mut th = tg.size().y.max(20.0) + 4.0 + dg.size().y;
    if let Some(g) = &wg {
        th += 6.0 + g.size().y;
    }
    let rect = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, th + 26.0));
    let resp = hit(page.ui, rect, id);
    let hov = anim::hover(&ctx, id, resp.hovered(), 0.15);
    let sel = tween(&ctx, id.with("sel"), if selected { 1.0 } else { 0.0 }, 0.2, ease_out);
    // `.radio-row.selected` is transparent; others surface-1; hover surface-2.
    fill(page.ui, rect, R, fade(p.s1, 1.0 - sel));
    if hov > 0.01 {
        fill(page.ui, rect, R, fade(p.s2, hov));
    }
    frame(page.ui, rect, R, Color32::TRANSPARENT, mix(p.line2, p.line, hov));
    let c = pos2(rect.left() + 17.0 + 11.0, rect.top() + 14.0 + 11.0);
    if sel > 0.01 {
        page.ui.painter().circle_filled(c, 11.0, fade(p.accent, sel));
    }
    page.ui.painter().circle_stroke(c, 10.5, Stroke::new(1.0_f32, mix(p.accent, p.text3, sel)));
    let mut y = rect.top() + 13.0;
    let th1 = tg.size().y.max(20.0);
    page.ui.painter().galley(pos2(tx, y), tg, p.text);
    y += th1 + 4.0;
    let dh = dg.size().y;
    page.ui.painter().galley(pos2(tx, y), dg, p.text2);
    y += dh;
    if let Some(g) = wg {
        page.ui.painter().galley(pos2(tx, y + 6.0), g, p.warn);
    }
    if show_chevron {
        crate::icons::paint(page.ui, "chevron-row", Rect::from_min_size(pos2(rect.right() - 17.0 - 9.0, rect.top() + 13.0), vec2(9.0, 15.0)), p.text2);
    }
    page.y += rect.height();
    resp.clicked()
}

/// `.search-box`: 46 px, the magnifier and a borderless input.
fn search_box(page: &mut Page, value: &mut String, salt: &str) {
    let p = page.p;
    let id = page.next_id(salt);
    let rect = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, 46.0));
    frame(page.ui, rect, 10.0, p.bg, p.line2);
    icon(page.ui, "search", pos2(rect.left() + 15.0 + 9.0, rect.center().y), 18.0, p.text);
    let inner = Rect::from_min_max(pos2(rect.left() + 45.0, rect.center().y - 10.0), pos2(rect.right() - 15.0, rect.center().y + 10.0));
    let fid = font(14.0, W::Regular);
    let edit = egui::TextEdit::singleline(value)
        .id(id)
        .frame(false)
        .font(fid.clone())
        .text_color(p.text)
        .hint_text(egui::RichText::new("Search").color(p.text2).font(fid))
        .margin(egui::Margin::ZERO)
        .desired_width(inner.width());
    page.ui.put(inner, edit);
    page.y += 46.0;
}

/// `.link-row` (`+ Create rule`): inline-block, 14 px above, 20.3 tall.
fn link_row(page: &mut Page, m: &mut f32, label: &str) -> bool {
    page.y += *m + 14.0;
    *m = 0.0;
    let p = page.p;
    let id = page.next_id("link-row");
    let c = link_at(page.ui, &p, pos2(page.x, page.y + 1.0), label, 14.0, id).clicked();
    page.y += 20.3;
    c
}

/// `.fe-empty` with the tray icon.
fn empty_state(page: &mut Page, text: &str) {
    let p = page.p;
    let cx = page.x + page.w / 2.0;
    page.y += 48.0;
    icon(page.ui, "tray", pos2(cx, page.y + 23.0), 46.0, p.text2);
    page.y += 46.0 + 6.0;
    let t = txt(text, 14.0, W::Regular, p.text2);
    let w = text_size(page.ui, &t).x;
    text_at(page.ui, pos2(cx - w / 2.0, page.y), t);
    page.y += 20.3 + 20.0;
}

/// `.fe-check` (17 px): accent with a check mark when on.
fn fe_check(ui: &Ui, p: &Palette, pos: Pos2, on: bool, id: Id) -> egui::Response {
    let rect = Rect::from_min_size(pos, vec2(17.0, 17.0));
    let resp = hit(ui, rect.expand(3.0), id);
    let t = tween(ui.ctx(), id.with("on"), if on { 1.0 } else { 0.0 }, 0.15, ease_out);
    if t > 0.01 {
        fill(ui, rect, 4.0, fade(p.accent, t));
    }
    if t < 0.99 {
        ui.painter().rect_stroke(rect.shrink(0.5), crate::widgets::cr(4.0), Stroke::new(1.0_f32, fade(p.line_strong, 1.0 - t)), egui::StrokeKind::Inside);
    }
    if on {
        // viewBox 0 0 11 9, path M1 4.6L4 7.6 10 1, drawn 11x9 centred.
        let o = rect.center() - vec2(5.5, 4.5);
        let pts = vec![o + vec2(1.0, 4.6), o + vec2(4.0, 7.6), o + vec2(10.0, 1.0)];
        ui.painter().add(Shape::line(pts, Stroke::new(1.8_f32, fade(p.accent_contrast, t))));
    }
    resp
}

/// A plain dialog paragraph (`.modal p`).
fn para(page: &mut Page, text: &str) {
    // `.modal p`: 14 / 20, 8 px bottom margin.
    let s = text_at(page.ui, pos2(page.x, page.y), txt(text, 14.0, W::Regular, page.p.text2).wrap(page.w).lh(20.0));
    page.y += s.y + 8.0;
}

fn dialog_page<'a>(app: &App, ui: &'a mut Ui, salt: &str) -> Page<'a> {
    let r = ui.max_rect();
    Page::new(ui, app.p, r.left(), r.width(), r.top(), Id::new(("prot-dlg", salt.to_string())))
}

fn enter_pressed(ui: &Ui, resp: &egui::Response) -> bool {
    resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

// ---------------------------------------------------------------------------
// Engine pushes.

/// `pushPrivacyOptions()`.
fn push_privacy(app: &mut App) {
    if app.shot_mode() {
        return;
    }
    let opts = app.s.privacy_options();
    app.backend.call(move || cleannet::blocker::set_privacy_options(opts), |app, st| app.live = Some(st));
}

/// `pushUserscripts()`: hand the enabled scripts to the engine, download
/// third-party ones that are missing, then push again.
fn push_userscripts(app: &mut App) {
    if app.shot_mode() {
        return;
    }
    let inputs = backend::userscript_inputs(&app.s);
    app.backend.call(move || cleannet::userscripts::configure(inputs), |app, (running, missing)| {
        d().us_status = Some((running, missing.len()));
        let fresh: Vec<String> = {
            let mut g = d();
            let fresh: Vec<String> = missing.into_iter().filter(|id| !g.downloading.contains(id)).collect();
            g.downloading.extend(fresh.iter().cloned());
            fresh
        };
        if fresh.is_empty() {
            return;
        }
        let jobs: Vec<(String, Option<String>)> = fresh
            .into_iter()
            .map(|id| {
                let url = app.s.extensions.items.iter().find(|x| x.id == id).and_then(|x| x.url.clone()).filter(|u| !u.is_empty());
                (id, url)
            })
            .collect();
        app.backend.call(
            move || jobs.into_iter().map(|(id, url)| (id.clone(), cleannet::system::update_userscript_blocking(id, url))).collect::<Vec<_>>(),
            |app, results| {
                for (id, r) in results {
                    match r {
                        Ok(_) => {
                            if let Some(it) = app.s.extensions.items.iter_mut().find(|x| x.id == id) {
                                it.updated = super::format_now();
                            }
                        }
                        Err(e) => {
                            let name = app.s.extensions.items.iter().find(|x| x.id == id).map(|x| x.name.clone()).filter(|n| !n.is_empty()).unwrap_or(id);
                            let e = if e.is_empty() { "download failed".to_string() } else { e };
                            app.notify(format!("{name}: {e}"));
                        }
                    }
                }
                app.persist();
                let inputs = backend::userscript_inputs(&app.s);
                app.backend.call(move || cleannet::userscripts::configure(inputs), |_, (running, missing)| {
                    d().us_status = Some((running, missing.len()));
                });
            },
        );
    });
}

fn user_rules_on(app: &App) -> bool {
    app.s.filters.first().and_then(|g| g.filters.first()).map(|f| f.on).unwrap_or(true)
}

fn sync_user_rule_count(app: &mut App) {
    let n = app.s.user_rules.len() as u64;
    if let Some(f) = app.s.filters.first_mut().and_then(|g| g.filters.first_mut()) {
        f.rules = n;
    }
}

/// `toggle-user-rules`.
fn toggle_user_rules(app: &mut App) {
    if let Some(f) = app.s.filters.first_mut().and_then(|g| g.filters.first_mut()) {
        f.on = !f.on;
    }
    app.persist();
    app.configure();
}

/// `toggle-filter` / `toggle-ann-filter`: flip a filter by id.
fn toggle_filter(app: &mut App, id: &str) {
    let mut found = false;
    for g in app.s.filters.iter_mut() {
        for f in g.filters.iter_mut() {
            if f.id == id {
                f.on = !f.on;
                found = true;
            }
        }
    }
    if found {
        app.persist();
        app.configure();
    }
}

fn filter_on(app: &App, id: &str) -> bool {
    app.s.filters.iter().flat_map(|g| g.filters.iter()).find(|f| f.id == id).is_some_and(|f| f.on)
}

// ---------------------------------------------------------------------------
// Tracking protection

const LEVELS: [(&str, &str, Option<&str>, bool); 4] = [
    ("Standard", "Blocks tracker domains and the built-in ad/tracker host list", None, false),
    (
        "High",
        "Removes tracking parameters from plain HTTP URLs and blocks additional ad/tracker hostnames such as ads.*",
        Some("Some sites that use analytics or ad subdomains may break"),
        false,
    ),
    (
        "Extreme",
        "Also blocks broader analytics, metrics and telemetry hostnames, and drops HTTP Cookie request headers",
        Some("Most aggressive level; sign-in, analytics and some site features may break"),
        false,
    ),
    ("Custom", "Allows to set your own tracking protection parameters", None, true),
];

pub fn tracking(app: &mut App, page: &mut Page) {
    let mut m = header(
        app,
        page,
        "tracking",
        "Tracking protection",
        "Protects your online activity and personal data from web trackers",
        Some(("How it works", "Tracker domains are blocked through the local proxy. High, Extreme and Custom levels also remove tracking parameters from HTTP requests.")),
    );
    section(page, &mut m, "Privacy protection level");
    at(page, &mut m, 6.0);
    for (i, (level, desc, warn, chev)) in LEVELS.iter().enumerate() {
        if i > 0 {
            page.y += 10.0;
        }
        let selected = app.s.tracking_level == *level;
        if radio_row(page, level, desc, *warn, selected, *chev) {
            set_tracking_level(app, level);
        }
    }
    hint(page, &mut m, "Standard blocks tracker domains and the built-in ad/tracker list. High also removes tracking parameters from plain HTTP URLs and blocks ad/tracker subdomains. Extreme also blocks analytics/metrics/telemetry subdomains and drops HTTP Cookie request headers. HTTPS is tunneled without decryption, so URL paths and cookies inside HTTPS are not modified.");
}

/// `set-tracking-level`.
fn set_tracking_level(app: &mut App, level: &str) {
    app.s.tracking_level = level.to_string();
    app.s.set_module("tracking", true);
    app.persist();
    if level == "Custom" {
        app.go("protection/tracking/custom");
    } else {
        app.configure();
        app.notify(format!("Tracking protection: {level}"));
    }
}

// ---------------------------------------------------------------------------
// Custom tracking

fn ct_get(c: &CustomTracking, key: &str) -> bool {
    match key {
        "blockTrackers" => c.block_trackers,
        "strip" => c.strip,
        "dnt" => c.dnt,
        "blockEtag" => c.block_etag,
        "blockAuth" => c.block_auth,
        "removeClientData" => c.remove_client_data,
        "hideReferer" => c.hide_referer,
        "hideUserAgent" => c.hide_user_agent,
        "maskIp" => c.mask_ip,
        _ => false,
    }
}

fn ct_flip(c: &mut CustomTracking, key: &str) {
    let v = match key {
        "blockTrackers" => &mut c.block_trackers,
        "strip" => &mut c.strip,
        "dnt" => &mut c.dnt,
        "blockEtag" => &mut c.block_etag,
        "blockAuth" => &mut c.block_auth,
        "removeClientData" => &mut c.remove_client_data,
        "hideReferer" => &mut c.hide_referer,
        "hideUserAgent" => &mut c.hide_user_agent,
        "maskIp" => &mut c.mask_ip,
        _ => return,
    };
    *v = !*v;
}

/// `toggle-custom-setting`.
fn toggle_custom(app: &mut App, key: &str) {
    ct_flip(&mut app.s.custom_tracking, key);
    app.persist();
    if key == "strip" || key == "blockTrackers" {
        app.configure();
    } else {
        push_privacy(app);
    }
}

/// `customToggleRow()`.
fn custom_toggle_row(app: &mut App, page: &mut Page, m: &mut f32, key: &str, title: &str, desc: &[Seg], follow: Option<(&str, &str, &'static str)>, warn: Option<&str>) -> Option<usize> {
    at(page, m, 0.0);
    let on = ct_get(&app.s.custom_tracking, key);
    let mut a = Adv::new(title, desc, Ctl::Switch(on));
    a.follow = follow.map(|(l, v, _)| (l, v));
    a.warn = warn;
    let out = adv_row(page, a);
    *m = 6.0;
    if out.toggled {
        toggle_custom(app, key);
    }
    if out.follow {
        if let Some((_, _, k)) = follow {
            open_custom_value(app, k);
        }
    }
    out.link
}

pub fn custom_tracking(app: &mut App, page: &mut Page) {
    let p = page.p;
    let row = back_row(app, page);
    let kebab = Rect::from_min_size(pos2(row.right() - 8.0 - 38.0, row.top() + 0.5), vec2(38.0, 38.0));
    if tool_kebab(page, kebab).clicked() {
        app.open_menu(
            kebab,
            240.0,
            vec![
                MenuItem::new("Learn about tracking protection", run(|app| app.notify("Custom options follow the tracking protection reference screens; header changes apply to HTTP only."))),
                MenuItem::sep(),
                MenuItem::new(
                    "Reset custom settings",
                    run(|app| {
                        app.s.custom_tracking = CustomTracking::default();
                        app.persist();
                        app.configure();
                        app.notify("Custom tracking settings reset");
                    }),
                )
                .danger(),
            ],
        );
    }
    title(page, "Custom");
    let s = text_at(page.ui, pos2(page.x, page.y), txt("Allows you to set your own tracking protection parameters", 14.0, W::Regular, p.text2).wrap(page.w).lh(20.0));
    page.y += s.y.max(20.0);
    let mut m = 22.0;
    section(page, &mut m, "General");
    custom_toggle_row(app, page, &mut m, "blockTrackers", "Block trackers", &[Seg::T("Blocks trackers and web analytics using the enabled Tracking Protection filter")], None, None);
    custom_toggle_row(app, page, &mut m, "strip", "Remove tracking parameters from URLs", &[Seg::T("Removes identifying parameters such as utm_source and fbclid from plain HTTP URLs")], None, None);
    let dnt = [Seg::T("Sends the "), Seg::L("Global Privacy Control"), Seg::T(" and "), Seg::L("Do Not Track"), Seg::T(" signals to the websites you visit")];
    match custom_toggle_row(app, page, &mut m, "dnt", "Ask websites not to track me", &dnt, None, None) {
        Some(1) => app.notify("Global Privacy Control asks sites and services not to sell or share your data."),
        Some(3) => app.notify("Do Not Track asks websites not to track your browsing."),
        _ => {}
    }
    section(page, &mut m, "Headers");
    custom_toggle_row(app, page, &mut m, "blockEtag", "Block ETag and If-None-Match headers", &[Seg::T("Removes the ETag and If-None-Match headers from requests and responses to prevent tracking by them")], None, None);
    custom_toggle_row(
        app,
        page,
        &mut m,
        "blockAuth",
        "Block third-party Authorization header",
        &[Seg::T("Disables cached authorization data that can be used for tracking")],
        None,
        Some("May interfere with the functionality of some browser extensions and websites"),
    );
    custom_toggle_row(app, page, &mut m, "removeClientData", "Remove X-Client-Data header", &[Seg::T("Blocks Google Chrome from sending its version and modifications information to Google domains")], None, None);
    let referer = app.s.custom_tracking.referer.clone();
    custom_toggle_row(app, page, &mut m, "hideReferer", "Hide Referer from third parties", &[Seg::T("Prevents third parties from knowing what websites you visit")], Some(("Custom Referer:", &referer, "referer")), None);
    let ua = app.s.custom_tracking.user_agent.clone();
    custom_toggle_row(app, page, &mut m, "hideUserAgent", "Hide User-Agent", &[Seg::T("Removes identifying information from the User-Agent header")], Some(("Custom User-Agent:", &ua, "userAgent")), None);
    let ip = app.s.custom_tracking.ip.clone();
    custom_toggle_row(
        app,
        page,
        &mut m,
        "maskIp",
        "Send an X-Forwarded-For header",
        &[Seg::T("Adds the X-Forwarded-For header below to plain HTTP requests. This does not hide your IP address from the server")],
        Some(("Custom IP address:", &ip, "ip")),
        None,
    );
    hint(page, &mut m, "These options modify domain blocking and plain HTTP request headers (DNT/GPC, Referer, User-Agent, X-Forwarded-For, Authorization, ETag, X-Client-Data). HTTPS is tunneled without decryption, so headers, URLs and cookies inside HTTPS are not changed.");
}

/// `openCustomValueModal(key)`.
pub(crate) fn open_custom_value(app: &mut App, key: &'static str) {
    let c = &app.s.custom_tracking;
    let value = match key {
        "referer" => c.referer.clone(),
        "userAgent" => c.user_agent.clone(),
        "ip" => c.ip.clone(),
        _ => return,
    };
    {
        let mut g = d();
        g.custom_key = key;
        g.custom_value = value;
        g.focus = true;
    }
    let title = custom_spec(key).0;
    app.custom_dialog(title, 440.0, custom_value_dialog);
}

fn custom_spec(key: &str) -> (&'static str, &'static str, &'static str) {
    match key {
        "referer" => ("Custom Referer", "Send this Referer value instead of the site's own.", "Default"),
        "userAgent" => ("Custom User-Agent", "Send this User-Agent value to websites.", "Default"),
        _ => ("Custom IP address", "The IP address websites will see in X-Forwarded-For.", "208.54.104.184"),
    }
}

fn custom_value_dialog(app: &mut App, ui: &mut Ui) {
    let key = d().custom_key;
    let (_, body, placeholder) = custom_spec(key);
    let mut value = d().custom_value.clone();
    let mut page = dialog_page(app, ui, "custom-value");
    let p = page.p;
    para(&mut page, body);
    // `.modal input.url-input`: 8 px top margin, 40 tall.
    page.y += 8.0;
    let id = page.next_id("input");
    let r = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, 40.0));
    take_focus(page.ui, id);
    let resp = modal_input(page.ui, &p, r, &mut value, placeholder, id);
    let enter = enter_pressed(page.ui, &resp);
    page.y += 40.0;
    d().custom_value = value.clone();
    let act = page.actions(&[("Cancel", Kind::Secondary), ("Save", Kind::Primary)]);
    page.finish();
    match act {
        Some(0) => app.close_modal(),
        Some(1) => save_custom_value(app, key, &value),
        _ if enter => save_custom_value(app, key, &value),
        _ => {}
    }
}

/// `save-custom-value`.
fn save_custom_value(app: &mut App, key: &str, value: &str) {
    let v = value.trim();
    let v = if v.is_empty() { "Default".to_string() } else { v.to_string() };
    let c = &mut app.s.custom_tracking;
    match key {
        "referer" => c.referer = v,
        "userAgent" => c.user_agent = v,
        "ip" => c.ip = v,
        _ => return,
    }
    app.persist();
    app.close_modal();
    push_privacy(app);
}

// ---------------------------------------------------------------------------
// Annoyances

pub fn annoyances(app: &mut App, page: &mut Page) {
    let mut m = header(app, page, "annoyance", "Annoyance blocking", "Blocks annoying web elements such as cookie notices, social widgets, or in-page popups", None);
    let rows = [
        ("cookies", "Block cookie notices", "Blocks cookie consent forms on websites"),
        ("popups", "Block popups", "Blocks annoying popups that are unnecessary for website functionality"),
        ("banners", "Block mobile app banners", "Blocks irritating banners that promote websites' mobile apps"),
        ("widgets", "Block widgets", "Blocks third-party widgets including online assistants and live support chats"),
        ("other-annoyances", "Block other annoyances", "Blocks unusual annoying web elements"),
    ];
    for (id, title, desc) in rows {
        at(page, &mut m, 0.0);
        let on = filter_on(app, id);
        if adv_row(page, Adv::new(title, &[Seg::T(desc)], Ctl::Switch(on))).toggled {
            toggle_filter(app, id);
        }
        m = 6.0;
    }
    hint(page, &mut m, "Each switch enables or disables its installed Annoyances filter; the Filter Editor reflects the same state.");
}

// ---------------------------------------------------------------------------
// Ad blocking

fn adblock_flag<'a>(app: &'a mut App, key: &str) -> Option<&'a mut bool> {
    let a = &mut app.s.adblocking;
    Some(match key {
        "basic" => &mut a.basic,
        "popups" => &mut a.popups,
        "assistant" => &mut a.assistant,
        "searchAds" => &mut a.search_ads,
        "windowsAds" => &mut a.windows_ads,
        "language" => &mut a.language,
        _ => return None,
    })
}

/// `toggle-adblocking`.
fn toggle_adblocking(app: &mut App, key: &str) {
    if let Some(v) = adblock_flag(app, key) {
        *v = !*v;
    }
    app.persist();
    if matches!(key, "basic" | "language" | "popups" | "assistant") {
        app.configure();
    }
}

pub fn adblocking(app: &mut App, page: &mut Page) {
    let mut m = header(app, page, "ads", "Ad blocking", "Blocks unwanted ads like popups, banners and video ads", None);
    let mut rows = vec![
        ("basic", "Basic protection", "Removes most ads from websites"),
        ("popups", "Block pop-ups", "Stops pop-up and pop-under windows that open without your click. Pop-ups you open yourself still work, and a small notice lets you open a blocked one"),
        ("assistant", "Show the CleanNet Assistant on pages", "A shield button in the corner of filtered pages: turn filtering off for the site, pause it for 30 seconds or block an element. The CleanNet Shield extension shows the same button"),
        ("searchAds", "Block search ads and self-promotion", "Blocks ads in search results and self-promotion of websites"),
    ];
    if platform_name() == "Windows" {
        rows.push(("windowsAds", "Disable Windows OS ads", "Blocks all Microsoft ads in your Windows operating system, such as Start menu suggestions, sponsored apps, or tips"));
    }
    for (key, title, desc) in rows {
        at(page, &mut m, 0.0);
        let on = adblock_flag(app, key).map(|v| *v).unwrap_or(false);
        if adv_row(page, Adv::new(title, &[Seg::T(desc)], Ctl::Switch(on))).toggled {
            toggle_adblocking(app, key);
        }
        m = 6.0;
    }
    at(page, &mut m, 0.0);
    let mut a = Adv::new("Language-specific ad blocking", &[Seg::T("Blocks ads on websites in specified languages")], Ctl::SwitchChevron(app.s.adblocking.language));
    a.clickable = true;
    let out = adv_row(page, a);
    if out.toggled {
        toggle_adblocking(app, "language");
    } else if out.clicked {
        app.go("protection/adblocking/language");
    }
    page.y += 6.0;
    let mut a = Adv::new("User rules", &[Seg::T("Contains manually added rules and rules created via filtering log")], Ctl::SwitchChevron(user_rules_on(app)));
    a.clickable = true;
    let out = adv_row(page, a);
    if out.toggled {
        toggle_user_rules(app);
    } else if out.clicked {
        app.go("protection/adblocking/rules");
    }
    m = 6.0;
    let windows = platform_name() == "Windows";
    let text = format!(
        "Ads are removed in two ways: blocked requests, and page rules that hide ad slots and switch off ad scripts inside each page. Page rules and the pop-up blocker run on HTTPS sites when HTTPS filtering with the CleanNet certificate is on, and in any browser with the CleanNet Shield extension. The search-ad{} switches are stored preferences; this build does not modify {}.",
        if windows { " and Windows OS-ad" } else { "" },
        platform_name()
    );
    hint(page, &mut m, &text);
}

// ---------------------------------------------------------------------------
// User rules

pub fn user_rules(app: &mut App, page: &mut Page) {
    let p = page.p;
    let row = back_row(app, page);
    // The kebab sits at the right, next to the switch (`.head-tools` margin-right: 8px), so its
    // menu drops down right-aligned beneath it.
    let kebab = Rect::from_min_size(pos2(row.right() - 38.0 - 8.0 - 38.0, row.top() + 0.5), vec2(38.0, 38.0));
    if tool_kebab(page, kebab).clicked() {
        app.open_menu(
            kebab,
            210.0,
            vec![
                MenuItem::new("Rule syntax", run(open_rule_syntax)),
                MenuItem::new("Open editor", run(open_rule_editor)),
                MenuItem::new("Import", run(import_user_rules)),
                MenuItem::new("Export", run(open_export)),
                MenuItem::sep(),
                MenuItem::new(
                    "Delete all",
                    run(|app| {
                        app.confirm("Delete all user rules", "Every user rule will be removed. This cannot be undone.", "Delete all", true, |app| {
                            app.s.user_rules.clear();
                            app.persist();
                            app.configure();
                            app.close_modal();
                            app.notify("All user rules deleted");
                        })
                    }),
                )
                .danger(),
            ],
        );
    }
    let sid = page.next_id("rules-switch");
    if switch_at(page.ui, &p, pos2(row.right() - 38.0, row.top() + 6.3), user_rules_on(app), sid).clicked() {
        toggle_user_rules(app);
    }
    title(page, "User rules");
    let s = text_at(page.ui, pos2(page.x, page.y), txt("Contains your manually added rules and rules created via the filtering log", 14.0, W::Regular, p.text2).wrap(page.w).lh(20.0));
    page.y += s.y.max(20.0);
    let mut m = 22.0;
    at(page, &mut m, 30.0);
    let mut q = d().rule_query.clone();
    search_box(page, &mut q, "rule-search");
    d().rule_query = q.clone();
    m = 12.0;
    if link_row(page, &mut m, "+ Create rule") {
        app.go("protection/adblocking/rules/create");
    }
    let ql = q.to_lowercase();
    let rules: Vec<(usize, String)> = app.s.user_rules.iter().enumerate().filter(|(_, r)| ql.is_empty() || r.to_lowercase().contains(&ql)).map(|(i, r)| (i, r.clone())).collect();
    if rules.is_empty() {
        empty_state(page, "No rules yet");
        return;
    }
    // `.rules-list`: padding 4 18 12; `.rule-row`: 38 px, line under each.
    page.y += 4.0;
    let x = page.x + 18.0;
    let w = page.w - 36.0;
    let mut delete = None;
    for (i, rule) in rules {
        let r = Rect::from_min_size(pos2(x, page.y), vec2(w, 38.0));
        hline(page.ui, r.left(), r.right(), r.bottom() - 1.0, p.line);
        // Measured against `.rule-text` (Consolas 13): text_mid's Segoe UI
        // calibration sets Consolas 3 px high.
        crate::widgets::text_clip(page.ui, r.left(), r.center().y + 3.0, w - 24.0 - 12.0, txt(&rule, 13.0, W::Mono, p.text));
        let del = Rect::from_center_size(pos2(r.right() - 12.0, r.center().y), vec2(24.0, 24.0));
        let id = Id::new(("user-rule-del", i));
        let resp = hit(page.ui, del, id);
        let h = anim::hover(page.ui.ctx(), id, resp.hovered(), 0.15);
        // `.rule-del`: a 9 px "✕" in text-2, red on hover.
        icon(page.ui, "close", del.center() - vec2(0.5, 0.0), 18.0, mix(p.bad, p.text2, h));
        if resp.clicked() {
            delete = Some(i);
        }
        page.y += 38.0;
    }
    page.y += 12.0;
    if let Some(i) = delete {
        if i < app.s.user_rules.len() {
            app.s.user_rules.remove(i);
            sync_user_rule_count(app);
            app.persist();
            app.configure();
        }
    }
}

fn open_rule_syntax(app: &mut App) {
    app.custom_dialog("Rule syntax", 440.0, rule_syntax_dialog);
}

fn rule_syntax_dialog(app: &mut App, ui: &mut Ui) {
    let mut page = dialog_page(app, ui, "rule-syntax");
    let p = page.p;
    let paras: [&[Seg]; 6] = [
        &[Seg::B("Block a request"), Seg::T(" — "), Seg::K("||ads.example.com^"), Seg::T(" blocks the domain and subdomains.")],
        &[Seg::B("Allow a request"), Seg::T(" — "), Seg::K("@@||good.example.com^"), Seg::T(" makes an exception.")],
        &[Seg::B("Resource types"), Seg::T(" — "), Seg::K("||ads.example.com^$script,image"), Seg::T(" limits the rule to scripts and images.")],
        &[Seg::B("Third-party only"), Seg::T(" — "), Seg::K("||tracker.example^$third-party"), Seg::T(" blocks only cross-site requests.")],
        &[Seg::B("Paths and wildcards"), Seg::T(" — "), Seg::K("/ad-banner/*"), Seg::T(", "), Seg::K("*"), Seg::T(" matches any text and "), Seg::K("^"), Seg::T(" is a separator.")],
        &[Seg::B("Cosmetic rules"), Seg::T(" — "), Seg::K("example.com##.ad"), Seg::T(" hides an element; this needs HTTPS decryption/script injection.")],
    ];
    // `.syntax-body p`: 14 / 20, 8 px apart. A line holding inline code is
    // 1 px taller in the browser (Consolas sits lower than Segoe UI); the
    // fifth paragraph has code on both of its lines.
    let code_lines = [1.0, 1.0, 1.0, 1.0, 2.0, 1.0];
    for (i, segs) in paras.iter().enumerate() {
        // Code rises above the text's line box, so the text sits 1 px lower.
        let (h, _) = rich(page.ui, &p, pos2(page.x, page.y + 1.0), page.w, 14.0, 20.0, p.text2, segs, Id::new(("syntax", i)));
        page.y += h + code_lines[i] + 8.0;
    }
    let s = text_at(page.ui, pos2(page.x, page.y), txt("Reference: AdGuard knowledge base — creating your own filters (adguard.com/kb).", 14.0, W::Regular, p.text2).wrap(page.w).lh(20.0));
    page.y += s.y;
    let act = page.actions(&[("Close", Kind::Secondary)]);
    page.finish();
    if act.is_some() {
        app.close_modal();
    }
}

/// "Filtering rules syntax" (DNS and filter editors; `.syntax-body`).
pub(crate) fn filtering_syntax_dialog(app: &mut App, ui: &mut Ui) {
    let mut page = dialog_page(app, ui, "filtering-syntax");
    let p = page.p;
    let paras: [&[Seg]; 5] = [
        &[Seg::B("Block a domain"), Seg::T(" — "), Seg::K("||ads.example.com^"), Seg::T(" blocks that domain and its subdomains.")],
        &[Seg::B("Allow a domain"), Seg::T(" — "), Seg::K("@@||good.example.com^"), Seg::T(" makes an exception.")],
        &[Seg::B("Wildcards"), Seg::T(" — "), Seg::K("*"), Seg::T(" matches any text, "), Seg::K("^"), Seg::T(" marks the end of a domain.")],
        &[Seg::B("Regular expressions"), Seg::T(" — "), Seg::K("/banner[0-9]+/"), Seg::T(" matches by pattern.")],
        &[
            Seg::B("Cosmetic rules"),
            Seg::T(" — "),
            Seg::K("example.com##.ad"),
            Seg::T(" hides an element. In this build, cosmetic and scriptlet rules need HTTPS decryption or a browser assistant, so they are stored but not injected."),
        ],
    ];
    // As `rule_syntax_dialog`: each paragraph has code on its first line only.
    for (i, segs) in paras.iter().enumerate() {
        let (h, _) = rich(page.ui, &p, pos2(page.x, page.y + 1.0), page.w, 14.0, 20.0, p.text2, segs, Id::new(("fsyntax", i)));
        page.y += h + 1.0 + 8.0;
    }
    let s = text_at(page.ui, pos2(page.x, page.y), txt("Based on the public AdGuard knowledge base (adguard.com/kb) filtering-rules syntax.", 14.0, W::Regular, p.text2).wrap(page.w).lh(20.0));
    page.y += s.y;
    let act = page.actions(&[("Close", Kind::Secondary)]);
    page.finish();
    if act.is_some() {
        app.close_modal();
    }
}

pub(crate) fn open_rule_hotkeys(app: &mut App) {
    app.custom_dialog("Hotkeys", 440.0, hotkeys_dialog);
}

fn hotkeys_dialog(app: &mut App, ui: &mut Ui) {
    let mut page = dialog_page(app, ui, "hotkeys");
    let p = page.p;
    let keys = [
        ("Disable/enable rule ", "Ctrl + /"),
        ("Find ", "Ctrl + F"),
        ("Find and replace ", "Ctrl + H"),
        ("Delete current line ", "Ctrl + D"),
        ("Move line down ", "Alt + ↓"),
        ("Move line up ", "Alt + ↑"),
        ("Copy line down ", "Alt + Shift + ↓"),
        ("Copy line up ", "Alt + Shift + ↑"),
        ("Save ", "Ctrl + S"),
    ];
    for (i, (label, k)) in keys.iter().enumerate() {
        let (h, _) = rich(page.ui, &p, pos2(page.x, page.y), page.w, 14.0, 20.0, p.text2, &[Seg::T(label), Seg::B(k)], Id::new(("hotkey", i)));
        page.y += h + 8.0;
    }
    // The last `p` margin collapses into the actions' 20 px.
    page.y -= 8.0;
    let act = page.actions(&[("Close", Kind::Secondary)]);
    page.finish();
    if act.is_some() {
        app.close_modal();
    }
}

/// `open-rule-editor`.
fn open_rule_editor(app: &mut App) {
    d().rule_editor = app.s.user_rules.join("\n");
    app.custom_dialog("Rule editor", 820.0, rule_editor_dialog);
}

fn rule_editor_dialog(app: &mut App, ui: &mut Ui) {
    let mut page = dialog_page(app, ui, "rule-editor");
    let p = page.p;
    // `.re-links` at the right of the head row.
    let mut x = page.x + page.w;
    let mut open = None;
    for (i, label) in ["Hotkeys", "Rule syntax"].iter().enumerate() {
        let t = txt(label, 12.5, W::Regular, p.accent_text);
        let w = text_size(page.ui, &t).x;
        x -= w;
        let (_, c) = rich(page.ui, &p, pos2(x, page.y), w + 4.0, 12.5, 18.0, p.text, &[Seg::L(label)], Id::new(("re-link", i)));
        if c.is_some() {
            open = Some(i);
        }
        x -= 16.0;
    }
    // `.re-head` (18) + the textarea's 10 px top margin.
    page.y += 28.0;
    let mut text = d().rule_editor.clone();
    let r = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, 420.0));
    let id = page.next_id("rule-editor-text");
    let resp = text_area(page.ui, &p, r, &mut text, "", id);
    let ctrl_s = resp.has_focus() && page.ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S));
    d().rule_editor = text.clone();
    // The textarea is inline-block: its line box adds 6 px below it.
    page.y += 420.0 + 5.3; // an inline-block textarea sits on a text baseline
    let act = page.actions(&[("Save", Kind::Primary)]);
    page.finish();
    match open {
        Some(0) => return open_rule_hotkeys(app),
        Some(_) => return open_rule_syntax(app),
        None => {}
    }
    if act.is_some() || ctrl_s {
        let lines: Vec<String> = text.lines().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        let n = lines.len();
        app.s.user_rules = lines;
        sync_user_rule_count(app);
        app.persist();
        app.configure();
        app.close_modal();
        app.notify(format!("{n} user rules saved"));
    }
}

/// `export-user-rules`.
pub(crate) fn open_export(app: &mut App) {
    d().export_text = app.s.user_rules.join("\n");
    app.custom_dialog("Export user rules", 440.0, export_dialog);
}

fn export_dialog(app: &mut App, ui: &mut Ui) {
    let mut page = dialog_page(app, ui, "export");
    let p = page.p;
    para(&mut page, "Copy these rules into a text file.");
    let mut text = d().export_text.clone();
    let r = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, 220.0));
    let id = page.next_id("export-text");
    text_area_look(page.ui, &p, r, &mut text, "", id, AreaLook::legacy_green());
    d().export_text = text.clone();
    page.y += 220.0 + 5.3; // an inline-block textarea sits on a text baseline
    let act = page.actions(&[("Copy", Kind::Primary)]);
    let ctx = page.ui.ctx().clone();
    page.finish();
    if act.is_some() {
        ctx.copy_text(text);
        app.notify("User rules copied");
    }
}

/// `import-user-rules`: a text file, one rule per line.
fn import_user_rules(app: &mut App) {
    if app.shot_mode() {
        return;
    }
    app.backend.call(
        || pick_file(&[("Text files", "*.txt"), ("All files", "*.*")]).and_then(|path| std::fs::read(path).ok()).map(|b| String::from_utf8_lossy(&b).into_owned()),
        |app, text| {
            let Some(text) = text else { return };
            let lines: Vec<String> = text.lines().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            let n = lines.len();
            app.s.user_rules.extend(lines);
            app.persist();
            app.configure();
            app.notify(format!("{n} rules imported"));
        },
    );
}

// ---------------------------------------------------------------------------
// Create rule

/// `normalizeWebsite()`: the host name of a URL or address, without www.
fn normalize_website(text: &str) -> String {
    let mut s = text.trim().to_lowercase();
    if s.is_empty() {
        return s;
    }
    if let Some(i) = s.find("://") {
        if i > 0 && s[..i].chars().all(|c| c.is_ascii_lowercase()) {
            s = s[i + 3..].to_string();
        }
    }
    let host = s.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = if host.starts_with('[') {
        host.split(']').next().map(|h| format!("{h}]")).unwrap_or_default()
    } else {
        host.split(':').next().unwrap_or("").to_string()
    };
    host.strip_prefix("www.").map(str::to_string).unwrap_or(host)
}

pub fn create_rule(app: &mut App, page: &mut Page) {
    let p = page.p;
    back_row(app, page);
    title(page, "Create rule");
    let mut a = Adv::new("Block requests", &[], Ctl::Chevron);
    a.icon = Some(("adblock", crate::theme::hex("#ff6b6b")));
    adv_row(page, a);
    let mut m = 6.0;
    let field = |page: &mut Page, m: &mut f32, label: &str| {
        at(page, m, 28.0);
        text_at(page.ui, pos2(page.x, page.y), txt(label, 13.0, W::Regular, page.p.text2).lh(18.85));
        page.y += 18.85;
        *m = 7.0;
    };
    field(page, &mut m, "Block requests to this domain");
    at(page, &mut m, 13.0);
    let mut domain = d().rule_domain.clone();
    let id = page.next_id("rule-domain");
    let r = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, 44.0));
    domain_input(page.ui, &p, r, &mut domain, id);
    d().rule_domain = domain.clone();
    page.y += 44.0;
    field(page, &mut m, "Block this content");
    at(page, &mut m, 0.0);
    let mut a = Adv::new("None selected", &[], Ctl::Caret);
    a.clickable = true;
    if adv_row(page, a).clicked {
        app.notify("Content-type selection is available for element rules; this page creates a domain block.");
    }
    m = 6.0;
    field(page, &mut m, "Apply the rule to these websites");
    at(page, &mut m, 0.0);
    let mut a = Adv::new("All", &[], Ctl::Caret);
    a.clickable = true;
    if adv_row(page, a).clicked {
        app.notify("Domain rules apply to all websites.");
    }
    m = 6.0;
    for (i, label) in ["Set to high priority", "Add comment"].iter().enumerate() {
        at(page, &mut m, 14.0);
        let on = if i == 0 { d().rule_priority } else { d().rule_comment };
        let id = page.next_id("rule-check");
        let row = Rect::from_min_size(pos2(page.x, page.y), vec2(32.0 + text_size(page.ui, &txt(label, 13.0, W::Regular, p.text)).x, 22.0));
        let lr = hit(page.ui, row, id.with("label"));
        let cr = checkbox_at(page.ui, &p, pos2(page.x + 4.0, page.y + 3.0), on, id);
        text_mid(page.ui, page.x + 32.0, row.center().y, txt(label, 13.0, W::Regular, p.text));
        if lr.clicked() || cr.clicked() {
            let mut g = d();
            if i == 0 {
                g.rule_priority = !on;
            } else {
                g.rule_comment = !on;
            }
        }
        page.y += 22.0;
    }
    at(page, &mut m, 24.0);
    let create = Rect::from_min_size(pos2(page.x, page.y), vec2(132.0, 40.0));
    let cancel = Rect::from_min_size(pos2(page.x + 142.0, page.y + 40.0), vec2(132.0, 40.0));
    let cid = page.next_id("rule-create");
    let xid = page.next_id("rule-cancel");
    let clicked_create = button_at(page.ui, &p, create, "Create", None, Kind::Primary, true, cid).clicked();
    let clicked_cancel = button_at(page.ui, &p, cancel, "Cancel", None, Kind::Secondary, true, xid).clicked();
    page.y += 80.0;
    if clicked_cancel {
        app.back();
    }
    if clicked_create {
        save_user_rule(app, &domain);
    }
}

/// `.url-input` on the create-rule page (44 px, 10 px radius).
fn domain_input(ui: &mut Ui, p: &Palette, rect: Rect, value: &mut String, id: Id) {
    let focused = ui.ctx().memory(|m| m.has_focus(id));
    let f = anim::hover(ui.ctx(), id.with("focus"), focused, 0.15);
    frame(ui, rect, 10.0, p.bg, mix(p.accent, p.line2, f));
    let inner = Rect::from_min_max(pos2(rect.left() + 15.0, rect.center().y - 9.0), pos2(rect.right() - 15.0, rect.center().y + 10.0));
    let fid = font(13.33, W::Regular);
    let edit = egui::TextEdit::singleline(value)
        .id(id)
        .frame(false)
        .font(fid.clone())
        .text_color(p.text)
        .hint_text(egui::RichText::new("example.com").color(p.text3).font(fid))
        .margin(egui::Margin::ZERO)
        .desired_width(inner.width());
    ui.put(inner, edit);
}

/// `save-user-rule`.
fn save_user_rule(app: &mut App, input: &str) {
    let domain = normalize_website(input);
    if domain.is_empty() {
        app.notify("Enter a domain first");
        return;
    }
    let rule = format!("||{domain}^");
    if !app.s.user_rules.contains(&rule) {
        app.s.user_rules.push(rule);
    }
    sync_user_rule_count(app);
    app.persist();
    app.configure();
    d().rule_domain.clear();
    app.go("protection/adblocking/rules");
    app.notify("Rule created");
}

// ---------------------------------------------------------------------------
// Language-specific ad blocking

pub fn language_filters(app: &mut App, page: &mut Page) {
    let mut m = header(app, page, "ads", "Language-specific ad blocking", "Blocks ads on websites in specific languages", None);
    at(page, &mut m, 0.0);
    if adv_row(page, Adv::new("Automatically activate language-specific filters", &[], Ctl::Switch(app.s.adblocking.auto_language))).toggled {
        app.s.adblocking.auto_language = !app.s.adblocking.auto_language;
        app.persist();
    }
    m = 6.0;
    section(page, &mut m, "Languages");
    at(page, &mut m, 30.0);
    let mut q = d().lang_query.clone();
    search_box(page, &mut q, "lang-search");
    d().lang_query = q.clone();
    m = 12.0;
    let ql = q.to_lowercase();
    let rows: Vec<(String, String, String, bool)> = app
        .s
        .filters
        .iter()
        .find(|g| g.id == "language")
        .map(|g| {
            g.filters
                .iter()
                .filter(|f| ql.is_empty() || f.name.to_lowercase().contains(&ql))
                .map(|f| (f.id.clone(), f.name.clone(), format!("Updated: {}", format_updated(&f.updated)), f.on))
                .collect()
        })
        .unwrap_or_default();
    if rows.is_empty() {
        at(page, &mut m, 0.0);
        page.y += 12.0;
        let s = text_at(page.ui, pos2(page.x, page.y), txt("No installed language list matches.", 13.0, W::Regular, page.p.text3).wrap(page.w).lh(19.0));
        page.y += s.y + 10.0;
    }
    for (id, name, updated, on) in rows {
        at(page, &mut m, 0.0);
        if adv_row(page, Adv::new(&name, &[Seg::T(&updated)], Ctl::Switch(on))).toggled {
            toggle_filter(app, &id);
        }
        m = 6.0;
    }
    hint(page, &mut m, "Only language lists already installed in the Filter Editor appear here. More lists can be added from the Filters picker; each switch enables that list in the proxy.");
}

/// `formatUpdated(iso)`: "12/7/2026 11:39:39 PM" in local time.
fn format_updated(iso: &str) -> String {
    let Some(secs) = parse_iso(iso) else { return String::new() };
    let t = secs + local_offset_secs();
    let days = t.div_euclid(86_400);
    let tod = t.rem_euclid(86_400);
    let (y, mo, dd) = civil_from_days(days);
    let h24 = tod / 3600;
    let h = if h24 % 12 == 0 { 12 } else { h24 % 12 };
    format!("{}/{}/{} {}:{:02}:{:02} {}", mo, dd, y, h, (tod % 3600) / 60, tod % 60, if h24 < 12 { "AM" } else { "PM" })
}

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

/// Seconds since the epoch for `YYYY-MM-DD[THH:MM[:SS[.fff]]][Z|±HH:MM]`
/// (a date alone is UTC, as `new Date()` reads it).
fn parse_iso(s: &str) -> Option<i64> {
    let s = s.trim();
    let num = |a: usize, b: usize| s.get(a..b).and_then(|x| x.parse::<i64>().ok());
    let (y, mo, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    if s.get(4..5) != Some("-") || s.get(7..8) != Some("-") || !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    let mut secs = days_from_civil(y, mo, d) * 86_400;
    if s.len() <= 10 {
        return Some(secs);
    }
    let (h, mi) = (num(11, 13)?, num(14, 16)?);
    let sec = if s.get(16..17) == Some(":") { num(17, 19)? } else { 0 };
    secs += h * 3600 + mi * 60 + sec;
    let rest = &s[16..];
    let zone = rest.find(['Z', '+']).or_else(|| rest.rfind('-'));
    match zone.map(|i| &rest[i..]) {
        Some("Z") => Some(secs),
        Some(z) if z.len() >= 6 => {
            let sign = if z.starts_with('-') { -1 } else { 1 };
            let oh = z.get(1..3)?.parse::<i64>().ok()?;
            let om = z.get(4..6)?.parse::<i64>().ok()?;
            Some(secs - sign * (oh * 3600 + om * 60))
        }
        // No zone: local time.
        _ => Some(secs - local_offset_secs()),
    }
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

// ---------------------------------------------------------------------------
// Browsing security

pub fn browsing(app: &mut App, page: &mut Page) {
    let mut m = header(app, page, "browsing", "Browsing security", "Blocks requests to malicious and phishing websites", None);
    hint(page, &mut m, "Browsing security blocks domains from the malicious-URL list in the local filter database when that list is present. Notification and telemetry options are not implemented in this build, and no data is sent.");
}

// ---------------------------------------------------------------------------
// Extensions

pub fn extensions(app: &mut App, page: &mut Page) {
    let p = page.p;
    let mut m = header(
        app,
        page,
        "extensions",
        "Extensions",
        "Allows adding userscripts and userstyles to extend CleanNet' functionality and improve your web experience",
        Some(("Learn more about extensions", "Userscripts are listed here. CleanNet's own page rules and pop-up blocker run without them.")),
    );
    at(page, &mut m, 0.0);
    let auto = app.s.extensions.auto_detect;
    if adv_row(page, Adv::new("Automatically detect userscripts", &[Seg::T("Detects userscripts you're trying to install and offers to add them directly to the CleanNet app")], Ctl::Switch(auto))).toggled {
        app.s.extensions.auto_detect = !auto;
        app.persist();
    }
    m = 6.0;
    section(page, &mut m, "Installed extensions");
    if link_row(page, &mut m, "+ Add extension") {
        open_add_extension(app);
    }
    let items: Vec<ExtItem> = app.s.extensions.items.clone();
    for item in &items {
        let y = page.y;
        let id = Id::new(("ext-row", item.id.clone()));
        if fe_check(page.ui, &p, pos2(page.x, y + 16.0), item.on, id.with("check")).clicked() {
            if let Some(it) = app.s.extensions.items.iter_mut().find(|x| x.id == item.id) {
                it.on = !it.on;
            }
            app.persist();
            push_userscripts(app);
        }
        let tx = page.x + 33.0;
        let tw = page.w - 33.0 - 16.0 - 36.0;
        crate::widgets::text_clip(page.ui, tx, y + 14.0 + 10.0, tw, txt(&item.name, 15.0, W::Semibold, p.text));
        text_at(page.ui, pos2(tx, y + 36.0), txt(&item.kind, 12.5, W::Regular, p.text2).lh(18.1));
        let meta = format!("{}, last updated on {}", item.version, item.updated);
        text_at(page.ui, pos2(tx, y + 57.1), txt(&meta, 12.0, W::Regular, p.text2).lh(17.4));
        let kebab = Rect::from_min_size(pos2(page.x + page.w - 36.0, y + 14.0), vec2(36.0, 36.0));
        let kid = id.with("kebab");
        let kr = hit(page.ui, kebab, kid);
        let kh = anim::hover(page.ui.ctx(), kid, kr.hovered(), 0.15);
        fill(page.ui, kebab, 18.0, fade(p.s2, kh));
        kebab_dots(page.ui, kebab.center(), 18.0, p.text);
        if kr.clicked() {
            extension_menu(app, kebab, &item.id);
        }
        hline(page.ui, page.x, page.x + page.w, y + 88.5, p.line);
        page.y = y + 89.5;
    }
    let status = d().us_status;
    if let Some((running, missing)) = status {
        let text = format!(
            "{running} extension{} running{}.",
            if running == 1 { "" } else { "s" },
            if missing > 0 { format!(", {missing} not downloaded yet") } else { String::new() }
        );
        hint(page, &mut m, &text);
    }
    hint(page, &mut m, "Enabled userscripts and userstyles run in every page CleanNet filters: HTTPS pages when HTTPS filtering is on, and plain HTTP pages. AdGuard's scripts are downloaded from AdGuard the first time they are enabled. Scripts keep their settings in each site's own storage.");
}

/// `extension-menu`.
fn extension_menu(app: &mut App, anchor: Rect, id: &str) {
    let (a, b, c, e) = (id.to_string(), id.to_string(), id.to_string(), id.to_string());
    app.open_menu(
        anchor,
        190.0,
        vec![
            MenuItem::new("Homepage", run(|app| app.notify("Third-party userscripts are downloaded from their publisher on demand"))),
            MenuItem::new("Reinstall", run(move |app| reinstall_extension(app, &a))),
            MenuItem::new("Edit", run(move |app| edit_extension(app, &b))),
            MenuItem::new("Storage", run(move |app| open_storage(app, &c))),
            MenuItem::sep(),
            MenuItem::new(
                "Remove",
                run(move |app| {
                    app.s.extensions.items.retain(|x| x.id != e);
                    app.persist();
                    push_userscripts(app);
                }),
            )
            .danger(),
        ],
    );
}

/// `ext-reinstall`.
fn reinstall_extension(app: &mut App, id: &str) {
    let url = app.s.extensions.items.iter().find(|x| x.id == id).and_then(|x| x.url.clone()).filter(|u| !u.is_empty());
    if !(["assistant", "extra", "popup"].contains(&id) || url.is_some()) {
        app.notify("Bundled CleanNet scripts are up to date");
        return;
    }
    app.notify("Updating extension from its source…");
    if app.shot_mode() {
        return;
    }
    let id = id.to_string();
    let job_id = id.clone();
    app.backend.call(
        move || cleannet::system::update_userscript_blocking(job_id, url),
        move |app, r| match r {
            Ok(_) => {
                if let Some(it) = app.s.extensions.items.iter_mut().find(|x| x.id == id) {
                    it.updated = super::format_now();
                }
                app.persist();
                push_userscripts(app);
                app.notify("Extension updated");
            }
            Err(e) => app.notify(if e.is_empty() { "Update failed".to_string() } else { e }),
        },
    );
}

/// `ext-edit`: load the installed script text, then open the editor.
fn edit_extension(app: &mut App, id: &str) {
    let Some(it) = app.s.extensions.items.iter().find(|x| x.id == id).cloned() else { return };
    let job_id = it.id.clone();
    app.backend.call(
        move || cleannet::system::load_extension_code(job_id),
        move |app, code| {
            let code = if !code.is_empty() {
                code
            } else {
                it.code.clone().filter(|c| !c.is_empty()).unwrap_or_else(|| format!("// CleanNet userscript: {}\n// Edit the script body here.\n", it.name))
            };
            open_extension_editor(app, &it, code);
        },
    );
}

/// `openExtensionEditor(item, code)`.
fn open_extension_editor(app: &mut App, item: &ExtItem, code: String) {
    {
        let mut g = d();
        g.se_id = item.id.clone();
        g.se_code = code;
        g.se_wrap = false;
    }
    app.custom_dialog_styled(&item.name, 800.0, crate::app::DialogStyle::SCRIPT_EDITOR, extension_editor_dialog);
}

fn editor_tool(ui: &Ui, p: &Palette, rect: Rect, glyph: &str, id: Id) -> egui::Response {
    let resp = hit(ui, rect, id);
    let h = anim::hover(ui.ctx(), id, resp.hovered(), 0.15);
    // `.se-tool`: 30x28, radius 4, surface-3 on hover; 15 px svg or 13 px glyph.
    fill(ui, rect, 4.0, fade(p.s3, h));
    if glyph == "check" {
        icon(ui, "check", rect.center(), 15.0, p.text);
    } else {
        crate::widgets::label_center(ui, rect, txt(glyph, 13.0, W::Regular, p.text));
    }
    resp
}

fn extension_editor_dialog(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let mut page = dialog_page(app, ui, "ext-editor");
    let p = page.p;
    let code_id = Id::new("ext-edit-code");
    // `.se-toolbar`.
    // `.se-toolbar`: 38 tall, surface-2, line-2 border without a bottom edge,
    // top corners 6; 30x28 tools 2 apart after 8 px padding; a 1x20
    // line-strong separator with 6 px margins.
    let bar = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, 38.0));
    let top6 = egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 };
    page.ui.painter().rect_filled(bar, top6, p.line2);
    page.ui.painter().rect_filled(Rect::from_min_max(bar.min + vec2(1.0, 1.0), pos2(bar.right() - 1.0, bar.bottom())), egui::CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 }, p.s2);
    let tools = ["check", "✂", "⧉", "▣", "(/)", "🗑", "|", "↶", "↷", "⌕"];
    let mut x = bar.left() + 9.0;
    let mut clicked = None;
    for (i, g) in tools.iter().enumerate() {
        if *g == "|" {
            fill(page.ui, Rect::from_min_size(pos2(x + 6.0, bar.top() + 9.0), vec2(1.0, 20.0)), 0.0, p.line_strong);
            x += 13.0 + 2.0;
            continue;
        }
        let r = Rect::from_min_size(pos2(x, bar.top() + 5.0), vec2(30.0, 28.0));
        if editor_tool(page.ui, &p, r, g, Id::new(("se-tool", i))).clicked() {
            clicked = Some(*g);
        }
        x += 30.0 + 2.0;
    }
    page.y += 38.0;
    let (mut code, wrap) = {
        let g = d();
        (g.se_code.clone(), g.se_wrap)
    };
    // Toolbar actions on the editor's selection (`ext-cut` / `ext-copy` /
    // `ext-paste` / `ext-undo` / `ext-redo` / `ext-wrap`).
    match clicked {
        Some("✂") | Some("⧉") => {
            if let Some(mut st) = egui::text_edit::TextEditState::load(&ctx, code_id) {
                if let Some(range) = st.cursor.char_range() {
                    let [a, b] = range.sorted();
                    let (a, b) = (a.index, b.index);
                    if a < b {
                        let sel: String = code.chars().skip(a).take(b - a).collect();
                        ctx.copy_text(sel);
                        if clicked == Some("✂") {
                            code = code.chars().take(a).chain(code.chars().skip(b)).collect();
                            st.cursor.set_char_range(Some(egui::text_selection::CCursorRange::one(egui::text::CCursor::new(a))));
                            st.store(&ctx, code_id);
                        }
                    }
                }
            }
            ctx.memory_mut(|m| m.request_focus(code_id));
        }
        Some("▣") => {
            if let Some(clip) = clipboard_text() {
                let mut st = egui::text_edit::TextEditState::load(&ctx, code_id).unwrap_or_default();
                let n = code.chars().count();
                let (a, b) = st.cursor.char_range().map(|r| {
                    let [a, b] = r.sorted();
                    (a.index.min(n), b.index.min(n))
                }).unwrap_or((n, n));
                code = code.chars().take(a).chain(clip.chars()).chain(code.chars().skip(b)).collect();
                let at = a + clip.chars().count();
                st.cursor.set_char_range(Some(egui::text_selection::CCursorRange::one(egui::text::CCursor::new(at))));
                st.store(&ctx, code_id);
            }
            ctx.memory_mut(|m| m.request_focus(code_id));
        }
        Some("(/)") => d().se_wrap = !wrap,
        Some("🗑") => app.notify("Script history is kept for this session."),
        Some("⌕") => app.notify("Use your browser/system search to find text in the script."),
        Some("↶") | Some("↷") => {
            if let Some(mut st) = egui::text_edit::TextEditState::load(&ctx, code_id) {
                let mut undoer = st.undoer();
                let cur = (st.cursor.char_range().unwrap_or_default(), code.clone());
                let next = if clicked == Some("↶") { undoer.undo(&cur).cloned() } else { undoer.redo(&cur).cloned() };
                if let Some((range, text)) = next {
                    code = text;
                    st.cursor.set_char_range(Some(range));
                }
                st.set_undoer(undoer);
                st.store(&ctx, code_id);
            }
            ctx.memory_mut(|m| m.request_focus(code_id));
        }
        _ => {}
    }
    // `.se-body`: line numbers and the script.
    // `.se-body`: 430 tall, bg, line-2 border, bottom corners 6; a 44 px
    // surface-2 gutter; the code is padded 8 / 10.
    let body = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, 430.0));
    let bot6 = egui::CornerRadius { nw: 0, ne: 0, sw: 6, se: 6 };
    page.ui.painter().rect_filled(body, bot6, p.line2);
    page.ui.painter().rect_filled(body.shrink(1.0), egui::CornerRadius { nw: 0, ne: 0, sw: 5, se: 5 }, p.bg);
    let gutter = 44.0;
    page.ui.painter().rect_filled(Rect::from_min_max(body.min + vec2(1.0, 1.0), pos2(body.left() + 1.0 + gutter, body.bottom() - 1.0)), egui::CornerRadius { nw: 0, ne: 0, sw: 5, se: 0 }, p.s2);
    let inner = Rect::from_min_max(pos2(body.left() + 1.0 + gutter + 10.0, body.top() + 9.0), pos2(body.right() - 11.0, body.bottom() - 9.0));
    let fid = font(12.5, W::Mono);
    let mut child = page.ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(body.left() + 1.0, inner.top()), inner.max)));
    child.set_clip_rect(Rect::from_min_max(pos2(body.left() + 1.0, body.top() + 1.0), body.max - vec2(1.0, 1.0)));
    let scroll = if wrap { egui::ScrollArea::vertical() } else { egui::ScrollArea::both() };
    let mut save_key = false;
    scroll.id_salt("ext-edit-scroll").auto_shrink([false, false]).show(&mut child, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let (gr, _) = ui.allocate_exact_size(vec2(gutter, 1.0), Sense::hover());
            ui.add_space(10.0);
            let wrap_w = if wrap { inner.width() } else { f32::INFINITY };
            let mut layouter = |ui: &Ui, s: &str, _w: f32| {
                let mut job = LayoutJob::simple(s.to_string(), fid.clone(), p.text, wrap_w);
                job.wrap.max_width = wrap_w;
                for sec in job.sections.iter_mut() {
                    sec.format.line_height = Some(18.0);
                }
                ui.fonts(|f| f.layout_job(job))
            };
            let out = egui::TextEdit::multiline(&mut code)
                .id(code_id)
                .frame(false)
                .font(fid.clone())
                .text_color(p.text)
                .margin(egui::Margin::ZERO)
                .desired_width(if wrap { inner.width() } else { f32::INFINITY })
                .desired_rows(20)
                .lock_focus(true)
                .code_editor()
                .layouter(&mut layouter)
                .show(ui);
            save_key = out.response.has_focus() && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S));
            // Line numbers: one per logical line.
            let mut line = 1;
            let mut start = true;
            for row in &out.galley.rows {
                if start {
                    let num = line.to_string();
                    // `.se-lines`: Consolas 12 / 18, text-2, right-aligned in 6 px padding.
                    let t = txt(&num, 12.0, W::Mono, p.text2).lh(18.0);
                    let tw = text_size(ui, &t).x;
                    text_at(ui, pos2(gr.left() + gutter - 6.0 - tw, out.galley_pos.y + row.rect.top()), t);
                    line += 1;
                }
                start = row.ends_with_newline;
            }
        });
    });
    d().se_code = code.clone();
    page.y += 430.0 + 20.0;
    // `.modal.script-editor .modal-actions`: Save at the left.
    let sw = button_width(page.ui, "Save", None, 13.5);
    let act = button_at(page.ui, &p, Rect::from_min_size(pos2(page.x, page.y), vec2(sw, 36.0)), "Save", None, Kind::Primary, true, page.id.with("save")).clicked().then_some(0);
    page.y += 36.0;
    page.finish();
    if act.is_some() || clicked == Some("check") || save_key {
        let id = d().se_id.clone();
        if let Some(it) = app.s.extensions.items.iter_mut().find(|x| x.id == id) {
            it.code = Some(code);
            app.persist();
            app.close_modal();
            push_userscripts(app);
            app.notify("Extension script saved");
        }
    }
}

/// `ext-storage`.
pub(crate) fn open_storage(app: &mut App, id: &str) {
    let json = app.s.extensions.items.iter().find(|x| x.id == id).and_then(|it| serde_json::to_string_pretty(it).ok()).unwrap_or_else(|| "{}".into());
    d().export_text = json;
    app.custom_dialog("Extension storage", 440.0, storage_dialog);
}

fn storage_dialog(app: &mut App, ui: &mut Ui) {
    let mut page = dialog_page(app, ui, "ext-storage");
    let p = page.p;
    let json = d().export_text.clone();
    // `pre.ext-storage`: 12 px top margin (collapsing with the title's 10),
    // padding 12, Consolas 12 / 17.4, radius 8.
    page.y += 2.0;
    // One galley per line: egui rounds row heights, the web keeps 17.4.
    let lines: Vec<_> = json.lines().map(|l| txt(l, 12.0, W::Mono, p.text).lh(17.4).galley(page.ui.ctx())).collect();
    let r = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, lines.len() as f32 * 17.4 + 26.0));
    frame(page.ui, r, 8.0, p.bg, p.line2);
    for (i, g) in lines.into_iter().enumerate() {
        page.ui.painter().galley(r.min + vec2(13.0, 13.0 + (i as f32 * 17.4).round()), g, p.text);
    }
    page.y = r.bottom();
    let act = page.actions(&[("Close", Kind::Secondary)]);
    page.finish();
    if act.is_some() {
        app.close_modal();
    }
}

/// `add-extension`: choose import / userscript / userstyle.
fn open_add_extension(app: &mut App) {
    {
        let mut g = d();
        g.ext_mode = 0;
        g.ext_name.clear();
        g.ext_url.clear();
        g.ext_code.clear();
        g.ext_file_text = None;
    }
    app.custom_dialog("Add extension", 500.0, add_extension_dialog);
}

/// A Chromium `accent-color` radio, 18 px: accent ring, dark gap and dot
/// when checked; a filled disc with a grey rim otherwise.
fn browser_radio(ui: &Ui, p: &Palette, c: Pos2, on: bool) {
    let pt = ui.painter();
    if on {
        pt.circle_filled(c, 9.0, p.accent);
        pt.circle_filled(c, 8.0, Color32::from_rgb(59, 59, 59));
        pt.circle_filled(c, 6.0, p.accent);
    } else if p.dark {
        pt.circle_filled(c, 9.0, Color32::from_rgb(132, 132, 132));
        pt.circle_filled(c, 8.0, Color32::from_rgb(59, 59, 59));
    } else {
        pt.circle_filled(c, 9.0, Color32::from_rgb(120, 120, 120));
        pt.circle_filled(c, 8.0, Color32::WHITE);
    }
}

fn add_extension_dialog(app: &mut App, ui: &mut Ui) {
    let mut page = dialog_page(app, ui, "ext-chooser");
    let p = page.p;
    let mode = d().ext_mode;
    // `.ext-choice`: 18 px browser radios (`accent-color`), rows 21 px tall
    // and 14 apart, after an 8 px top margin collapsed into the title's 10.
    for (i, label) in ["Import from file or URL", "Create userscript", "Create userstyle"].iter().enumerate() {
        let r = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, 21.0));
        let resp = hit(page.ui, r, Id::new(("ext-mode", i)));
        browser_radio(page.ui, &p, pos2(r.left() + 14.0, r.top() + 12.0), mode as usize == i);
        text_at(page.ui, pos2(r.left() + 38.0, r.top()), txt(label, 14.0, W::Regular, p.text).lh(20.3));
        if resp.clicked() {
            d().ext_mode = i as u8;
        }
        page.y += 35.0;
    }
    // Last row's bottom, then `.ext-choice`'s 6 px margin (actions add 20 = 14 + 6).
    page.y -= 14.0;
    let act = page.actions(&[("Next", Kind::Primary)]);
    page.finish();
    if act.is_some() {
        d().focus = true;
        match mode {
            0 => app.custom_dialog("Import extension", 440.0, import_extension_dialog),
            1 => app.custom_dialog("Create userscript", 440.0, create_extension_dialog),
            _ => app.custom_dialog("Create userstyle", 440.0, create_extension_dialog),
        }
    }
}

fn import_extension_dialog(app: &mut App, ui: &mut Ui) {
    let mut page = dialog_page(app, ui, "ext-import");
    let p = page.p;
    para(&mut page, "Paste a userscript/userstyle URL, choose a file, or paste its text.");
    let (mut name, mut url) = {
        let g = d();
        (g.ext_name.clone(), g.ext_url.clone())
    };
    // Two `.modal input.url-input` (8 px top margins), then `.nf-row` 10
    // below holding an `.outline-btn` (200 wide, 40 px top margin).
    let nid = page.next_id("ext-name");
    take_focus(page.ui, nid);
    page.y += 8.0;
    modal_input(page.ui, &p, Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, 40.0)), &mut name, "Extension name", nid);
    page.y += 40.0 + 8.0;
    let uid = page.next_id("ext-url");
    modal_input(page.ui, &p, Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, 40.0)), &mut url, "https://example.com/script.user.js", uid);
    page.y += 40.0 + 10.0 + 40.0;
    {
        let mut g = d();
        g.ext_name = name.clone();
        g.ext_url = url.clone();
    }
    let bw = crate::widgets::button_width_for(page.ui, "Browse file", None, 13.5, Kind::Secondary).max(200.0);
    let bid = page.next_id("browse");
    if button_at(page.ui, &p, Rect::from_min_size(pos2(page.x, page.y), vec2(bw, 36.0)), "Browse file", None, Kind::Secondary, true, bid).clicked() && !app.shot_mode() {
        app.backend.call(
            || {
                let path = pick_file(&[("Userscripts and styles", "*.js;*.css;*.txt"), ("All files", "*.*")])?;
                let text = std::fs::read(&path).ok().map(|b| String::from_utf8_lossy(&b).into_owned())?;
                let file = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                Some((file, text))
            },
            |_, r| {
                let Some((file, text)) = r else { return };
                let mut g = d();
                g.ext_file_text = Some(text);
                if g.ext_name.is_empty() {
                    let lower = file.to_lowercase();
                    let stem = [".js", ".css", ".txt"].iter().find(|e| lower.ends_with(*e)).map(|e| &file[..file.len() - e.len()]).unwrap_or(&file);
                    g.ext_name = stem.to_string();
                }
                g.ext_url = file;
            },
        );
    }
    page.y += 36.0;
    let act = page.actions(&[("Cancel", Kind::Secondary), ("Import", Kind::Primary)]);
    page.finish();
    match act {
        Some(0) => app.close_modal(),
        Some(1) => {
            // `save-extension`: nothing happens without a name.
            let n = name.trim().to_string();
            if !n.is_empty() {
                let code = d().ext_file_text.take();
                let item = ExtItem {
                    id: format!("ext-{}", now_ms()),
                    name: n,
                    kind: "Userscript".into(),
                    version: "1.0.0".into(),
                    updated: super::format_now(),
                    on: true,
                    code,
                    url: Some(url.trim().to_string()),
                    ..Default::default()
                };
                app.s.extensions.items.push(item);
                app.persist();
                app.close_modal();
                push_userscripts(app);
            }
        }
        _ => {}
    }
}

/// `.modal input.url-input`: 40 tall, bg, line-2 border, radius 6, 12 px
/// padding, 14 px text, the browser's default placeholder grey.
fn modal_input(ui: &mut Ui, p: &Palette, rect: Rect, value: &mut String, hint: &str, id: Id) -> egui::Response {
    frame(ui, rect, 6.0, p.bg, p.line2);
    let fid = font(14.0, W::Regular);
    let inner = Rect::from_min_max(pos2(rect.left() + 13.0, rect.center().y - 10.0), pos2(rect.right() - 13.0, rect.center().y + 10.0));
    let edit = egui::TextEdit::singleline(value)
        .id(id)
        .frame(false)
        .font(fid.clone())
        .text_color(p.text)
        .hint_text(egui::RichText::new(hint).color(crate::theme::PLACEHOLDER).font(fid))
        .margin(egui::Margin::ZERO)
        .desired_width(inner.width());
    ui.put(inner, edit)
}

fn create_extension_dialog(app: &mut App, ui: &mut Ui) {
    let style = d().ext_mode == 2;
    let mut page = dialog_page(app, ui, "ext-code");
    let p = page.p;
    let (mut name, mut code) = {
        let g = d();
        (g.ext_name.clone(), g.ext_code.clone())
    };
    // `.modal input.url-input` (8 px top margin), then `#extension-code`
    // 300 tall after a 10 px margin; the inline-block textarea adds 6 below.
    let nid = page.next_id("ext-name");
    take_focus(page.ui, nid);
    page.y += 8.0;
    modal_input(page.ui, &p, Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, 40.0)), &mut name, "Extension name", nid);
    page.y += 40.0 + 10.0;
    let cid = page.next_id("ext-code");
    let placeholder = if style { "/* ==UserStyle== ... ==/UserStyle== */" } else { "// ==UserScript== ... ==/UserScript==" };
    text_area(page.ui, &p, Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, 300.0)), &mut code, placeholder, cid);
    page.y += 300.0 + 5.3; // an inline-block textarea sits on a text baseline
    {
        let mut g = d();
        g.ext_name = name.clone();
        g.ext_code = code.clone();
    }
    let act = page.actions(&[("Cancel", Kind::Secondary), ("Create", Kind::Primary)]);
    page.finish();
    match act {
        Some(0) => app.close_modal(),
        Some(1) => {
            let n = name.trim().to_string();
            if n.is_empty() {
                app.notify("Enter a name first");
                return;
            }
            app.s.extensions.items.push(ExtItem {
                id: format!("ext-{}", now_ms()),
                name: n,
                kind: if style { "Userstyle".into() } else { "Userscript".into() },
                version: "1.0.0".into(),
                updated: super::format_now(),
                on: true,
                code: Some(code),
                ..Default::default()
            });
            app.persist();
            app.close_modal();
            push_userscripts(app);
            app.notify("Extension created");
        }
        _ => {}
    }
}

fn now_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

// ---------------------------------------------------------------------------
// CleanNet Shield assistant (`openAssistantModal()`)

/// `openAssistantModal()` (the Shield card's chevron / open-feature assistant).
pub fn open_assistant(app: &mut App) {
    d().assist_other = false;
    app.custom_dialog_styled("CleanNet Shield", 520.0, crate::app::DialogStyle::ASSISTANT, assistant_dialog);
}

/// `appIcon()`: a coloured disc with a white glyph.
fn app_icon(ui: &Ui, rect: Rect, color: &str, glyph: &str) {
    let inner = match glyph {
        "wave" => r##"<path d="M5 13.4c1-4.2 4.1-6.4 7.2-6.4 3.4 0 5.9 2.1 6.4 4.6-2-1.3-4-1.9-5.9-1.9-3.1 0-5.2 1.1-5.2 2.5 0 1.2 1.5 2 3.7 2 2.6 0 4.8-1.1 6.4-2.6-.2 3.9-3 6.5-6.6 6.5C7.2 18.1 5.3 16.1 5 13.4z" fill="#fff" opacity=".92"/>"##,
        "orbit" => r##"<circle cx="12" cy="12" r="5.6" fill="none" stroke="#fff" stroke-width="1.5"/><path d="M5.5 15.8c3.8 2 9.4.6 12.8-3" fill="none" stroke="#fff" stroke-width="1.4" opacity=".8"/>"##,
        _ => r##"<circle cx="12" cy="12" r="7.2" fill="none" stroke="#fff" stroke-width="1.3" opacity=".9"/><path d="M4.9 12h14.2M12 4.8c2 2 3 4.4 3 7.2s-1 5.2-3 7.2c-2-2-3-4.4-3-7.2s1-5.2 3-7.2z" fill="none" stroke="#fff" stroke-width="1.2" opacity=".8"/>"##,
    };
    let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" fill="{color}"/>{inner}</svg>"##);
    egui::Image::from_bytes(format!("bytes://cn/prot-app-{glyph}.svg"), svg.into_bytes()).fit_to_exact_size(rect.size()).paint_at(ui, rect);
}

fn browser_row(page: &mut Page, color: &str, glyph: &str, name: &str, sub: &str) -> Rect {
    let p = page.p;
    let row = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, 57.4));
    app_icon(page.ui, Rect::from_center_size(pos2(row.left() + 14.0, row.center().y), vec2(28.0, 28.0)), color, glyph);
    let tx = row.left() + 28.0 + 14.0;
    text_at(page.ui, pos2(tx, row.top() + 10.0), txt(name, 14.0, W::Semibold, p.text).lh(19.0));
    text_at(page.ui, pos2(tx, row.top() + 30.4), txt(sub, 12.5, W::Regular, p.text2).lh(17.6));
    page.y += 57.4;
    row
}

fn assistant_dialog(app: &mut App, ui: &mut Ui) {
    let mut page = dialog_page(app, ui, "assistant");
    let p = page.p;
    let desc = [
        Seg::T("CleanNet Shield is the companion browser extension. It blocks ads and trackers, removes YouTube video ad placements, skips SponsorBlock segments and cancels executable downloads over HTTPS. "),
        Seg::L("How it works"),
    ];
    let (h, c) = rich(page.ui, &p, pos2(page.x, page.y), page.w.min(440.0), 14.0, 20.0, p.text, &desc, Id::new("assist-desc"));
    if c.is_some() {
        app.notify("Chrome and Edge require a one-time Load unpacked step. CleanNet keeps the extension in a stable folder, so app updates do not need reinstalling.");
    }
    page.y += h + 8.0;
    let row = browser_row(&mut page, "#2f7de1", "globe", "Google Chrome", "Manifest V3 · Load unpacked");
    let st = txt("Ready", 14.0, W::Regular, p.text2);
    let sw = text_size(page.ui, &st).x;
    text_mid(page.ui, row.right() - sw, row.center().y, st);
    // `.assistant-install`: 128x40, accent.
    page.y += 8.0;
    let ir = Rect::from_min_size(pos2(page.x, page.y), vec2(128.0, 40.0));
    let iid = Id::new("assist-install");
    let resp = hit(page.ui, ir, iid);
    let ih = anim::hover(page.ui.ctx(), iid, resp.hovered(), 0.15);
    fill(page.ui, ir, 20.0, mix(mix(p.accent, Color32::WHITE, 0.82), p.accent, ih));
    crate::widgets::label_center(page.ui, ir, txt("Install", 14.0, W::Bold, p.accent_contrast));
    let mut install = None;
    if resp.clicked() {
        install = Some("chrome");
    }
    page.y += 40.0 + 18.0;
    // `.assistant-other`: toggles the other browsers.
    let open = d().assist_other;
    let orow = Rect::from_min_size(pos2(page.x, page.y + 4.0), vec2(page.w, 22.5));
    let oresp = hit(page.ui, orow, Id::new("assist-other"));
    let caret_c = pos2(orow.left() + 5.0, orow.center().y + 2.0);
    crate::icons::paint(page.ui, "caret", Rect::from_center_size(caret_c, vec2(9.0, 6.0)), p.text2);
    text_mid(page.ui, orow.left() + 10.0 + 12.0, orow.center().y, txt("Other browsers", 14.0, W::Semibold, p.text));
    if oresp.clicked() {
        d().assist_other = !open;
    }
    page.y = orow.bottom();
    if open {
        page.y += 4.0;
        for (i, (color, glyph, name, sub, browser)) in [
            ("#e0682a", "orbit", "Mozilla Firefox", "Manifest V2 · Load Temporary Add-on", "firefox"),
            ("#0f9bd7", "wave", "Microsoft Edge", "Manifest V3 · Load unpacked", "chrome"),
        ]
        .iter()
        .enumerate()
        {
            let row = browser_row(&mut page, color, glyph, name, sub);
            let bw = button_width(page.ui, "Install", None, 13.5);
            let br = Rect::from_min_size(pos2(row.right() - bw, row.center().y - 18.0), vec2(bw, 36.0));
            if button_at(page.ui, &p, br, "Install", None, Kind::Secondary, true, Id::new(("assist-other-install", i))).clicked() {
                install = Some(browser);
            }
        }
    }
    page.finish();
    if let Some(browser) = install {
        assistant_install(app, browser);
    }
}

/// `assistant-install`.
fn assistant_install(app: &mut App, browser: &str) {
    if app.shot_mode() {
        app.notify("Install opens the extension folder in the desktop app.");
        return;
    }
    let browser = if browser == "firefox" { "firefox" } else { "chrome" }.to_string();
    d().install_browser = browser.clone();
    let b = browser.clone();
    app.backend.call(
        move || cleannet::system::install_extension(b, true),
        move |app, r| match r {
            Ok(folder) => {
                d().install_path = folder;
                let title = if browser == "firefox" { "Install in Firefox" } else { "Install in Chrome / Edge" };
                app.custom_dialog_plain(title, 440.0, install_steps_dialog);
                app.notify("Extension folder opened");
            }
            Err(e) => app.notify(e),
        },
    );
}

/// Screenshot mode: the install steps as `assistant-install` shows them.
pub(crate) fn open_install_steps(app: &mut App, browser: &str) {
    {
        let mut g = d();
        g.install_path.clear();
        g.install_browser = browser.to_string();
    }
    let title = if browser == "firefox" { "Install in Firefox" } else { "Install in Chrome / Edge" };
    app.custom_dialog_plain(title, 440.0, install_steps_dialog);
}

/// Screenshot mode: `Import extension`, as Next shows it.
pub(crate) fn open_import_extension(app: &mut App) {
    d().ext_mode = 0;
    app.custom_dialog("Import extension", 440.0, import_extension_dialog);
}

fn install_steps_dialog(app: &mut App, ui: &mut Ui) {
    let mut page = dialog_page(app, ui, "install-steps");
    let p = page.p;
    let (path, browser) = {
        let g = d();
        (g.install_path.clone(), g.install_browser.clone())
    };
    let shown = if path.is_empty() { "extension folder".to_string() } else { path.clone() };
    para(&mut page, "CleanNet copied the extension to a permanent folder and opened it in Explorer with the browser's extensions page.");
    let manifest = format!("{shown}\\manifest.json");
    let steps: Vec<Vec<Seg>> = if browser == "firefox" {
        vec![
            vec![Seg::T("In "), Seg::B("about:debugging#/runtime/this-firefox"), Seg::T(", choose "), Seg::B("Load Temporary Add-on"), Seg::T(".")],
            vec![Seg::T("Select "), Seg::C(&manifest), Seg::T(".")],
        ]
    } else {
        vec![
            vec![Seg::T("In the extensions page that just opened, turn on "), Seg::B("Developer mode"), Seg::T(".")],
            vec![Seg::T("Choose "), Seg::B("Load unpacked"), Seg::T(".")],
            vec![Seg::T("Select "), Seg::C(&shown), Seg::T(".")],
        ]
    };
    for (i, segs) in steps.iter().enumerate() {
        // An outside `<ol>` marker: "1. " ends where the item's text starts.
        let num = format!("{}. ", i + 1);
        let marker = txt(&num, 13.5, W::Regular, p.text).lh(21.6);
        let mw = text_size(page.ui, &marker).x;
        // Measured: the browser sets these 21.6 px lines 1 px lower.
        text_at(page.ui, pos2(page.x + 18.0 - mw, page.y + 1.0), marker);
        let (h, _) = rich(page.ui, &p, pos2(page.x + 18.0, page.y + 1.0), page.w - 18.0, 13.5, 21.6, p.text, segs, Id::new(("step", i)));
        page.y += h + 6.0;
    }
    let note = if browser == "firefox" {
        "Firefox keeps temporary add-ons only until it restarts. After a restart, load the same manifest again."
    } else {
        "Chrome and Edge require this one-time manual step for extensions outside their stores. The folder stays the same when CleanNet updates, so you will not have to load it again."
    };
    // `p.page-note` follows the last item's 6 px margin.
    let s = text_at(page.ui, pos2(page.x, page.y), txt(note, 14.0, W::Regular, p.text2).wrap(page.w).lh(20.0));
    page.y += s.y;
    let act = page.actions(&[("Copy folder path", Kind::Secondary), ("Open folder again", Kind::Secondary), ("Done", Kind::Primary)]);
    let ctx = page.ui.ctx().clone();
    page.finish();
    match act {
        Some(0) => {
            if path.is_empty() {
                app.notify("Open the extension folder first");
            } else {
                ctx.copy_text(path);
                app.notify("Extension folder path copied");
            }
        }
        Some(1) => {
            let b = if browser.is_empty() { "chrome".to_string() } else { browser };
            app.backend.call(move || cleannet::system::install_extension(b, true), |app, r| match r {
                Ok(_) => app.notify("Extension folder opened"),
                Err(e) => app.notify(e),
            });
        }
        Some(_) => app.close_modal(),
        None => {}
    }
}

// ---------------------------------------------------------------------------
// Windows helpers: the open-file dialog (the web UI's `<input type=file>`)
// and reading the clipboard (the editor's Paste button).

fn pick_file(filters: &[(&str, &str)]) -> Option<std::path::PathBuf> {
    crate::filedlg::open("Open", filters)
}

#[cfg(windows)]
fn clipboard_text() -> Option<String> {
    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(owner: isize) -> i32;
        fn CloseClipboard() -> i32;
        fn GetClipboardData(format: u32) -> isize;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalLock(mem: isize) -> *const u16;
        fn GlobalUnlock(mem: isize) -> i32;
    }
    // SAFETY: standard clipboard protocol; CF_UNICODETEXT (13) is a
    // NUL-terminated UTF-16 string while the handle is locked.
    unsafe {
        if OpenClipboard(0) == 0 {
            return None;
        }
        let mut out = None;
        let h = GetClipboardData(13);
        if h != 0 {
            let ptr = GlobalLock(h);
            if !ptr.is_null() {
                let mut n = 0;
                while *ptr.add(n) != 0 {
                    n += 1;
                }
                out = Some(String::from_utf16_lossy(std::slice::from_raw_parts(ptr, n)));
                GlobalUnlock(h);
            }
        }
        CloseClipboard();
        out
    }
}

#[cfg(not(windows))]
fn clipboard_text() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_websites_like_the_web_ui() {
        assert_eq!(normalize_website(" https://WWW.Example.com/path?q=1 "), "example.com");
        assert_eq!(normalize_website("ads.example.com:8080"), "ads.example.com");
        assert_eq!(normalize_website("user@host.example/x"), "host.example");
        assert_eq!(normalize_website(""), "");
    }

    #[test]
    fn parses_iso_dates() {
        assert_eq!(parse_iso("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_iso("2026-12-07T18:09:39Z"), Some(1_796_666_979));
        assert_eq!(parse_iso("2026-12-07T23:39:39+05:30"), Some(1_796_666_979));
        assert_eq!(parse_iso("nope"), None);
    }
}


/// Running/missing userscript counts after any configure (for the hint).
pub fn set_userscript_status(running: usize, missing: usize) {
    d().us_status = Some((running, missing));
}
