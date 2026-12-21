//! The window shell: pine rail (232 px, collapsing to a 68 px icon rail),
//! custom title bar, command bar, the scrolling screen, and the overlay
//! layer (search results, menus, dialogs, toasts, rail tooltips).

use crate::anim::{self, ease, ease_out, progress, tween};
use crate::app::{App, ModalAct, ModalBody};
use crate::icons;
use crate::theme::{alpha, fade, fmt, mix, txt, W};
#[allow(unused_imports)]
use crate::widgets::Kind as _Kind;
use crate::widgets::{
    button_at, button_width, cr, dashed_circle, fill, frame, hit, icon, label_center, pop_shadow, text_clip, text_mid,
    text_size, Kind, Page,
};
use crate::screens;
use eframe::egui::{self, pos2, vec2, Color32, Id, Order, Pos2, Rect, Sense, Shape, Stroke, Ui};

const TITLEBAR_H: f32 = 32.0;
const APPBAR_H: f32 = 60.0;

const NAV: [(&str, &str, &str); 5] = [
    ("home", "Home", "home"),
    ("protection", "Protection", "shield"),
    ("privacy", "Privacy", "lock"),
    ("tools", "Tools", "grid"),
    ("settings", "Settings", "sliders"),
];

fn active_nav(screen: &str) -> &'static str {
    if screen == "home" {
        "home"
    } else if screen == "protection/tracking" || screen == "protection/tracking/custom" || screen == "privacy" {
        "privacy"
    } else if screen == "protection" || screen.starts_with("protection/") {
        "protection"
    } else if matches!(screen, "statistics" | "apps" | "stats-app" | "filter-editor" | "updates" | "tools") {
        "tools"
    } else {
        "settings"
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Rail collapse progress (0 expanded, 1 collapsed): width .28s ease-out.
fn rail_t(app: &App, ctx: &egui::Context) -> f32 {
    tween(ctx, Id::new("rail-collapse"), if app.s.sidebar_hidden { 1.0 } else { 0.0 }, 0.28, ease_out)
}

pub fn rail_width(t: f32) -> f32 {
    lerp(232.0, 68.0, t)
}

pub fn draw(app: &mut App, ui: &mut Ui) {
    let full = ui.max_rect();
    let ctx = ui.ctx().clone();
    let fe = App::is_fe(&app.screen);
    let t = rail_t(app, &ctx);
    let rail_w = if fe { 0.0 } else { rail_width(t) };
    let p = app.p;

    // Screen (drawn first so the chrome stays on top).
    let top = if fe { TITLEBAR_H } else { TITLEBAR_H + APPBAR_H };
    let screen_rect = Rect::from_min_max(pos2(full.left() + rail_w, full.top() + top), full.max);
    draw_screen(app, ui, screen_rect);

    if !fe {
        draw_rail(app, ui, Rect::from_min_size(full.min, vec2(rail_w, full.height())), t);
    }
    draw_titlebar(app, ui, Rect::from_min_max(pos2(full.left() + rail_w, full.top()), pos2(full.right(), full.top() + TITLEBAR_H)), fe);
    if !fe {
        draw_appbar(app, ui, Rect::from_min_max(pos2(full.left() + rail_w, full.top() + TITLEBAR_H), pos2(full.right(), full.top() + TITLEBAR_H + APPBAR_H)));
    }
    let _ = p;
}

fn draw_screen(app: &mut App, ui: &mut Ui, rect: Rect) {
    let p = app.p;
    let fe = App::is_fe(&app.screen);
    ui.painter().rect_filled(rect, 0.0, if fe { p.bg_fe } else { p.bg });
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
    child.set_clip_rect(rect);
    // Page entrance: fade + 8 px rise over .32 s, only when the screen changed.
    let e = if app.shot_mode() { 1.0 } else { ease_out(progress(ui.ctx(), app.screen_start, 0.32)) };
    let rise = if anim::reduced_motion() { 0.0 } else { 8.0 * (1.0 - e) };
    egui::ScrollArea::vertical()
        .id_salt(("screen", app.screen.clone()))
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            ui.multiply_opacity(if anim::reduced_motion() { e.max(0.0) } else { e });
            let origin = ui.max_rect().min;
            let avail = rect.width() - 72.0 - 10.0;
            let max_w = if app.screen == "home" { 960.0 } else { 880.0 };
            let w = avail.min(max_w).max(300.0);
            let x = origin.x + 36.0;
            let y = origin.y + 18.0 + rise;
            let id = Id::new(("page", app.screen.clone()));
            let mut page = Page::new(ui, p, x, w, y, id);
            screens::render(app, &mut page);
            let used = page.y - origin.y + 48.0 - rise;
            // Measure from the origin, not the layout cursor: a page that
            // `put` a text input has already moved the cursor, and
            // `allocate_space` would add its height below that input.
            // `.page.home-page { height: 100% }`: home is pinned to the
            // viewport and its cards may overflow into the bottom padding
            // without making the screen scroll.
            let used = if app.screen == "home" { used.min(rect.height()) } else { used };
            ui.advance_cursor_after_rect(Rect::from_min_size(origin, vec2(rect.width() - 10.0, used.max(10.0))));
        });
}

fn draw_rail(app: &mut App, ui: &mut Ui, rect: Rect, t: f32) {
    let p = app.p;
    let ctx = ui.ctx().clone();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, p.rail);
    painter.rect_filled(Rect::from_min_max(pos2(rect.right() - 1.0, rect.top()), rect.max), 0.0, p.rail_line);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    ui.set_clip_rect(rect);
    let ui = &mut ui;
    let pad = lerp(12.0, 10.0, t);
    let inner_w = rect.width() - pad * 2.0 - 1.0;
    let x0 = rect.left() + pad;
    let label_a = (1.0 - t * 1.6).clamp(0.0, 1.0);

    // Logo: shield 22x26, then "CleanNet" (17px, 650, -0.01em).
    let logo_cx = lerp(rect.left() + pad + 8.0 + 11.0, rect.left() + pad + 24.0, t);
    let logo_c = pos2(logo_cx, rect.top() + 14.0 + 22.0);
    let logo_rect = Rect::from_center_size(logo_c, vec2(22.0, 26.0));
    let logo_hit = hit(ui, Rect::from_min_max(pos2(x0, rect.top() + 14.0), pos2(x0 + lerp(121.0, 48.0, t), rect.top() + 58.0)), Id::new("rail-logo"));
    icons::paint(ui, "logo", logo_rect, p.accent_text);
    icons::paint(ui, "logo-check", logo_rect, mix(p.accent_contrast, hex_06251a(), 0.0));
    if label_a > 0.0 {
        let tt = txt("CleanNet", 17.0, W::Heading, fade(p.text, label_a)).spacing(-0.17);
        text_mid(ui, logo_rect.right() + 10.0, logo_c.y, tt);
    }
    if logo_hit.clicked() {
        app.go("home");
    }

    // Collapse toggle: right of the logo, moving under it when collapsed.
    let tog_min = pos2(lerp(rect.left() + 187.0, x0 + (inner_w - 32.0) / 2.0, t), lerp(rect.top() + 20.0, rect.top() + 66.0, t));
    let tog = Rect::from_min_size(tog_min, vec2(32.0, 32.0));
    let tid = Id::new("rail-toggle");
    let tr = hit(ui, tog, tid);
    let th = anim::hover(&ctx, tid, tr.hovered(), 0.15);
    fill(ui, tog, 8.0, fade(alpha(p.text, 0.07), th));
    let tcol = mix(p.text, p.text3, th);
    let ir = Rect::from_center_size(tog.center(), vec2(19.0, 19.0));
    icons::paint(ui, "rail-panel", ir, tcol);
    {
        // The arrow (m15.6 10-2 2 2 2) turns 180 degrees around (14.6, 12).
        let k = 19.0 / 24.0;
        let pivot = ir.min + vec2(14.6, 12.0) * k;
        let ang = std::f32::consts::PI * t;
        let rot = |x: f32, y: f32| {
            let v = (ir.min + vec2(x, y) * k) - pivot;
            pivot + vec2(v.x * ang.cos() - v.y * ang.sin(), v.x * ang.sin() + v.y * ang.cos())
        };
        let pts = vec![rot(15.6, 10.0), rot(13.6, 12.0), rot(15.6, 14.0)];
        ui.painter().add(Shape::line(pts, Stroke::new(1.75 * k, tcol)));
    }
    if tr.clicked() {
        app.s.sidebar_hidden = !app.s.sidebar_hidden;
        app.persist();
    }
    if t > 0.5 && tr.hovered() {
        tooltip(app, ui, tog, if app.s.sidebar_hidden { "Expand menu (Ctrl+B)" } else { "Collapse menu (Ctrl+B)" });
    }

    // Nav with the sliding highlight.
    let nav_top = rect.top() + lerp(72.0, 112.0, t);
    let active = active_nav(&app.screen);
    let idx = NAV.iter().position(|n| n.0 == active).unwrap_or(0) as f32;
    let ind_y = tween(&ctx, Id::new("nav-ind"), idx * 42.0, if app.shot_mode() { 0.0 } else { 0.34 }, ease_out);
    let ind = Rect::from_min_size(pos2(x0, nav_top + ind_y), vec2(inner_w, 40.0));
    fill(ui, ind, 8.0, p.accent_soft);
    for (i, (id, label, icon_name)) in NAV.iter().enumerate() {
        let r = Rect::from_min_size(pos2(x0, nav_top + i as f32 * 42.0), vec2(inner_w, 40.0));
        let nid = Id::new(("nav", *id));
        let resp = hit(ui, r, nid);
        let is_active = *id == active;
        let hov = anim::hover(&ctx, nid, resp.hovered() && !is_active, 0.15);
        if hov > 0.0 {
            fill(ui, r, 8.0, fade(alpha(p.text, 0.06), hov));
        }
        let fg = if is_active { p.text } else { mix(p.text, p.text2, hov) };
        let icol = if is_active { p.accent_text } else { fade(fg, 0.9 + 0.1 * hov) };
        let isz = lerp(19.0, 20.0, t);
        let ix = lerp(r.left() + 12.0 + 9.5, r.left() + 14.0 + 10.0, t);
        let pressed = resp.is_pointer_button_down_on();
        let hov_icon = anim::hover(&ctx, nid.with("i"), resp.hovered(), 0.25);
        let scale = if pressed { 0.94 } else { 1.0 + 0.06 * hov_icon };
        icon(ui, icon_name, pos2(ix + hov_icon, r.center().y), isz * scale, icol);
        if label_a > 0.0 {
            let w = if is_active { W::Semibold } else { W::Medium };
            text_mid(ui, r.left() + 12.0 + 19.0 + 12.0, r.center().y, txt(label, 14.0, w, fade(fg, label_a)));
        }
        if resp.clicked() {
            let target = if *id == "privacy" { "protection/tracking" } else { *id };
            app.go(target);
        }
        if t > 0.5 && resp.hovered() {
            tooltip(app, ui, r, label);
        }
    }

    // Live protection card at the foot of the rail.
    let card = Rect::from_min_size(pos2(x0, rect.bottom() - 14.0 - 56.0), vec2(inner_w, 56.0));
    let cid = Id::new("rs-card");
    let cr_ = hit(ui, card, cid);
    let ch = anim::hover(&ctx, cid, cr_.hovered(), 0.15);
    frame(ui, card, 12.0, alpha(p.text, 0.03 + 0.03 * ch), p.rail_line);
    let on = app.s.protection;
    let dot = pos2(lerp(card.left() + 1.0 + 12.0 + 5.0, card.left() + 1.0 + 18.0 + 5.0, t), card.center().y);
    if on {
        ui.painter().circle_filled(dot, 5.0, p.accent);
        if !anim::reduced_motion() && !app.shot_mode() {
            // rs-ping: scale .6 -> 1.5 and fade out over 70% of 2.4 s.
            let time = ctx.input(|i| i.time) as f32;
            let ph = (time % 2.4) / 2.4;
            let k = ease_out((ph / 0.7).min(1.0));
            let scale = 0.6 + 0.9 * k;
            let a = if ph < 0.7 { 0.7 * (1.0 - k) } else { 0.0 };
            ui.painter().circle_stroke(dot, 9.0 * scale - 1.0, Stroke::new(2.0_f32, fade(p.accent, a)));
            anim::frame_after(&ctx, 1.0 / 30.0);
        }
    } else {
        dashed_circle(ui, dot, 4.25, p.warn, 1.5);
    }
    if label_a > 0.0 {
        let (blocked, _) = app.totals();
        let tx = card.left() + 1.0 + 12.0 + 10.0 + 12.0;
        let title = if on { "Protected" } else { "Protection off" };
        text_mid(ui, tx, card.top() + 1.0 + 10.0 + 10.5, txt(title, 13.0, W::Semibold, fade(p.text, label_a)));
        let sub = if on { format!("{} blocked", fmt(blocked)) } else { "Not filtering".to_string() };
        let now = ctx.input(|i| i.time);
        let changed = app.tick("rail-blocked", &sub, now);
        let k = if app.shot_mode() { 1.0 } else { ease_out(progress(&ctx, changed, 0.5)) };
        let col = mix(p.text3, p.accent_text, k);
        text_clip(ui, tx, card.top() + 1.0 + 10.0 + 17.0 + 9.5 - 2.0 * (1.0 - k), card.right() - tx - 8.0, txt(&sub, 12.0, W::Regular, fade(col, label_a)));
    }
    if cr_.clicked() {
        app.go("home");
    }
    if t > 0.5 && cr_.hovered() {
        tooltip(app, ui, card, if on { "Protected" } else { "Protection off" });
    }
}

fn hex_06251a() -> Color32 {
    Color32::from_rgb(0x06, 0x25, 0x1a)
}

/// Rail tooltip: shown after .25 s, sliding 4 px in.
fn tooltip(app: &App, ui: &Ui, anchor: Rect, text: &str) {
    let ctx = ui.ctx();
    let p = app.p;
    let since = ctx.input(|i| i.pointer.time_since_last_movement());
    let tid = Id::new(("tip", text));
    let shown = since > 0.25 || ctx.data(|d| d.get_temp::<bool>(tid)).unwrap_or(false);
    if !shown {
        anim::frame_after(ctx, 0.06);
        return;
    }
    ctx.data_mut(|d| d.insert_temp(tid, true));
    let k = tween(ctx, tid.with("a"), 1.0, 0.18, ease_out);
    let tt = txt(text, 12.5, W::Regular, p.text);
    let ts = text_size(ui, &tt);
    let size = vec2(ts.x + 20.0, ts.y + 12.0);
    let min = pos2(anchor.right() + 12.0 - 4.0 * (1.0 - k), anchor.center().y - size.y / 2.0);
    let r = Rect::from_min_size(min, size);
    let layer = egui::LayerId::new(Order::Tooltip, Id::new("rail-tooltip"));
    let painter = ctx.layer_painter(layer);
    for s in p.shadow_pop() {
        painter.add(s.as_shape(r, cr(6.0)));
    }
    painter.rect(r, cr(6.0), fade(p.s3, k), Stroke::new(1.0_f32, fade(p.line2, k)), egui::StrokeKind::Inside);
    let g = tt.galley(ctx);
    painter.galley(r.min + vec2(10.0, 6.0), g, fade(p.text, k));
}

fn draw_titlebar(app: &mut App, ui: &mut Ui, rect: Rect, fe: bool) {
    let p = app.p;
    let ctx = ui.ctx().clone();
    ui.painter().rect_filled(rect, 0.0, if fe { p.bg_fe } else { p.bg });
    if fe {
        let label = if app.screen == "protection/dns/editor" { "DNS filter editor" } else { "Filter Editor" };
        text_mid(ui, rect.left() + 12.0, rect.center().y, txt(label, 14.0, W::Regular, p.text));
    }
    // Caption buttons: 36x30, 2 px apart, 8 px from the right edge.
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let caps = [("cap-min", "min"), (if maximized { "cap-restore" } else { "cap-max" }, "max"), ("cap-close", "close")];
    let mut x = rect.right() - 8.0 - 3.0 * 36.0 - 2.0 * 2.0;
    let mut caption = Rect::NOTHING;
    for (glyph, id) in caps {
        let r = Rect::from_min_size(pos2(x, rect.top() + 1.5), vec2(36.0, 30.0));
        caption = caption.union(r);
        let cid = Id::new(("cap", id));
        let resp = ui.interact(r, cid, Sense::click());
        let h = anim::hover(&ctx, cid, resp.hovered(), 0.12);
        let (bg, fg) = if id == "close" { (fade(p.bad, h), mix(Color32::WHITE, p.text, h)) } else { (fade(p.s2, h), p.text) };
        fill(ui, r, 6.0, bg);
        // 12 px glyphs on whole pixels (the 1 px strokes stay crisp).
        let gmin = pos2((r.center().x - 6.0).round(), (r.center().y - 6.0).ceil());
        icons::paint(ui, glyph, Rect::from_min_size(gmin, vec2(12.0, 12.0)), fg);
        if resp.clicked() {
            match id {
                "min" => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                "max" => ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized)),
                _ => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
        x += 38.0;
    }
    // Drag strip: the title bar and the top 24 px of the window.
    let drag = Rect::from_min_max(pos2(ui.max_rect().left(), rect.top()), pos2(caption.left() - 4.0, rect.bottom()));
    let strip = Rect::from_min_max(pos2(ui.max_rect().left(), rect.top()), pos2(caption.left() - 4.0, rect.top() + 6.0));
    for (r, salt) in [(drag, "drag"), (strip, "strip")] {
        let resp = ui.interact(r, Id::new(("titlebar", salt)), Sense::click_and_drag());
        if resp.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if resp.double_clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
    }
}

fn draw_appbar(app: &mut App, ui: &mut Ui, rect: Rect) {
    let p = app.p;
    let ctx = ui.ctx().clone();
    ui.painter().rect_filled(rect, 0.0, p.bg);
    let right = rect.right() - 28.0;
    let cy = rect.center().y;
    // Right group: status pill, bell chip, settings chip (10 px apart).
    let gear = Rect::from_min_size(pos2(right - 34.0, cy - 17.0), vec2(34.0, 34.0));
    let bell = gear.translate(vec2(-44.0, 0.0));
    let on = app.s.protection;
    let label = if on {
        if app.blocking_error.is_some() { "Attention" } else { "Protected" }
    } else {
        "Paused"
    };
    let lt = txt(label, 13.0, W::Semibold, p.text);
    let lw = text_size(ui, &lt).x;
    let pill_w = 12.0 + 8.0 + 8.0 + lw + 14.0 + 2.0;
    let pill = Rect::from_min_size(pos2(bell.left() - 10.0 - pill_w, cy - 17.0), vec2(pill_w, 34.0));
    let pid = Id::new("status-pill");
    let pr = hit(ui, pill, pid);
    let ph = anim::hover(&ctx, pid, pr.hovered(), 0.15);
    let (bg, border) = if on { (p.accent_soft, p.accent_line) } else { (alpha(p.warn, 0.12), alpha(p.warn, 0.40)) };
    frame(ui, pill, 17.0, bg, border);
    let _ = ph;
    let dot = pos2(pill.left() + 1.0 + 12.0 + 4.0, cy);
    if on {
        ui.painter().circle_filled(dot, 4.0, p.accent);
    } else {
        dashed_circle(ui, dot, 3.25, p.warn, 1.5);
    }
    text_mid(ui, dot.x + 4.0 + 8.0, cy + 2.0, lt);
    if pr.clicked() {
        app.toggle_protection();
    }
    pr.on_hover_text("Turn protection on or off");

    for (r, name, id) in [(bell, "bell-bar", "bell"), (gear, "gear-bar", "gear")] {
        let cid = Id::new(("chip", id));
        let resp = hit(ui, r, cid);
        let h = anim::hover(&ctx, cid, resp.hovered(), 0.15);
        frame(ui, r, 8.0, fade(p.s2, h), p.line2);
        icon(ui, name, r.center(), 17.0, mix(p.text, p.text2, h));
        if id == "bell" {
            let c = pos2(r.left() + 17.0 + 3.5, r.top() + 10.0 + 3.5);
            ui.painter().circle_filled(c, 5.5, p.bg);
            ui.painter().circle_filled(c, 3.5, p.accent);
            if resp.clicked() {
                screens::notifications(app, &ctx);
            }
            resp.on_hover_text("Notifications");
        } else {
            if resp.clicked() {
                app.go("settings");
            }
            resp.on_hover_text("Settings");
        }
    }

    // Search: 38 px, from the left padding to 12 px before the pill.
    let search = Rect::from_min_max(pos2(rect.left() + 28.0, cy - 19.0), pos2(pill.left() - 12.0, cy + 19.0));
    let focused = ctx.memory(|m| m.has_focus(Id::new("global-search")));
    frame(ui, search, 8.0, if focused { p.s2 } else { p.s1 }, if focused { p.accent_line } else { p.line2 });
    icon(ui, "search-bar", pos2(search.left() + 1.0 + 14.0 + 8.5, cy), 17.0, p.text2);
    let kbd_t = txt("Ctrl + K", 11.0, W::Semibold, p.text3);
    let kw = text_size(ui, &kbd_t).x + 14.0;
    let kbd = Rect::from_min_size(pos2(search.right() - 15.0 - kw, cy - 11.5), vec2(kw, 23.0));
    frame(ui, kbd, 5.0, p.s2, p.line2);
    label_center(ui, kbd, kbd_t);
    let input = Rect::from_min_max(pos2(search.left() + 46.0, cy - 9.0), pos2(kbd.left() - 12.0, cy + 11.0));
    let edit = egui::TextEdit::singleline(&mut app.search)
        .id(Id::new("global-search"))
        .frame(false)
        .font(crate::theme::font(13.5, W::Regular))
        .text_color(p.text)
        .hint_text(egui::RichText::new("Search settings, screens and options...").color(p.text3).font(crate::theme::font(13.5, W::Regular)))
        .margin(egui::Margin::ZERO)
        .desired_width(input.width());
    let r = ui.put(input, edit);
    if app.search_focus {
        r.request_focus();
        app.search_focus = false;
    }
    app.busy.insert("search-rect".into(), true);
    ctx.data_mut(|d| d.insert_temp(Id::new("search-rect"), search));
    // A single-line field surrenders focus on Enter, so check lost_focus too.
    if (r.has_focus() || r.lost_focus()) && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
        if let Some((_, screen, _)) = screens::search_matches(&app.search).first() {
            let s = screen.to_string();
            app.search.clear();
            app.go(&s);
        }
    }
    let _ = button_width;
}

// ---- Overlays ----

pub fn overlays(app: &mut App, ctx: &egui::Context) {
    let p = app.p;
    let now = ctx.input(|i| i.time);
    let screen = ctx.screen_rect();

    // Global search results.
    let q = app.search.trim().to_lowercase();
    if !q.is_empty() {
        if let Some(search) = ctx.data(|d| d.get_temp::<Rect>(Id::new("search-rect"))) {
            let matches = screens::search_matches(&q);
            egui::Area::new(Id::new("global-results")).order(Order::Foreground).fixed_pos(pos2(search.left(), search.top() + 46.0)).show(ctx, |ui| {
                let rows = matches.len().max(1) as f32;
                let r = Rect::from_min_size(ui.max_rect().min, vec2(search.width(), 12.0 + rows * 40.0));
                for s in p.shadow_pop() {
                    ui.painter().add(s.as_shape(r, cr(14.0)));
                }
                frame(ui, r, 14.0, p.bg, p.line2);
                if matches.is_empty() {
                    text_mid(ui, r.left() + 18.0, r.top() + 26.0, txt("No settings or screens match.", 13.0, W::Regular, p.text3));
                }
                for (i, (title, target, group)) in matches.iter().enumerate() {
                    let row = Rect::from_min_size(pos2(r.left() + 6.0, r.top() + 6.0 + i as f32 * 40.0), vec2(r.width() - 12.0, 40.0));
                    let id = Id::new(("gr", i));
                    let resp = hit(ui, row, id);
                    let h = anim::hover(ctx, id, resp.hovered(), 0.12);
                    fill(ui, row, 9.0, fade(p.s2, h));
                    text_mid(ui, row.left() + 12.0, row.center().y, txt(title, 13.5, W::Regular, p.text));
                    let gt = txt(group, 11.0, W::Regular, p.accent_text);
                    let gw = text_size(ui, &gt).x + 18.0;
                    let chip = Rect::from_min_size(pos2(row.right() - 12.0 - gw, row.center().y - 10.0), vec2(gw, 20.0));
                    frame(ui, chip, 10.0, p.s1, p.line2);
                    label_center(ui, chip, gt);
                    if resp.clicked() {
                        let s = target.to_string();
                        app.search.clear();
                        app.go(&s);
                    }
                }
                ui.allocate_rect(r, Sense::hover());
            });
        }
    }

    // Context menus.
    if let Some(menu) = &app.menu {
        let k = if app.shot_mode() { 1.0 } else { ease_out(progress(ctx, menu.opened, 0.18)) };
        let n = menu.items.iter().filter(|i| !i.sep).count() as f32;
        let seps = menu.items.iter().filter(|i| i.sep).count() as f32;
        let h = 14.0 + n * 40.0 + seps * 13.0;
        let x = (menu.anchor.right() - menu.width).clamp(8.0, screen.right() - menu.width - 8.0);
        let mut y = menu.anchor.bottom() + 4.0;
        if y + h > screen.bottom() - 8.0 {
            y = (menu.anchor.top() - h - 4.0).max(8.0);
        }
        let mut picked: Option<ModalAct> = None;
        let mut outside = false;
        egui::Area::new(Id::new("menu")).order(Order::Foreground).fixed_pos(pos2(x, y - 4.0 * (1.0 - k))).show(ctx, |ui| {
            ui.multiply_opacity(k);
            let r = Rect::from_min_size(ui.max_rect().min, vec2(menu.width, h));
            pop_shadow(ui, &p, r, 8.0);
            frame(ui, r, 8.0, p.s3, p.line2);
            let mut yy = r.top() + 7.0;
            for (i, it) in menu.items.iter().enumerate() {
                if it.sep {
                    ui.painter().rect_filled(Rect::from_min_size(pos2(r.left(), yy + 6.0), vec2(r.width(), 1.0)), 0.0, p.line_strong);
                    yy += 13.0;
                    continue;
                }
                let row = Rect::from_min_size(pos2(r.left(), yy), vec2(r.width(), 40.0));
                let id = Id::new(("menu-item", i));
                let resp = hit(ui, row, id);
                if resp.hovered() {
                    ui.painter().rect_filled(row, 0.0, p.line_strong);
                }
                let mut tx = row.left() + 17.0;
                if let Some(ic) = it.icon {
                    icon(ui, ic, pos2(tx + 9.0, row.center().y), 18.0, p.text2);
                    tx += 28.0;
                }
                let col = if it.danger { p.bad } else { p.text };
                text_mid(ui, tx, row.center().y, txt(&it.label, 14.0, W::Regular, col));
                if it.checked {
                    icon(ui, "check", pos2(row.right() - 17.0 - 8.0, row.center().y), 16.0, p.accent);
                }
                if resp.clicked() {
                    picked = Some(it.act.clone());
                }
                yy += 40.0;
            }
            let resp = ui.allocate_rect(r, Sense::hover());
            if ctx.input(|i| i.pointer.any_pressed()) && !resp.hovered() && !ctx.is_pointer_over_area() {
                outside = true;
            }
        });
        if let Some(act) = picked {
            app.menu = None;
            run_act(app, ctx, act);
        } else if outside {
            app.menu = None;
        }
    }

    // Dialog with custom content.
    let custom = app.modal.as_ref().and_then(|m| match &m.body {
        ModalBody::Custom { width, draw } => Some((*width, *draw, m.title.clone(), m.close_x, m.opened, m.style)),
        _ => None,
    });
    if let Some((width, draw, title, close_x, opened, st)) = custom {
        let fade_k = if app.shot_mode() { 1.0 } else { ease(progress(ctx, opened, 0.2)) };
        let k = if app.shot_mode() { 1.0 } else { ease_out(progress(ctx, opened, 0.32)) };
        let hid = Id::new(("modal-custom-h", title.clone()));
        let last_h = ctx.data(|d| d.get_temp::<f32>(hid)).unwrap_or(240.0);
        egui::Area::new(Id::new("modal-scrim")).order(Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            ui.allocate_rect(screen, Sense::click());
            ui.painter().rect_filled(screen, 0.0, fade(Color32::from_black_alpha(140), fade_k));
        });
        let mut close = false;
        egui::Area::new(Id::new("modal-custom")).order(Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            ui.multiply_opacity(k);
            let w = width.min(screen.width() - 60.0);
            let h = last_h.min(screen.height() - 40.0);
            let full = Rect::from_center_size(screen.center() + vec2(0.0, 10.0 * (1.0 - k)), vec2(w, h));
            let scale = 0.97 + 0.03 * k;
            let r = Rect::from_center_size(full.center(), full.size() * scale);
            if app.shot_mode() {
                crate::trace(format!("modal-rect {:.1},{:.1},{:.1},{:.1}", r.left(), r.top(), r.width(), r.height()));
            }
            pop_shadow(ui, &p, r, st.radius);
            let bg = if st.dark { p.bg } else { p.s1 };
            if st.border {
                frame(ui, r, st.radius, bg, p.line2);
            } else {
                fill(ui, r, st.radius, bg);
            }
            ui.allocate_rect(r, Sense::click());
            let (tx, ty) = st.title_at.unwrap_or((st.pad_x, st.pad_top));
            // CSS half-leading: the glyph box is centred in the line box.
            let tw = if st.title_size >= 24.0 { W::Bold } else { W::Heading };
            let tg = txt(&title, st.title_size, tw, p.text).spacing(-st.title_size * 0.01).galley(ctx);
            // Measured: +1 px at 18 px titles, -3 px at 24 px (vs the web h3).
            let tyo = ((st.title_lh - tg.size().y) / 2.0).round() + (1.0 - (st.title_size - 18.0) * 2.0 / 3.0).round();
            ui.painter().galley(pos2(r.left() + tx, r.top() + ty + tyo), tg, p.text);
            if close_x {
                let size = if st.close_round { 32.0 } else { 30.0 };
                let xr = Rect::from_min_size(pos2(r.right() - st.close_inset.0 - size, r.top() + st.close_inset.1), vec2(size, size));
                let clicked = if st.close_round { modal_x_round(ui, &p, xr) } else { modal_x(ui, &p, xr) };
                if clicked {
                    close = true;
                }
            }
            // `box-sizing: border-box`: the padding sits inside the 1 px border.
            let b = if st.border { 1.0 } else { 0.0 };
            let ctop = r.top() + b + st.pad_top + st.title_lh + st.gap;
            let content = Rect::from_min_max(pos2(r.left() + b + st.pad_x, ctop), pos2(r.right() - b - st.pad_x, ctop + (screen.height() - 140.0)));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(content).layout(egui::Layout::top_down(egui::Align::Min)));
            child.set_clip_rect(Rect::from_min_max(content.min, pos2(content.max.x, r.bottom() - 4.0)).expand2(vec2(st.pad_x - 1.0, 0.0)));
            draw(app, &mut child);
            let used = (child.min_rect().bottom() - r.top() + st.pad_bottom + b) / scale;
            if (used - last_h).abs() > 0.5 {
                ctx.data_mut(|d| d.insert_temp(hid, used));
                ctx.request_repaint();
            }
        });
        if close {
            app.modal = None;
        }
    }

    // Dialog.
    if app.modal.as_ref().is_some_and(|m| !matches!(m.body, ModalBody::Custom { .. })) {
        let opened = app.modal.as_ref().map(|m| m.opened).unwrap_or(now);
        let fade_k = if app.shot_mode() { 1.0 } else { ease(progress(ctx, opened, 0.2)) };
        let k = if app.shot_mode() { 1.0 } else { ease_out(progress(ctx, opened, 0.32)) };
        let mut act: Option<ModalAct> = None;
        egui::Area::new(Id::new("modal-scrim")).order(Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            let resp = ui.allocate_rect(screen, Sense::click());
            ui.painter().rect_filled(screen, 0.0, fade(Color32::from_black_alpha(140), fade_k));
            let _ = resp;
        });
        egui::Area::new(Id::new("modal")).order(Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            let m = app.modal.as_ref().unwrap();
            ui.multiply_opacity(k);
            let w = 440.0f32.min(screen.width() - 60.0);
            let inner_w = w - 48.0;
            // Measure the body.
            let title = txt(&m.title, 18.0, W::Heading, p.text).spacing(-0.18).wrap(inner_w - if m.close_x { 30.0 } else { 0.0 });
            let tg = title.galley(ctx);
            let mut body_h = 0.0;
            let mut galleys = Vec::new();
            match &m.body {
                ModalBody::Text(paras) => {
                    for para in paras {
                        let g = txt(para, 14.0, W::Regular, p.text2).wrap(inner_w).lh(20.0).galley(ctx);
                        body_h += g.rows.len().max(1) as f32 * 20.0 + 8.0;
                        galleys.push((g, None));
                    }
                    // The last paragraph's margin collapses to 2 px above the actions.
                    body_h -= 6.0;
                }
                ModalBody::Lines(lines) => {
                    for (a, b) in lines {
                        let g = txt(a, 12.5, W::Mono, p.text).galley(ctx);
                        let g2 = txt(b, 12.0, W::Regular, p.text3).galley(ctx);
                        body_h += 30.0;
                        galleys.push((g, Some(g2)));
                    }
                    body_h += 8.0;
                }
                ModalBody::Custom { .. } => {}
            }
            let btn_h = if m.buttons.is_empty() { 0.0 } else { 20.0 + 36.0 };
            let title_lines = tg.rows.len().max(1) as f32;
            let h = 22.0 + 24.0 * title_lines + 10.0 + body_h + btn_h + 18.0;
            let scale = 0.97 + 0.03 * k;
            let full = Rect::from_center_size(screen.center() + vec2(0.0, 10.0 * (1.0 - k)), vec2(w, h));
            let r = Rect::from_center_size(full.center(), full.size() * scale);
            if app.shot_mode() {
                crate::trace(format!("modal-rect {:.1},{:.1},{:.1},{:.1}", r.left(), r.top(), r.width(), r.height()));
            }
            pop_shadow(ui, &p, r, 12.0);
            frame(ui, r, 12.0, p.s1, p.line2);
            ui.allocate_rect(r, Sense::click());
            let x = r.left() + 24.0;
            let mut y = r.top() + 22.0;
            let th = 24.0 * title_lines;
            // Measured against the web `.modal h3` (18/650, 24 px line box).
            let tyo = ((24.0 - tg.size().y / title_lines) / 2.0).round() + 1.0;
            ui.painter().galley(pos2(x, y + tyo), tg, p.text);
            if m.close_x {
                let xr = Rect::from_min_size(pos2(r.right() - 15.0 - 30.0, r.top() + 13.0), vec2(30.0, 30.0));
                if modal_x(ui, &p, xr) {
                    act = Some(ModalAct::Close);
                }
            }
            y += th + 10.0;
            for (g, g2) in galleys {
                let gh = g.size().y;
                if let Some(g2) = g2 {
                    ui.painter().galley(pos2(x, y + 6.0), g, p.text);
                    let w2 = g2.size().x;
                    ui.painter().galley(pos2(r.right() - 24.0 - w2, y + 7.0), g2, p.text3);
                    ui.painter().rect_filled(Rect::from_min_size(pos2(x, y + 29.0), vec2(inner_w, 1.0)), 0.0, p.line);
                    y += 30.0;
                } else {
                    let lines = g.rows.len().max(1) as f32;
                    let _ = gh;
                    ui.painter().galley(pos2(x, y + 1.0), g, p.text2);
                    y += lines * 20.0 + 8.0;
                }
            }
            if !m.buttons.is_empty() {
                let mut bx = r.right() - 24.0;
                let by = r.bottom() - 18.0 - 36.0;
                for (i, b) in m.buttons.iter().enumerate().rev() {
                    let bw = crate::widgets::button_width_for(ui, &b.label, None, 13.5, b.kind);
                    let br = Rect::from_min_size(pos2(bx - bw, by), vec2(bw, 36.0));
                    if button_at(ui, &p, br, &b.label, None, b.kind, true, Id::new(("modal-btn", i))).clicked() {
                        act = Some(b.act.clone());
                    }
                    bx -= bw + 10.0;
                }
            }
        });
        if let Some(a) = act {
            app.modal = None;
            run_act(app, ctx, a);
        }
    }

    // Toast: bottom centre, rises 20 px while fading in, gone after 2.6 s.
    if let Some(t) = &app.toast {
        let age = (now - t.at) as f32;
        if age > 2.95 {
            app.toast = None;
        } else {
            let k_in = if anim::reduced_motion() { 1.0 } else { ease_out((age / 0.35).min(1.0)) };
            let a = if age < 2.6 { ease((age / 0.2).min(1.0)) } else { 1.0 - ((age - 2.6) / 0.2).min(1.0) };
            anim::frame(ctx);
            let tt = txt(&t.text, 14.0, W::Regular, p.text).wrap(560.0);
            let g = tt.galley(ctx);
            let size = g.size() + vec2(40.0, 26.0);
            let pos = pos2(screen.center().x - size.x / 2.0, screen.bottom() - 26.0 - size.y + 20.0 * (1.0 - k_in));
            egui::Area::new(Id::new("toast")).order(Order::Tooltip).fixed_pos(pos).interactable(false).show(ctx, |ui| {
                ui.multiply_opacity(a);
                let r = Rect::from_min_size(pos, size);
                pop_shadow(ui, &p, r, 8.0);
                frame(ui, r, 8.0, p.s3, p.line2);
                ui.painter().galley(r.min + vec2(20.0, 13.0), g, p.text);
            });
        }
    }
    let _ = (Pos2::ZERO, tween, icon);
}

pub fn run_act(app: &mut App, ctx: &egui::Context, act: ModalAct) {
    match act {
        ModalAct::Close => {}
        ModalAct::Go(s) => app.go(&s),
        ModalAct::Run(f) => f(app),
    }
    let _ = ctx;
}

#[allow(dead_code)]
fn unused(_: Kind) {}

/// Resize handles for the borderless window: 5 px edges, 12 px corners
/// (the same approach as livTvee).
pub fn resize_edges(ctx: &egui::Context) {
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if maximized {
        return;
    }
    let screen = ctx.screen_rect();
    let (hover, pressed) = ctx.input(|i| (i.pointer.hover_pos(), i.pointer.primary_pressed()));
    let Some(pos) = hover else { return };
    let (edge, corner) = (5.0_f32, 12.0_f32);
    let l = pos.x - screen.left() <= edge;
    let r = screen.right() - pos.x <= edge;
    let t = pos.y - screen.top() <= edge;
    let b = screen.bottom() - pos.y <= edge;
    let cl = pos.x - screen.left() <= corner;
    let cr_ = screen.right() - pos.x <= corner;
    let ct = pos.y - screen.top() <= corner;
    let cb = screen.bottom() - pos.y <= corner;
    use egui::{CursorIcon as C, ResizeDirection as D};
    let dir = if (l || t) && cl && ct {
        Some((D::NorthWest, C::ResizeNwSe))
    } else if (r || t) && cr_ && ct {
        Some((D::NorthEast, C::ResizeNeSw))
    } else if (l || b) && cl && cb {
        Some((D::SouthWest, C::ResizeNeSw))
    } else if (r || b) && cr_ && cb {
        Some((D::SouthEast, C::ResizeNwSe))
    } else if l {
        Some((D::West, C::ResizeHorizontal))
    } else if r {
        Some((D::East, C::ResizeHorizontal))
    } else if t {
        Some((D::North, C::ResizeVertical))
    } else if b {
        Some((D::South, C::ResizeVertical))
    } else {
        None
    };
    if let Some((d, c)) = dir {
        ctx.set_cursor_icon(c);
        if pressed {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(d));
        }
    }
}

/// `.modal-x`: 30 px, s1 with a line2 border, a text3 "×"; s2/text on hover.
fn modal_x(ui: &Ui, p: &crate::theme::Palette, xr: Rect) -> bool {
    let xid = Id::new("modal-x");
    let resp = hit(ui, xr, xid);
    let hh = anim::hover(ui.ctx(), xid, resp.hovered(), 0.12);
    frame(ui, xr, 8.0, mix(p.s2, p.s1, hh), p.line2);
    icon(ui, "close", xr.center(), 12.5, mix(p.text, p.text3, hh));
    resp.clicked()
}

/// `.modal.assistant` close: round, borderless, a 16 px ✕ in text colour.
fn modal_x_round(ui: &Ui, p: &crate::theme::Palette, xr: Rect) -> bool {
    let xid = Id::new("modal-x-round");
    let resp = hit(ui, xr, xid);
    let hh = anim::hover(ui.ctx(), xid, resp.hovered(), 0.12);
    ui.painter().circle_filled(xr.center(), 16.0, fade(p.s2, hh));
    icon(ui, "close", xr.center(), 21.0, p.text);
    resp.clicked()
}
