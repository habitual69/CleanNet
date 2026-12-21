#![allow(dead_code)] // a kit: not every control is used by every build
//! The component kit: each widget is painted from the values of its CSS
//! rule in ui/styles.css ("CleanNet design layer" and "Motion").

use crate::anim::{self, ease, ease_out, ease_spring, tween};
use crate::icons;
use crate::theme::{alpha, ellipsize, fade, font, mix, txt, Palette, Txt, R, R_LG, W};
use eframe::egui::{
    self, epaint::CornerRadius, pos2, vec2, Align2, Color32, CursorIcon, Id, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2,
};

pub fn cr(r: f32) -> CornerRadius {
    CornerRadius::same(r.round().clamp(0.0, 255.0) as u8)
}

pub fn fill(ui: &Ui, rect: Rect, r: f32, c: Color32) {
    ui.painter().rect_filled(rect, cr(r), c);
}

pub fn frame(ui: &Ui, rect: Rect, r: f32, bg: Color32, border: Color32) {
    ui.painter().rect(rect, cr(r), bg, Stroke::new(1.0_f32, border), StrokeKind::Inside);
}

pub fn hline(ui: &Ui, x0: f32, x1: f32, y: f32, c: Color32) {
    ui.painter().rect_filled(Rect::from_min_max(pos2(x0, y), pos2(x1, y + 1.0)), CornerRadius::ZERO, c);
}

pub fn vline(ui: &Ui, x: f32, y0: f32, y1: f32, c: Color32) {
    ui.painter().rect_filled(Rect::from_min_max(pos2(x, y0), pos2(x + 1.0, y1)), CornerRadius::ZERO, c);
}

/// Paint text with its top-left at `pos`; returns its size.
pub fn text_at(ui: &Ui, pos: Pos2, t: Txt) -> Vec2 {
    let g = t.galley(ui.ctx());
    let size = g.size();
    ui.painter().galley(pos, g, t.color);
    size
}

/// egui centres the full ascent+descent box, so capitals sit lower than in
/// a browser's flex-centred line box; measured at ~0.13em.
pub fn mid_shift(size: f32) -> f32 {
    (size * 0.13).round()
}

/// Paint text vertically centred on `cy`, starting at `x`.
pub fn text_mid(ui: &Ui, x: f32, cy: f32, t: Txt) -> Vec2 {
    let shift = mid_shift(t.size);
    let g = t.galley(ui.ctx());
    let size = g.size();
    ui.painter().galley(pos2(x, (cy - size.y / 2.0).round() - shift), g, t.color);
    size
}

/// Text cut to `width` with an ellipsis, vertically centred on `cy`.
pub fn text_clip(ui: &Ui, x: f32, cy: f32, width: f32, t: Txt) -> Vec2 {
    let shift = mid_shift(t.size);
    let g = ellipsize(ui.ctx(), &t, width);
    let size = g.size();
    ui.painter().galley(pos2(x, (cy - size.y / 2.0).round() - shift), g, t.color);
    size
}

pub fn text_size(ui: &Ui, t: &Txt) -> Vec2 {
    t.galley(ui.ctx()).size()
}

pub fn icon(ui: &Ui, name: &str, center: Pos2, size: f32, color: Color32) {
    icons::paint(ui, name, Rect::from_center_size(center, vec2(size, size)), color);
}

/// The row chevron (9x15 viewBox drawn at 7x12), nudged right on hover.
pub fn chevron(ui: &Ui, center: Pos2, color: Color32, hover: f32) {
    let c = center + vec2(3.0 * ease_out(hover), 0.0);
    icons::paint(ui, "chevron-row", Rect::from_center_size(c, vec2(7.0, 12.0)), color);
}

/// Pointer cursor and hover tracking for a clickable rect.
pub fn hit(ui: &Ui, rect: Rect, id: Id) -> Response {
    let r = ui.interact(rect, id, Sense::click());
    if r.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    r
}

// ---- Switch (38x22) ----

pub fn switch_at(ui: &Ui, p: &Palette, pos: Pos2, on: bool, id: Id) -> Response {
    let rect = Rect::from_min_size(pos, vec2(38.0, 22.0));
    let resp = hit(ui, rect.expand(4.0), id);
    let ctx = ui.ctx();
    let t = tween(ctx, id.with("on"), if on { 1.0 } else { 0.0 }, 0.32, ease_spring);
    let bg_t = tween(ctx, id.with("bg"), if on { 1.0 } else { 0.0 }, 0.2, ease);
    let hov = anim::hover(ctx, id, resp.hovered(), 0.15);
    let press = tween(ctx, id.with("press"), if resp.is_pointer_button_down_on() { 1.0 } else { 0.0 }, 0.15, ease);
    if hov > 0.01 {
        ui.painter().rect_filled(rect.expand(4.0), cr(15.0), fade(alpha(p.text, 0.06), hov));
    }
    let bg = mix(p.accent, p.line_strong, bg_t);
    ui.painter().rect_filled(rect, cr(11.0), bg);
    // Knob: left 3px (off) to 19px (on); widens to 20px while pressed.
    let w = 16.0 + 4.0 * press;
    let left = 3.0 + 16.0 * t - (if on { 4.0 * press } else { 0.0 });
    let knob = Rect::from_min_size(pos2(rect.left() + left, rect.top() + 3.0), vec2(w, 16.0));
    let knob_col = mix(p.accent_contrast, Color32::WHITE, t);
    if t < 0.99 {
        // box-shadow: 0 1px 2px rgba(0,0,0,.35) on the off knob
        ui.painter().rect_filled(knob.translate(vec2(0.0, 1.0)).expand(0.5), cr(8.0), fade(Color32::from_black_alpha(60), 1.0 - t));
    }
    ui.painter().rect_filled(knob, cr(8.0), knob_col);
    resp
}

// ---- Buttons ----

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Secondary,
    Danger,
}

/// Width a button needs for its label (and optional icon).
pub fn button_width(ui: &Ui, label: &str, icon_name: Option<&str>, size: f32) -> f32 {
    let w = text_size(ui, &txt(label, size, W::Semibold, Color32::WHITE)).x;
    32.0 + w + if icon_name.is_some() { 24.0 } else { 0.0 }
}

/// Width of a button of `kind`: `.btn-secondary` sizes from its 500-weight
/// label plus its 1 px border on each side.
pub fn button_width_for(ui: &Ui, label: &str, icon_name: Option<&str>, size: f32, kind: Kind) -> f32 {
    if kind == Kind::Secondary {
        let w = text_size(ui, &txt(label, size, W::Medium, Color32::WHITE)).x;
        34.0 + w + if icon_name.is_some() { 24.0 } else { 0.0 }
    } else {
        button_width(ui, label, icon_name, size)
    }
}

pub fn button_at(ui: &Ui, p: &Palette, rect: Rect, label: &str, icon_name: Option<&str>, kind: Kind, enabled: bool, id: Id) -> Response {
    button_sized(ui, p, rect, label, icon_name, kind, enabled, id, 13.5)
}

/// `button_at` with another label size (`.modal.custom-server` buttons are 15 px).
#[allow(clippy::too_many_arguments)]
pub fn button_sized(ui: &Ui, p: &Palette, rect: Rect, label: &str, icon_name: Option<&str>, kind: Kind, enabled: bool, id: Id, size: f32) -> Response {
    let resp = if enabled { hit(ui, rect, id) } else { ui.interact(rect, id, Sense::hover()) };
    let ctx = ui.ctx();
    let hov = anim::hover(ctx, id, enabled && resp.hovered(), 0.15);
    let press = tween(ctx, id.with("press"), if enabled && resp.is_pointer_button_down_on() { 1.0 } else { 0.0 }, 0.12, ease);
    let r = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.02 * press));
    let (bg, fg, border) = match (kind, enabled) {
        (Kind::Primary, true) => (mix(p.accent, mix(p.accent, Color32::WHITE, 0.86), 1.0 - hov), p.accent_contrast, None),
        (Kind::Primary, false) => (p.s3, p.text3, None),
        (Kind::Danger, _) => (p.bad, Color32::WHITE, None),
        (Kind::Secondary, true) => (fade(p.s2, hov), p.text, Some(p.line_strong)),
        (Kind::Secondary, false) => (Color32::TRANSPARENT, p.text3, Some(p.line2)),
    };
    match border {
        Some(b) => frame(ui, r, R, bg, b),
        None => fill(ui, r, R, bg),
    }
    let weight = if kind == Kind::Secondary { W::Medium } else { W::Semibold };
    let t = txt(label, size, weight, fg);
    let ts = text_size(ui, &t);
    let total = ts.x + if icon_name.is_some() { 24.0 } else { 0.0 };
    let mut x = r.center().x - total / 2.0;
    if let Some(name) = icon_name {
        icon(ui, name, pos2(x + 8.0, r.center().y), 16.0, fg);
        x += 24.0;
    }
    // A `<button>` centres a `line-height: normal` box, which sets the
    // label ~2 px lower than `text_mid`'s 20 px-line calibration (measured).
    text_mid(ui, x, r.center().y + 2.0, t);
    resp
}

/// `.link-btn`: accent text, underlined on hover.
pub fn link_at(ui: &Ui, p: &Palette, pos: Pos2, label: &str, size: f32, id: Id) -> Response {
    let t = txt(label, size, W::Semibold, p.accent_text);
    let s = text_size(ui, &t);
    let rect = Rect::from_min_size(pos, s);
    let resp = hit(ui, rect, id);
    text_at(ui, pos, t);
    if resp.hovered() {
        hline(ui, rect.left(), rect.right(), rect.bottom() + 1.0, p.accent_text);
    }
    resp
}

// ---- Flow layout inside a page ----

/// A vertical cursor over the page column (`.page`, max-width 880 or 960).
pub struct Page<'a> {
    pub ui: &'a mut Ui,
    pub p: Palette,
    pub x: f32,
    pub w: f32,
    pub y: f32,
    pub id: Id,
    pub row_gap: f32,
    pub top: f32,
    n: u64,
}

impl<'a> Page<'a> {
    pub fn new(ui: &'a mut Ui, p: Palette, x: f32, w: f32, y: f32, id: Id) -> Self {
        Page { ui, p, x, w, y, id, row_gap: 6.0, top: y, n: 0 }
    }

    /// A fresh id for the next interactive element in source order.
    pub fn next_id(&mut self, salt: &str) -> Id {
        self.n += 1;
        self.id.with((salt, self.n))
    }

    pub fn rect(&self, h: f32) -> Rect {
        Rect::from_min_size(pos2(self.x, self.y), vec2(self.w, h))
    }

    /// Reserve the drawn area in the parent Ui (needed inside dialogs so the
    /// dialog can size itself).
    pub fn finish(&mut self) {
        let r = Rect::from_min_max(pos2(self.x, self.top), pos2(self.x + self.w, self.y.max(self.top + 1.0)));
        self.ui.allocate_rect(r, Sense::hover());
    }

    /// Dialog footer: right-aligned buttons, 20 px above. Returns the index
    /// clicked.
    pub fn actions(&mut self, items: &[(&str, Kind)]) -> Option<usize> {
        self.y += 20.0;
        let mut x = self.x + self.w;
        let mut clicked = None;
        let p = self.p;
        for (i, (label, kind)) in items.iter().enumerate().rev() {
            let bw = button_width_for(self.ui, label, None, 13.5, *kind);
            let r = Rect::from_min_size(pos2(x - bw, self.y), vec2(bw, 36.0));
            let id = self.id.with(("action", i));
            if button_at(self.ui, &p, r, label, None, *kind, true, id).clicked() {
                clicked = Some(i);
            }
            x -= bw + 10.0;
        }
        self.y += 36.0;
        clicked
    }

    pub fn advance(&mut self, h: f32) {
        self.y += h;
    }

    // ---- type ----

    pub fn title(&mut self, title: &str) {
        let t = txt(title, 26.0, W::Heading, self.p.text).spacing(-0.39);
        text_at(self.ui, pos2(self.x, self.y - 1.0), t);
        self.y += 32.0 + 4.0;
    }

    /// `.page-head`: title with the module switch at the right. Returns the
    /// switch response.
    pub fn title_switch(&mut self, title: &str, on: bool) -> Response {
        let t = txt(title, 26.0, W::Heading, self.p.text).spacing(-0.39);
        text_at(self.ui, pos2(self.x, self.y - 1.0), t);
        let id = self.next_id("head-switch");
        let p = self.p;
        let r = switch_at(self.ui, &p, pos2(self.x + self.w - 38.0, self.y + 5.0), on, id);
        self.y += 32.0 + 4.0;
        r
    }

    pub fn subtitle(&mut self, text: &str) {
        let t = txt(text, 14.0, W::Regular, self.p.text2).wrap(self.w).lh(20.0);
        let s = text_at(self.ui, pos2(self.x, self.y), t);
        self.y += s.y.max(20.0) + 22.0;
    }

    pub fn section(&mut self, text: &str) {
        self.y += 28.0 - self.row_gap; // margin-top minus the row gap above
        let t = txt(text, 13.0, W::Semibold, self.p.text2);
        text_at(self.ui, pos2(self.x, self.y), t);
        self.y += 18.0 + 10.0;
    }

    pub fn hint(&mut self, text: &str) {
        self.y += 18.0 - self.row_gap;
        let width = self.w.min(72.0 * 7.0);
        let t = txt(text, 12.5, W::Regular, self.p.text3).wrap(width).lh(19.0);
        let s = text_at(self.ui, pos2(self.x, self.y), t);
        self.y += s.y;
    }

    pub fn gap(&mut self, h: f32) {
        self.y += h;
    }

    /// `.back-row`: returns true when clicked.
    pub fn back(&mut self) -> bool {
        let id = self.next_id("back");
        let p = self.p;
        let t = txt("Back", 13.0, W::Medium, p.text2);
        let tw = text_size(self.ui, &t).x;
        let rect = Rect::from_min_size(pos2(self.x, self.y), vec2(6.0 + 7.0 + 6.0 + tw + 10.0, 28.0));
        let resp = hit(self.ui, rect, id);
        let hov = anim::hover(self.ui.ctx(), id, resp.hovered(), 0.15);
        fill(self.ui, rect, R, fade(p.s2, hov));
        let col = mix(p.text, p.text2, hov);
        let c = pos2(rect.left() + 6.0 + 3.5, rect.center().y);
        // The chevron rotated 180 degrees.
        let pts = [pos2(c.x + 2.0, c.y - 5.0), pos2(c.x - 2.2, c.y), pos2(c.x + 2.0, c.y + 5.0)];
        self.ui.painter().add(Shape::line(pts.to_vec(), Stroke::new(1.4_f32, col)));
        text_mid(self.ui, rect.left() + 6.0 + 7.0 + 6.0, rect.center().y, txt("Back", 13.0, W::Medium, col));
        self.y += 28.0 + 14.0;
        resp.clicked()
    }

    // ---- rows ----

    /// A settings/option row. Returns (row response, control response).
    pub fn row(&mut self, spec: RowSpec) -> RowResp {
        let p = self.p;
        let id = self.next_id("row");
        let has_icon = spec.icon.is_some();
        let pad_l = 16.0;
        let icon_w = if has_icon { 40.0 + 33.0 } else { 0.0 };
        let ctl_w = spec.trailing.width(self.ui);
        let text_w = (self.w - pad_l - 16.0 - icon_w - ctl_w).max(80.0);
        let title_t = txt(spec.title, 14.0, W::Semibold, p.text).wrap(text_w).lh(20.0);
        let title_g = title_t.galley(self.ui.ctx());
        let desc_g = spec
            .desc
            .filter(|d| !d.is_empty())
            .map(|d| txt(d, 12.5, W::Regular, p.text2).wrap(text_w.min(431.5)).lh(18.0).galley(self.ui.ctx()));
        let warn_g = spec
            .warn
            .filter(|d| !d.is_empty())
            .map(|d| txt(d, 12.0, W::Regular, p.warn).wrap(text_w).lh(17.0).galley(self.ui.ctx()));
        let mut text_h = title_g.size().y.max(20.0);
        if let Some(g) = &desc_g {
            text_h += 2.0 + g.size().y;
        }
        if let Some(g) = &warn_g {
            text_h += 6.0 + g.size().y;
        }
        let h = (text_h + 26.0).max(if has_icon { 69.0 } else { 60.0 });
        let rect = Rect::from_min_size(pos2(self.x, self.y), vec2(self.w, h));
        let clickable = spec.clickable;
        let resp = if clickable { hit(self.ui, rect, id) } else { self.ui.interact(rect, id, Sense::hover()) };
        let hov = anim::hover(self.ui.ctx(), id, clickable && resp.hovered(), 0.15);
        frame(self.ui, rect, R, mix(p.s2, p.s1, hov), mix(p.line2, p.line, hov));
        let mut x = rect.left() + pad_l + 1.0;
        if let Some(name) = spec.icon {
            let tile = Rect::from_min_size(pos2(x, rect.center().y - 20.0), vec2(40.0, 40.0));
            let (bg, fg) = if spec.icon_muted { (p.s2, p.text3) } else { (p.accent_soft, p.accent_text) };
            fill(self.ui, tile, 10.0, bg);
            let s = 21.0 * (1.0 + 0.08 * ease_spring(hov));
            icon(self.ui, name, tile.center(), s, fg);
            x += 73.0;
        }
        let mut ty = rect.center().y - text_h / 2.0;
        self.ui.painter().galley(pos2(x, ty), title_g.clone(), p.text);
        ty += title_g.size().y.max(20.0);
        if let Some(g) = desc_g {
            ty += 2.0;
            let gh = g.size().y;
            self.ui.painter().galley(pos2(x, ty), g, p.text2);
            ty += gh;
        }
        if let Some(g) = warn_g {
            ty += 6.0;
            self.ui.painter().galley(pos2(x, ty), g, p.warn);
        }
        let ctl = spec.trailing.paint(self, rect, hov, id);
        self.y += h + self.row_gap;
        RowResp { row: resp, control: ctl }
    }
}

pub struct RowSpec<'a> {
    pub icon: Option<&'a str>,
    pub icon_muted: bool,
    pub title: &'a str,
    pub desc: Option<&'a str>,
    pub warn: Option<&'a str>,
    pub trailing: Trailing<'a>,
    pub clickable: bool,
}

impl<'a> RowSpec<'a> {
    pub fn new(title: &'a str) -> Self {
        RowSpec { icon: None, icon_muted: false, title, desc: None, warn: None, trailing: Trailing::None, clickable: false }
    }
    pub fn desc(mut self, d: &'a str) -> Self {
        self.desc = Some(d);
        self
    }
    pub fn warn(mut self, w: &'a str) -> Self {
        self.warn = Some(w);
        self
    }
    pub fn icon(mut self, i: &'a str, muted: bool) -> Self {
        self.icon = Some(i);
        self.icon_muted = muted;
        self
    }
    pub fn trailing(mut self, t: Trailing<'a>) -> Self {
        self.trailing = t;
        self
    }
    pub fn clickable(mut self) -> Self {
        self.clickable = true;
        self
    }
}

pub enum Trailing<'a> {
    None,
    Chevron,
    Switch(bool),
    SwitchChevron(bool),
    Radio(bool),
    Button(&'a str),
    Value(&'a str),
}

pub struct RowResp {
    pub row: Response,
    pub control: Option<Response>,
}

impl RowResp {
    pub fn clicked(&self) -> bool {
        self.row.clicked() && !self.control.as_ref().is_some_and(|c| c.hovered())
    }
    pub fn toggled(&self) -> bool {
        self.control.as_ref().is_some_and(|c| c.clicked())
    }
}

impl<'a> Trailing<'a> {
    fn width(&self, ui: &Ui) -> f32 {
        match self {
            Trailing::None => 0.0,
            Trailing::Chevron => 7.0 + 16.0,
            Trailing::Switch(_) => 16.0 + 1.0 + 16.0 + 38.0 + 16.0,
            Trailing::SwitchChevron(_) => 16.0 + 1.0 + 16.0 + 38.0 + 14.0 + 7.0 + 16.0,
            Trailing::Radio(_) => 20.0 + 16.0,
            Trailing::Button(l) => button_width_for(ui, l, None, 13.5, Kind::Secondary) + 16.0,
            Trailing::Value(v) => text_size(ui, &txt(v, 13.0, W::Regular, Color32::WHITE)).x + 7.0 + 30.0,
        }
    }

    fn paint(&self, page: &mut Page, rect: Rect, hov: f32, id: Id) -> Option<Response> {
        let p = page.p;
        let ui = &*page.ui;
        let right = rect.right() - 16.0;
        let cy = rect.center().y;
        match self {
            Trailing::None => None,
            Trailing::Chevron => {
                chevron(ui, pos2(right - 3.5, cy), p.text3, hov);
                None
            }
            Trailing::Switch(on) => {
                let sx = right - 38.0;
                vline(ui, sx - 16.0 - 1.0, rect.top() + 1.0, rect.bottom() - 1.0, p.line);
                Some(switch_at(ui, &p, pos2(sx, cy - 11.0), *on, id.with("sw")))
            }
            Trailing::SwitchChevron(on) => {
                chevron(ui, pos2(right - 3.5, cy), p.text3, hov);
                let sx = right - 7.0 - 14.0 - 38.0;
                vline(ui, sx - 16.0 - 1.0, rect.top() + 1.0, rect.bottom() - 1.0, p.line);
                Some(switch_at(ui, &p, pos2(sx, cy - 11.0), *on, id.with("sw")))
            }
            Trailing::Radio(on) => {
                let c = pos2(right - 10.0, cy);
                let t = tween(ui.ctx(), id.with("radio"), if *on { 1.0 } else { 0.0 }, 0.2, ease_out);
                ui.painter().circle_stroke(c, 9.0, Stroke::new(1.5_f32, mix(p.accent, p.line_strong, t)));
                if t > 0.01 {
                    ui.painter().circle_filled(c, 5.0 * t, p.accent);
                }
                None
            }
            Trailing::Button(label) => {
                let w = button_width(ui, label, None, 13.5);
                let r = Rect::from_min_size(pos2(right - w, cy - 18.0), vec2(w, 36.0));
                Some(button_at(ui, &p, r, label, None, Kind::Secondary, true, id.with("btn")))
            }
            Trailing::Value(v) => {
                chevron(ui, pos2(right - 3.5, cy), p.text3, hov);
                let t = txt(v, 13.0, W::Regular, p.text2);
                let w = text_size(ui, &t).x;
                text_mid(ui, right - 7.0 - 14.0 - w, cy, t);
                None
            }
        }
    }
}

/// Paint a card surface (`.dash-card`, `.bulletin`, `.figures`).
pub fn card(ui: &Ui, p: &Palette, rect: Rect) {
    frame(ui, rect, R_LG, p.s1, p.line);
}

/// A small rounded status chip (the bulletin grade).
pub fn chip(ui: &Ui, rect: Rect, bg: Color32, border_dashed: Option<Color32>) {
    if bg != Color32::TRANSPARENT {
        fill(ui, rect, rect.height() / 2.0, bg);
    }
    if let Some(c) = border_dashed {
        dashed_rounded(ui, rect, rect.height() / 2.0, c, 1.0);
    }
}

/// A dashed outline around a rounded rect (used for "off" states).
pub fn dashed_rounded(ui: &Ui, rect: Rect, r: f32, c: Color32, width: f32) {
    let r = r.min(rect.height() / 2.0).min(rect.width() / 2.0);
    let mut pts: Vec<Pos2> = Vec::new();
    let arc = |pts: &mut Vec<Pos2>, cx: f32, cy: f32, a0: f32, a1: f32| {
        for i in 0..=8 {
            let a = a0 + (a1 - a0) * i as f32 / 8.0;
            pts.push(pos2(cx + r * a.cos(), cy + r * a.sin()));
        }
    };
    use std::f32::consts::PI;
    let (l, t, rr, b) = (rect.left() + 0.5, rect.top() + 0.5, rect.right() - 0.5, rect.bottom() - 0.5);
    arc(&mut pts, rr - r, t + r, -PI / 2.0, 0.0);
    arc(&mut pts, rr - r, b - r, 0.0, PI / 2.0);
    arc(&mut pts, l + r, b - r, PI / 2.0, PI);
    arc(&mut pts, l + r, t + r, PI, 1.5 * PI);
    pts.push(pts[0]);
    ui.painter().extend(Shape::dashed_line(&pts, Stroke::new(width, c), 3.0, 3.0));
}

/// A dashed circle (the "paused" status dot).
pub fn dashed_circle(ui: &Ui, c: Pos2, r: f32, col: Color32, width: f32) {
    let mut pts = Vec::new();
    for i in 0..=32 {
        let a = i as f32 / 32.0 * std::f32::consts::TAU;
        pts.push(c + vec2(a.cos(), a.sin()) * r);
    }
    ui.painter().extend(Shape::dashed_line(&pts, Stroke::new(width, col), 2.2, 1.8));
}

/// Shadow-pop under a floating surface.
pub fn pop_shadow(ui: &Ui, p: &Palette, rect: Rect, r: f32) {
    for s in p.shadow_pop() {
        ui.painter().add(s.as_shape(rect, cr(r)));
    }
}

/// Centered text helper for labels inside a rect.
pub fn label_center(ui: &Ui, rect: Rect, t: Txt) {
    let g = t.galley(ui.ctx());
    let pos = Align2::CENTER_CENTER.anchor_size(rect.center(), g.size()).min - vec2(0.0, mid_shift(t.size));
    ui.painter().galley(pos, g, t.color);
}

pub fn font_px(size: f32) -> egui::FontId {
    font(size, W::Regular)
}

// ---- Form controls (`.af-input`, `.text-input`, `.seg`, `.af-tab`, `.fe-check`) ----

/// Single-line text field: 38 px, line-strong border, accent border plus a
/// 3 px accent-soft ring on focus. Returns the TextEdit response.
pub fn text_input(ui: &mut Ui, p: &Palette, rect: Rect, value: &mut String, hint: &str, id: Id) -> Response {
    text_input_ex(ui, p, rect, value, hint, id, false, false)
}

pub fn text_input_ex(ui: &mut Ui, p: &Palette, rect: Rect, value: &mut String, hint: &str, id: Id, mono: bool, password: bool) -> Response {
    let focused = ui.ctx().memory(|m| m.has_focus(id));
    let f = anim::hover(ui.ctx(), id.with("focus"), focused, 0.15);
    if f > 0.01 {
        ui.painter().rect_filled(rect.expand(3.0), cr(R + 3.0), fade(p.accent_soft, f));
    }
    frame(ui, rect, R, p.bg, mix(p.accent, p.line_strong, f));
    let size = 13.5;
    let fid = font(size, if mono { W::Mono } else { W::Regular });
    let inner = Rect::from_min_max(pos2(rect.left() + 12.0, rect.center().y - 9.0), pos2(rect.right() - 12.0, rect.center().y + 10.0));
    let edit = egui::TextEdit::singleline(value)
        .id(id)
        .frame(false)
        .font(fid.clone())
        .text_color(p.text)
        .password(password)
        .hint_text(egui::RichText::new(hint).color(p.text3).font(fid))
        .margin(egui::Margin::ZERO)
        .desired_width(inner.width());
    ui.put(inner, edit)
}

/// A `textarea`'s look: the stylesheet's, or one of the web UI's
/// inline-styled legacy ones.
#[derive(Clone, Copy)]
pub struct AreaLook {
    pub bg: Color32,
    pub fg: Color32,
    pub border: Color32,
    pub radius: f32,
    pub pad: f32,
    pub size: f32,
    pub lh: f32,
}

impl AreaLook {
    /// `textarea` in styles.css: bg, line-2, radius 10, padding 12, Consolas 12.5 / 18.
    pub fn css(p: &Palette) -> Self {
        Self { bg: p.bg, fg: p.text, border: p.line2, radius: 10.0, pad: 12.0, size: 12.5, lh: 18.0 }
    }
    /// `#export-text`, `#allowlist-text`: #1c1c1c, #dcdcdc, #555 border,
    /// radius 6, padding 10, Consolas 12 / normal (in either theme).
    pub fn legacy_grey() -> Self {
        Self { bg: Color32::from_rgb(28, 28, 28), fg: Color32::from_rgb(220, 220, 220), border: Color32::from_rgb(85, 85, 85), radius: 6.0, pad: 10.0, size: 12.0, lh: 14.05 }
    }
    /// `#export-rules-text`: #101411, #dfe9e2, #34423a border, radius 8,
    /// padding 10, Consolas 12 / normal.
    pub fn legacy_green() -> Self {
        Self { bg: Color32::from_rgb(16, 20, 17), fg: Color32::from_rgb(223, 233, 226), border: Color32::from_rgb(52, 66, 58), radius: 8.0, pad: 10.0, size: 12.0, lh: 14.05 }
    }
}

/// Multi-line editor with the stylesheet's `textarea` look.
pub fn text_area(ui: &mut Ui, p: &Palette, rect: Rect, value: &mut String, hint: &str, id: Id) -> Response {
    text_area_look(ui, p, rect, value, hint, id, AreaLook::css(p))
}

/// Multi-line editor (no focus colour, as the web's textareas).
pub fn text_area_look(ui: &mut Ui, _p: &Palette, rect: Rect, value: &mut String, hint: &str, id: Id, look: AreaLook) -> Response {
    frame(ui, rect, look.radius, look.bg, look.border);
    let inner = rect.shrink(1.0 + look.pad);
    let fid = font(look.size, W::Mono);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    let mut out = None;
    let col = look.fg;
    let mut layouter = move |ui: &Ui, s: &str, w: f32| {
        let mut job = egui::text::LayoutJob::simple(s.to_string(), font(look.size, W::Mono), col, w);
        for sec in job.sections.iter_mut() {
            sec.format.line_height = Some(look.lh);
        }
        ui.fonts(|f| f.layout_job(job))
    };
    egui::ScrollArea::vertical().id_salt(id.with("scroll")).max_height(inner.height()).auto_shrink([false, false]).show(&mut child, |ui| {
        let r = ui.add(
            egui::TextEdit::multiline(value)
                .id(id)
                .frame(false)
                .layouter(&mut layouter)
                .font(fid.clone())
                .text_color(look.fg)
                .hint_text(egui::RichText::new(hint).color(crate::theme::PLACEHOLDER).font(fid.clone()))
                .margin(egui::Margin::ZERO)
                .desired_width(inner.width())
                .desired_rows(((inner.height() / look.lh).floor() as usize).max(1))
                .lock_focus(true),
        );
        out = Some(r);
    });
    out.unwrap()
}

/// `.fe-check`: 16 px rounded checkbox; returns the click response.
pub fn checkbox_at(ui: &Ui, p: &Palette, pos: Pos2, on: bool, id: Id) -> Response {
    let rect = Rect::from_min_size(pos, vec2(16.0, 16.0));
    let resp = hit(ui, rect.expand(3.0), id);
    let t = tween(ui.ctx(), id.with("on"), if on { 1.0 } else { 0.0 }, 0.15, ease);
    if t > 0.01 {
        fill(ui, rect, 4.0, fade(p.accent, t));
    }
    if t < 0.99 {
        ui.painter().rect_stroke(rect.shrink(0.75), cr(4.0), Stroke::new(1.5_f32, fade(p.line_strong, 1.0 - t)), StrokeKind::Inside);
    }
    if on {
        let c = rect.center();
        let pts = vec![c + vec2(-3.6, 0.2), c + vec2(-1.0, 2.8), c + vec2(4.0, -2.6)];
        ui.painter().add(Shape::line(pts, Stroke::new(1.8_f32, fade(p.accent_contrast, t))));
    }
    resp
}

/// `.seg` group: pill buttons, the active one filled with accent. Returns
/// the index clicked this frame.
pub fn seg_tabs(ui: &Ui, p: &Palette, pos: Pos2, labels: &[&str], active: usize, id: Id) -> (Option<usize>, Rect) {
    let mut x = pos.x;
    let mut clicked = None;
    let mut all = Rect::NOTHING;
    for (i, l) in labels.iter().enumerate() {
        let t = txt(l, 13.0, W::Semibold, if i == active { p.accent_contrast } else { p.text2 });
        let w = text_size(ui, &t).x + 24.0;
        let r = Rect::from_min_size(pos2(x, pos.y), vec2(w, 30.0));
        all = all.union(r);
        let resp = hit(ui, r, id.with(i));
        if i == active {
            fill(ui, r, 7.0, p.accent);
        } else if resp.hovered() {
            fill(ui, r, 7.0, p.s2);
        }
        label_center(ui, r, t);
        if resp.clicked() {
            clicked = Some(i);
        }
        x += w + 4.0;
    }
    (clicked, all)
}

/// `.af-tabs`: text tabs with a 2 px accent underline under the active one,
/// a 1 px line under the strip. Returns the index clicked.
pub fn underline_tabs(ui: &Ui, p: &Palette, rect: Rect, labels: &[&str], active: usize, id: Id) -> Option<usize> {
    hline(ui, rect.left(), rect.right(), rect.bottom() - 1.0, p.line);
    let mut x = rect.left() + 18.0;
    let mut clicked = None;
    for (i, l) in labels.iter().enumerate() {
        let on = i == active;
        // `.af-tab` 500, `.af-tab.on` 600.
        let face = |c: Color32| txt(l, 13.5, if on { W::Semibold } else { W::Medium }, c);
        let w = text_size(ui, &face(p.text2)).x + 24.0;
        let r = Rect::from_min_size(pos2(x, rect.bottom() - 38.0), vec2(w, 38.0));
        let resp = hit(ui, r, id.with(i));
        let col = if on || resp.hovered() { p.text } else { p.text2 };
        label_center(ui, if on { r } else { r.translate(vec2(0.0, 1.0)) }, face(col));
        if on {
            let k = tween(ui.ctx(), id.with(("ul", i)), 1.0, 0.28, ease_out);
            let half = (w - 20.0) / 2.0 * k;
            fill(ui, Rect::from_min_max(pos2(r.center().x - half, r.bottom() - 2.0), pos2(r.center().x + half, r.bottom())), 2.0, p.accent);
        }
        if resp.clicked() {
            clicked = Some(i);
        }
        x += w + 4.0;
    }
    clicked
}

/// A dropdown face (`.af-select` / value button with caret). The caller
/// opens `app.open_menu(resp.rect, ...)` on click.
pub fn select_at(ui: &Ui, p: &Palette, rect: Rect, value: &str, id: Id) -> Response {
    let resp = hit(ui, rect, id);
    let h = anim::hover(ui.ctx(), id, resp.hovered(), 0.15);
    frame(ui, rect, R, mix(p.s2, p.bg, h * 0.5), mix(p.line2, p.line_strong, h));
    text_clip(ui, rect.left() + 12.0, rect.center().y, rect.width() - 40.0, txt(value, 13.5, W::Regular, p.text));
    icons::paint(ui, "caret", Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), vec2(10.0, 6.0)), p.text2);
    resp
}

/// Square icon button (`.icon-chip`, row actions such as delete / edit).
pub fn icon_button(ui: &Ui, p: &Palette, rect: Rect, icon_name: &str, color: Color32, id: Id) -> Response {
    let resp = hit(ui, rect, id);
    let h = anim::hover(ui.ctx(), id, resp.hovered(), 0.15);
    fill(ui, rect, R, fade(p.s2, h));
    icon(ui, icon_name, rect.center(), (rect.height() * 0.5).min(18.0), mix(p.text, color, h));
    resp
}

/// A small status chip (`.af-chip`, tags): returns its width.
pub fn tag_at(ui: &Ui, pos: Pos2, text: &str, bg: Color32, fg: Color32) -> f32 {
    let t = txt(text, 11.0, W::Semibold, fg);
    let w = text_size(ui, &t).x + 14.0;
    let r = Rect::from_min_size(pos, vec2(w, 18.0));
    fill(ui, r, 9.0, bg);
    label_center(ui, r, t);
    w
}

/// Simple indeterminate spinner (`.spin`), 16 px by default.
pub fn spinner(ui: &Ui, center: Pos2, r: f32, color: Color32) {
    let t = ui.ctx().input(|i| i.time) as f32;
    let a0 = t * 6.0;
    let pts: Vec<Pos2> = (0..=20).map(|i| {
        let a = a0 + i as f32 / 20.0 * 4.4;
        center + vec2(a.cos(), a.sin()) * r
    }).collect();
    ui.painter().add(Shape::line(pts, Stroke::new(2.0_f32, color)));
    crate::anim::frame(ui.ctx());
}
