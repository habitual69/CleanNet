//! Home: `renderHome()` — the dashboard with the live traffic bulletin.

use crate::anim::{self, ease_out, progress};
use crate::app::App;
use crate::data::MODULES;
use crate::theme::{alpha, fade, fmt, mix, txt, Palette, W};
use crate::widgets::{card, chevron, chip, dashed_circle, fill, frame, hit, icon, hline, link_at, switch_at, text_at, text_clip, text_mid, text_size, vline, Page};
use eframe::egui::{pos2, vec2, Color32, Id, Rect};

struct Grade {
    key: &'static str,
    label: &'static str,
    text: String,
}

/// `trafficIndex()`.
fn traffic_index(app: &App) -> Grade {
    let (blocked, total) = app.history.iter().rev().take(60).fold((0u64, 0u64), |(b, t), s| (b + s.blocked, t + s.blocked + s.other));
    if !app.s.protection {
        return Grade { key: "off", label: "Not filtering", text: "Protection is off; requests pass through unfiltered".into() };
    }
    if total == 0 {
        return Grade { key: "idle", label: "Quiet", text: "No traffic in the last minute".into() };
    }
    let share = ((blocked as f64 / total as f64) * 100.0).round() as u64;
    let (key, label) = if share < 10 {
        ("light", "Light tracker load")
    } else if share < 25 {
        ("moderate", "Moderate tracker load")
    } else {
        ("heavy", "Heavy tracker load")
    };
    Grade { key, label, text: format!("{share}% of {} requests blocked in the last minute", fmt(total)) }
}

fn grey(c: Color32) -> Color32 {
    let k = if c.a() == 0 { 0.0 } else { 255.0 / c.a() as f32 };
    let l = ((0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32) * k).min(255.0) as u8;
    alpha(Color32::from_rgb(l, l, l), c.a() as f32 / 255.0)
}

pub fn render(app: &mut App, page: &mut Page) {
    let p = page.p;
    let on = app.s.protection;
    let now = page.ui.ctx().input(|i| i.time);
    let x = page.x;
    let w = page.w;
    let top = page.y;

    // ---- dash-head ----
    text_at(page.ui, pos2(x, top - 1.0), txt("Dashboard", 26.0, W::Heading, p.text).spacing(-0.39));
    let sub = if on { "CleanNet is filtering traffic through the local proxy." } else { "Protection is off. Turn it on to start filtering." };
    text_at(page.ui, pos2(x, top + 36.0), txt(sub, 14.0, W::Regular, p.text2).lh(20.0));
    {
        let label_w = text_size(page.ui, &txt("Protection", 13.0, W::Semibold, p.text)).x;
        let bw = 14.0 + label_w.max(24.0) + 14.0 + 38.0 + 10.0 + 2.0;
        let b = Rect::from_min_size(pos2(x + w - bw, top + 6.0), vec2(bw, 50.0));
        frame(page.ui, b, 8.0, p.s1, p.line2);
        text_at(page.ui, pos2(b.left() + 15.0, b.top() + 8.0), txt("Protection", 13.0, W::Semibold, p.text));
        let state_col = if on { p.accent_text } else { p.text3 };
        text_at(page.ui, pos2(b.left() + 15.0, b.top() + 26.0), txt(if on { "On" } else { "Off" }, 12.0, W::Regular, state_col));
        let id = page.next_id("protect");
        let r = switch_at(page.ui, &p, pos2(b.right() - 11.0 - 38.0, b.center().y - 11.0), on, id);
        let whole = hit(page.ui, b, id.with("label"));
        if r.clicked() || (whole.clicked() && !r.hovered()) {
            app.toggle_protection();
        }
    }

    // ---- bulletin ----
    let bl = Rect::from_min_size(pos2(x, top + 74.0), vec2(w, 212.0));
    card(page.ui, &p, bl);
    let g = traffic_index(app);
    {
        let (bg, fg, dashed) = match g.key {
            "light" => (p.accent_soft, p.accent_text, None),
            "moderate" => (alpha(p.warn, 0.14), p.warn, None),
            "heavy" => (alpha(p.bad, 0.14), p.bad, None),
            "idle" => (p.s2, p.text2, None),
            _ => (Color32::TRANSPARENT, p.text2, Some(p.line_strong)),
        };
        let lt = txt(g.label, 12.5, W::Heading, fg);
        let lw = text_size(page.ui, &lt).x;
        let c = Rect::from_min_size(pos2(bl.left() + 19.0, bl.top() + 17.0), vec2(10.0 + 8.0 + 7.0 + lw + 10.0, 26.0));
        chip(page.ui, c, bg, dashed);
        let dot = pos2(c.left() + 10.0 + 4.0, c.center().y);
        if g.key == "off" {
            page.ui.painter().circle_stroke(dot, 3.5, eframe::egui::Stroke::new(1.5_f32, p.text3));
        } else {
            page.ui.painter().circle_filled(dot, 4.0, fg);
        }
        text_mid(page.ui, dot.x + 4.0 + 7.0, c.center().y, lt);
        // Legend at the right.
        let lx_end = bl.right() - 19.0;
        let blocked_w = text_size(page.ui, &txt("Blocked", 12.0, W::Regular, p.text3)).x;
        let allowed_w = text_size(page.ui, &txt("Allowed", 12.0, W::Regular, p.text3)).x;
        let bx = lx_end - blocked_w;
        let sw_b = Rect::from_min_size(pos2(bx - 6.0 - 10.0, c.center().y - 5.0), vec2(10.0, 10.0));
        let ax = sw_b.left() - 14.0 - allowed_w;
        let sw_a = Rect::from_min_size(pos2(ax - 6.0 - 10.0, c.center().y - 5.0), vec2(10.0, 10.0));
        fill(page.ui, sw_a, 2.0, alpha(p.accent, 0.55));
        text_mid(page.ui, ax, c.center().y, txt("Allowed", 12.0, W::Regular, p.text3));
        fill(page.ui, sw_b, 2.0, p.bad);
        text_mid(page.ui, bx, c.center().y, txt("Blocked", 12.0, W::Regular, p.text3));
        text_clip(page.ui, c.right() + 10.0, c.center().y, sw_a.left() - 16.0 - c.right() - 10.0, txt(&g.text, 13.0, W::Regular, p.text2));
    }
    // Chart: 60 one-second columns stretched from a 600x120 viewBox.
    let chart = Rect::from_min_size(pos2(bl.left() + 19.0, bl.top() + 57.0), vec2(w - 38.0, 120.0));
    draw_chart(app, page, chart, on, now);
    text_at(page.ui, pos2(chart.left(), chart.bottom() + 6.0), txt("60 s ago", 11.0, W::Regular, p.text3));
    let nw = text_size(page.ui, &txt("now", 11.0, W::Regular, p.text3)).x;
    text_at(page.ui, pos2(chart.right() - nw, chart.bottom() + 6.0), txt("now", 11.0, W::Regular, p.text3));

    // ---- figures ----
    let fig = Rect::from_min_size(pos2(x, bl.bottom() + 14.0), vec2(w, 100.0));
    card(page.ui, &p, fig);
    let (blocked, other) = app.totals();
    let filters = app.s.enabled_filter_count();
    let modules_on = app.s.modules.iter().filter(|m| m.on && m.id != "assistant").count();
    let colw = (w - 2.0) / 4.0;
    let items: [(&'static str, String, Option<(&str, &str)>, &str); 4] = [
        ("Blocked", fmt(blocked), None, "ads, trackers, annoyances, DNS"),
        ("Allowed", fmt(other), None, "since statistics were cleared"),
        ("Filter lists", filters.to_string(), Some(("Manage", "filter-editor")), ""),
        ("Modules on", modules_on.to_string(), Some(("Review", "protection")), ""),
    ];
    let keys: [&'static str; 4] = ["fig-blocked", "fig-other", "fig-filters", "fig-modules"];
    for (i, (dt, dd, link, sub)) in items.iter().enumerate() {
        let cx = fig.left() + 1.0 + colw * i as f32;
        if i > 0 {
            vline(page.ui, cx, fig.top() + 1.0, fig.bottom() - 1.0, p.line);
        }
        let tx = cx + 18.0 + if i > 0 { 1.0 } else { 0.0 };
        text_at(page.ui, pos2(tx, fig.top() + 15.0), txt(dt, 12.0, W::Semibold, p.text2));
        let changed = app.tick(keys[i], dd, now);
        let k = if app.shot_mode() || anim::reduced_motion() { 1.0 } else { ease_out(progress(page.ui.ctx(), changed, 0.5)) };
        let col = mix(p.text, p.accent_text, k);
        text_at(page.ui, pos2(tx, fig.top() + 34.0 - 2.0 * (1.0 - k)), txt(dd, 22.0, W::Heading, col).spacing(-0.22).lh(28.0));
        if let Some((label, target)) = link {
            let id = page.next_id("fig-link");
            if link_at(page.ui, &p, pos2(tx, fig.top() + 66.0), label, 12.5, id).clicked() {
                app.go(target);
            }
        } else {
            text_clip(page.ui, tx, fig.top() + 74.0, colw - 36.0, txt(sub, 12.0, W::Regular, p.text3));
        }
    }

    // ---- dash-grid ----
    let gy = fig.bottom() + 14.0;
    let cw = (w - 14.0) / 2.0;
    let active: Vec<&crate::data::Module> = app
        .s
        .modules
        .iter()
        .filter(|m| m.on && m.id != "assistant")
        .filter_map(|m| MODULES.iter().find(|x| x.id == m.id))
        .take(6)
        .collect();
    let recent: Vec<(String, String)> = app.live.as_ref().map(|l| l.recent.iter().take(5).map(|r| (r.domain.clone(), r.category.clone())).collect()).unwrap_or_default();
    let rows = active.len().max(recent.len()).max(1) as f32;
    let body_h = if active.is_empty() && recent.is_empty() { 40.0 } else { rows * 38.0 };
    let ch = 14.0 + 28.0 + 6.0 + body_h + 10.0 + 2.0;
    let left = Rect::from_min_size(pos2(x, gy), vec2(cw, ch));
    let right = Rect::from_min_size(pos2(x + cw + 14.0, gy), vec2(cw, ch));
    for (rect, title, target, tip) in [(left, "Protection modules", "protection", "Open Protection"), (right, "Recent blocks", "statistics", "Open Statistics")] {
        card(page.ui, &p, rect);
        text_mid(page.ui, rect.left() + 19.0, rect.top() + 15.0 + 13.0, txt(title, 14.0, W::Semibold, p.text));
        let more = Rect::from_min_size(pos2(rect.right() - 19.0 - 28.0, rect.top() + 15.0), vec2(28.0, 28.0));
        let id = page.next_id("dc-more");
        let r = hit(page.ui, more, id);
        let h = anim::hover(page.ui.ctx(), id, r.hovered(), 0.15);
        fill(page.ui, more, 8.0, fade(p.s2, h));
        chevron(page.ui, more.center(), mix(p.text, p.text3, h), 0.0);
        if r.clicked() {
            app.go(target);
        }
        r.on_hover_text(tip);
    }
    let body_top = gy + 15.0 + 28.0 + 6.0;
    let rx0 = left.left() + 19.0;
    let rw = cw - 38.0;
    if active.is_empty() {
        text_clip_wrap(page, &p, rx0, body_top + 8.0, rw, "All modules are off. Open Protection to turn them on.");
    }
    let n_mod = active.len();
    for (i, m) in active.iter().enumerate() {
        let ry = body_top + i as f32 * 38.0;
        let cy = ry + 19.0;
        icon(page.ui, m.icon, pos2(rx0 + 8.5, cy), 17.0, p.text2);
        text_clip(page.ui, rx0 + 17.0 + 12.0, cy, rw - 80.0, txt(m.title, 13.0, W::Regular, p.text));
        let st = txt("On", 12.0, W::Semibold, p.accent_text);
        let sw = text_size(page.ui, &st).x;
        text_mid(page.ui, rx0 + rw - sw, cy, st);
        if i + 1 < n_mod {
            hline(page.ui, rx0, rx0 + rw, ry + 37.0, p.line);
        }
    }
    let rx1 = right.left() + 19.0;
    if recent.is_empty() {
        text_clip_wrap(page, &p, rx1, body_top + 8.0, rw, "Nothing blocked yet. Browse as usual; blocked requests appear here.");
    }
    let n_rec = recent.len();
    for (i, (domain, cat)) in recent.iter().enumerate() {
        let ry = body_top + i as f32 * 38.0;
        let cy = ry + 19.0;
        let ct = txt(cat, 11.5, W::Semibold, p.bad);
        let cw2 = text_size(page.ui, &ct).x;
        text_clip(page.ui, rx1, cy, rw - cw2 - 12.0, txt(domain, 12.5, W::Cascadia, p.text));
        // Measured: `.rs-cat` (11.5 / 600) sits 1 px above `text_mid`'s centring.
        text_mid(page.ui, rx1 + rw - cw2, cy - 1.0, ct);
        if i + 1 < n_rec {
            hline(page.ui, rx1, rx1 + rw, ry + 37.0, p.line);
        }
    }
    page.y = gy + ch;
    let _ = dashed_circle;
}

fn text_clip_wrap(page: &mut Page, p: &Palette, x: f32, y: f32, w: f32, text: &str) {
    text_at(page.ui, pos2(x, y + 4.0), txt(text, 13.0, W::Regular, p.text3).wrap(w).lh(20.0));
}

fn draw_chart(app: &App, page: &mut Page, chart: Rect, on: bool, now: f64) {
    let p = page.p;
    let ctx = page.ui.ctx().clone();
    let n = 60usize;
    let mut cols: Vec<crate::app::Sample> = app.history.iter().rev().take(n).rev().copied().collect();
    if app.history.len() <= 1 {
        cols = vec![Default::default(); 44];
    }
    while cols.len() < n {
        cols.insert(0, Default::default());
    }
    let max = cols.iter().map(|c| c.blocked + c.other).max().unwrap_or(0).max(4) as f32;
    let sx = chart.width() / 600.0;
    let colw = (600.0 / n as f32 - 2.0) * sx;
    let h_total = 120.0;
    // Slide one column left over 620 ms when a sample arrives; the newest
    // bar grows over .5 s.
    let (slide, grow) = if app.shot_mode() || anim::reduced_motion() {
        (1.0, 1.0)
    } else {
        (ease_out(progress(&ctx, app.sample_time, 0.62)), ease_out(progress(&ctx, app.sample_time, 0.5)))
    };
    let dx = 10.0 * sx * (1.0 - slide);
    let painter = page.ui.painter_at(chart.expand2(vec2(0.0, 1.0)));
    let mut ok_col = alpha(p.accent, 0.55);
    let mut bad_col = p.bad;
    let mut rest = p.line2;
    if !on {
        ok_col = fade(grey(ok_col), 0.35);
        bad_col = fade(grey(bad_col), 0.35);
        rest = fade(rest, 0.35);
    }
    for (i, c) in cols.iter().enumerate() {
        let x0 = chart.left() + i as f32 * 10.0 * sx + dx;
        let k = if i == n - 1 { grow } else { 1.0 };
        let h_ok = c.other as f32 / max * (h_total - 2.0) * k;
        let h_bad = c.blocked as f32 / max * (h_total - 2.0) * k;
        painter.rect_filled(Rect::from_min_size(pos2(x0, chart.bottom() - 2.0), vec2(colw, 2.0)), 1.0, rest);
        if h_ok > 0.5 {
            painter.rect_filled(Rect::from_min_size(pos2(x0, chart.bottom() - h_ok), vec2(colw, h_ok)), 1.5, ok_col);
        }
        if h_bad > 0.5 {
            painter.rect_filled(Rect::from_min_size(pos2(x0, chart.bottom() - h_ok - h_bad), vec2(colw, h_bad)), 1.5, bad_col);
        }
    }
    if slide < 1.0 || grow < 1.0 {
        crate::anim::frame(&ctx);
    }
    let _ = (now, Id::NULL);
}
