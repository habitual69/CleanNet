//! Parental control: blocked websites/apps/games, categories, recreation
//! time and the "Add" pickers. Lives under dns_parental so it shares that
//! screen's rows, dialogs and password gate.

use super::*;
use crate::catalog::{self, CATEGORIES, SERVICES};
use crate::state::{ParentalItem, RecreationDay};

#[derive(Default)]
struct PickSt {
    query: String,
    focus: bool,
}

thread_local! {
    static PICK: RefCell<PickSt> = RefCell::new(PickSt::default());
}

fn pick<R>(f: impl FnOnce(&mut PickSt) -> R) -> R {
    PICK.with(|s| f(&mut s.borrow_mut()))
}

#[derive(Clone, Copy, PartialEq)]
enum Kind2 {
    Service,
    Category,
}

fn items(app: &App, kind: Kind2) -> &Vec<ParentalItem> {
    match kind {
        Kind2::Service => &app.s.parental.services,
        Kind2::Category => &app.s.parental.categories,
    }
}

fn items_mut(app: &mut App, kind: Kind2) -> &mut Vec<ParentalItem> {
    match kind {
        Kind2::Service => &mut app.s.parental.services,
        Kind2::Category => &mut app.s.parental.categories,
    }
}

/// (name, description, tile colour) of a catalogue entry.
fn describe(kind: Kind2, id: &str) -> Option<(&'static str, &'static str, Color32)> {
    match kind {
        Kind2::Service => catalog::service(id).map(|s| {
            let c = s.color;
            (s.name, "", Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8))
        }),
        Kind2::Category => catalog::category(id).map(|c| (c.name, c.desc, Color32::TRANSPARENT)),
    }
}

/// The service's initial on its brand colour, or a category glyph.
fn tile(ui: &Ui, p: &Palette, rect: Rect, kind: Kind2, id: &str, name: &str, color: Color32) {
    match kind {
        Kind2::Service => {
            if crate::brands::paint(ui, id, rect, color, p.line2) {
                return;
            }
            fill(ui, rect, 8.0, color);
            let ink = crate::brands::ink_on(color);
            let initial: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
            crate::widgets::label_center(ui, rect, txt(&initial, 15.0, W::Bold, ink));
        }
        Kind2::Category => {
            fill(ui, rect, 8.0, p.accent_soft);
            icon(ui, "parental", rect.center(), 18.0, p.accent_text);
        }
    }
}

/// Add an entry (Parental control turns on with it).
fn add_item(app: &mut App, kind: Kind2, id: &'static str) {
    if items(app, kind).iter().any(|i| i.id == id) {
        return;
    }
    items_mut(app, kind).push(ParentalItem { id: id.to_string(), recreation: false });
    app.s.set_module("parental", true);
    app.persist();
    app.push_flags();
    app.configure();
    if let Some((name, _, _)) = describe(kind, id) {
        app.notify(format!("Blocked: {name}"));
    }
}

/// `Websites, apps & games` and `Categories`: the blocked entries with
/// their recreation switch, and the Add link.
fn blocked_list(app: &mut App, page: &mut Page, kind: Kind2) {
    migrate_legacy_password(app);
    page.row_gap = 6.0;
    let (title, sub, add_label, dialog) = match kind {
        Kind2::Service => ("Websites, apps & games", "Restrict access to specific websites, apps and games", "+ Add a website, app or game", "Add a website, app or game"),
        Kind2::Category => ("Categories", "Restrict access to whole categories of websites and apps", "+ Add a category", "Add a category"),
    };
    sub_header(app, page, title, sub);
    page.y += 4.0;
    let at = pos2(page.x, page.y);
    let (add, _) = link_row(page, at, add_label, 14.0);
    page.y += 20.3 + 12.0;
    let list = items(app, kind).clone();
    let mut remove: Option<String> = None;
    let mut toggle: Option<String> = None;
    if list.is_empty() {
        list_empty(page);
    }
    for item in &list {
        let Some((name, desc, color)) = describe(kind, &item.id) else { continue };
        let (t, r) = item_row(page, kind, &item.id, name, desc, color, item.recreation);
        if t {
            toggle = Some(item.id.clone());
        }
        if r {
            remove = Some(item.id.clone());
        }
    }
    if !list.is_empty() {
        page.hint("Turn on Recreation to let an entry through during recreation time (set it on the Parental control page).");
    }
    if kind == Kind2::Category {
        page.hint("Adult websites and gambling have their own switches on the Parental control page. Categories block the services listed under them plus other known domains; Piracy uses the HaGeZi Anti-Piracy list, downloaded and refreshed automatically.");
    }
    if add {
        with_password(app, move |app| {
            pick(|s| {
                s.query.clear();
                s.focus = true;
            });
            app.custom_dialog(dialog, 560.0, if kind == Kind2::Service { draw_pick_service } else { draw_pick_category });
        });
    }
    if let Some(id) = toggle {
        with_password(app, move |app| {
            if let Some(it) = items_mut(app, kind).iter_mut().find(|i| i.id == id) {
                it.recreation = !it.recreation;
            }
            app.persist();
            app.configure();
        });
    }
    if let Some(id) = remove {
        with_password(app, move |app| {
            items_mut(app, kind).retain(|i| i.id != id);
            app.persist();
            app.configure();
        });
    }
}

/// One blocked entry: tile, name, description, Recreation switch, delete.
/// Returns (recreation toggled, delete clicked).
#[allow(clippy::too_many_arguments)]
fn item_row(page: &mut Page, kind: Kind2, id: &str, name: &str, desc: &str, color: Color32, recreation: bool) -> (bool, bool) {
    let p = page.p;
    let ctx = page.ui.ctx().clone();
    let right_w = 150.0;
    let text_w = (page.w - 17.0 - 34.0 - 14.0 - right_w - 17.0).max(80.0);
    let desc_g = (!desc.is_empty()).then(|| txt(desc, 12.5, W::Regular, p.text2).wrap(text_w).lh(18.0).galley(&ctx));
    let text_h = 20.0 + desc_g.as_ref().map(|g| 2.0 + g.size().y).unwrap_or(0.0);
    let h = (text_h + 26.0).max(60.0);
    let rect = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, h));
    frame(page.ui, rect, 8.0, p.s2, p.line2);
    let tr = Rect::from_min_size(pos2(rect.left() + 17.0, rect.center().y - 17.0), vec2(34.0, 34.0));
    tile(page.ui, &p, tr, kind, id, name, color);
    let tx = tr.right() + 14.0;
    let mut ty = rect.center().y - text_h / 2.0;
    text_mid(page.ui, tx, ty + 10.0, txt(name, 14.0, W::Semibold, p.text));
    ty += 22.0;
    if let Some(g) = desc_g {
        page.ui.painter().galley(pos2(tx, ty), g, p.text2);
    }
    let cy = rect.center().y;
    let del_r = Rect::from_min_size(pos2(rect.right() - 17.0 - 24.0, cy - 12.0), vec2(24.0, 24.0));
    let sw_pos = pos2(del_r.left() - 18.0 - 38.0, cy - 11.0);
    let label = txt("Recreation", 12.5, W::Regular, p.text2);
    let lw = text_size(page.ui, &label).x;
    text_mid(page.ui, sw_pos.x - 10.0 - lw, cy, label);
    let rid = Id::new(("parental-item", id));
    let toggled = switch_at(page.ui, &p, sw_pos, recreation, rid.with("rec")).clicked();
    let removed = del_button(page.ui, &p, del_r, rid.with("del"));
    page.y += h + page.row_gap;
    (toggled, removed)
}

fn draw_pick_service(app: &mut App, ui: &mut Ui) {
    draw_pick(app, ui, Kind2::Service);
}

fn draw_pick_category(app: &mut App, ui: &mut Ui) {
    draw_pick(app, ui, Kind2::Category);
}

/// The picker: search, then every catalogue entry with Add / Added.
fn draw_pick(app: &mut App, ui: &mut Ui, kind: Kind2) {
    let (mut q, focus) = pick(|s| (std::mem::take(&mut s.query), std::mem::take(&mut s.focus)));
    let mut page = dialog_page(app, ui, "parental-pick");
    let p = page.p;
    let rect = page.rect(40.0);
    let r = text_input_ex(page.ui, &p, rect, &mut q, "Search", page.id.with("pick-q"), false, false);
    if focus {
        r.request_focus();
    }
    page.y += 40.0 + 12.0;
    let ql = q.trim().to_lowercase();
    let entries: Vec<(&'static str, &'static str, &'static str, Color32)> = match kind {
        Kind2::Service => SERVICES.iter().map(|s| (s.id, s.name, "", describe(kind, s.id).map(|d| d.2).unwrap_or_default())).collect(),
        Kind2::Category => CATEGORIES.iter().map(|c| (c.id, c.name, c.desc, Color32::TRANSPARENT)).collect(),
    };
    let shown: Vec<_> = entries.into_iter().filter(|(_, n, d, _)| ql.is_empty() || n.to_lowercase().contains(&ql) || d.to_lowercase().contains(&ql)).collect();
    let added: Vec<String> = items(app, kind).iter().map(|i| i.id.clone()).collect();
    let list_h = 420.0;
    let area = Rect::from_min_size(pos2(page.x, page.y), vec2(page.w, list_h));
    frame(page.ui, area, 8.0, p.s2, p.line2);
    let mut add: Option<&'static str> = None;
    let mut c = page.ui.new_child(egui::UiBuilder::new().max_rect(area.shrink(1.0)).layout(egui::Layout::top_down(egui::Align::Min)));
    c.set_clip_rect(area.shrink(1.0).intersect(page.ui.clip_rect()));
    let ctx = c.ctx().clone();
    egui::ScrollArea::vertical().id_salt(("parental-pick", kind == Kind2::Service)).auto_shrink([false, false]).show(&mut c, |ui| {
        let w = ui.available_width();
        if shown.is_empty() {
            let (r, _) = ui.allocate_exact_size(vec2(w, 60.0), Sense::hover());
            crate::widgets::label_center(ui, r, txt("Nothing matches your search", 13.5, W::Regular, p.text2));
        }
        for (id, name, desc, color) in &shown {
            let text_w = w - 16.0 - 32.0 - 12.0 - 96.0;
            let dg = (!desc.is_empty()).then(|| txt(desc, 12.5, W::Regular, p.text2).wrap(text_w).lh(18.0).galley(&ctx));
            let rh = (20.0 + dg.as_ref().map(|g| 2.0 + g.size().y).unwrap_or(0.0) + 20.0).max(52.0);
            let (r, _) = ui.allocate_exact_size(vec2(w, rh), Sense::hover());
            hline(ui, r.left(), r.right(), r.bottom() - 0.5, p.line);
            let tr = Rect::from_min_size(pos2(r.left() + 16.0, r.center().y - 16.0), vec2(32.0, 32.0));
            tile(ui, &p, tr, kind, id, name, *color);
            let tx = tr.right() + 12.0;
            let text_h = 20.0 + dg.as_ref().map(|g| 2.0 + g.size().y).unwrap_or(0.0);
            let ty = r.center().y - text_h / 2.0;
            text_mid(ui, tx, ty + 10.0, txt(name, 14.0, W::Semibold, p.text));
            if let Some(g) = dg {
                ui.painter().galley(pos2(tx, ty + 22.0), g, p.text2);
            }
            let b = Rect::from_min_size(pos2(r.right() - 16.0 - 76.0, r.center().y - 16.0), vec2(76.0, 32.0));
            if added.iter().any(|a| a == id) {
                frame(ui, b, 8.0, Color32::TRANSPARENT, p.accent_line);
                let lt = txt("Added", 13.0, W::Regular, p.accent_text);
                let lw = text_size(ui, &lt).x;
                let x0 = b.center().x - (lw + 21.0) / 2.0;
                icon(ui, "check", pos2(x0 + 7.5, b.center().y), 15.0, p.accent_text);
                text_mid(ui, x0 + 21.0, b.center().y, lt);
            } else if button_at(ui, &p, b, "Add", None, Kind::Primary, true, Id::new(("pick-add", *id))).clicked() {
                add = Some(id);
            }
        }
    });
    page.y += list_h;
    let act = page.actions(&[("Done", Kind::Primary)]);
    page.finish();
    pick(|s| s.query = q);
    if let Some(id) = add {
        add_item(app, kind, id);
    }
    if act.is_some() {
        app.close_modal();
    }
}

pub fn services(app: &mut App, page: &mut Page) {
    blocked_list(app, page, Kind2::Service);
}

pub fn categories(app: &mut App, page: &mut Page) {
    blocked_list(app, page, Kind2::Category);
}

const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

fn hhmm(minutes: u16) -> String {
    if minutes >= 24 * 60 {
        "24:00".to_string()
    } else {
        format!("{:02}:{:02}", minutes / 60, minutes % 60)
    }
}

/// `‹ 18:00 ›`: returns -1, 0 or +1.
fn stepper(ui: &Ui, p: &Palette, pos: Pos2, value: u16, id: Id) -> i32 {
    let r = Rect::from_min_size(pos, vec2(118.0, 32.0));
    frame(ui, r, 8.0, p.bg, p.line2);
    let minus = Rect::from_min_size(r.min, vec2(30.0, 32.0));
    let plus = Rect::from_min_size(pos2(r.right() - 30.0, r.top()), vec2(30.0, 32.0));
    let mut out = 0;
    for (rect, glyph, d, salt) in [(minus, "−", -1, "m"), (plus, "+", 1, "p")] {
        let resp = hit(ui, rect, id.with(salt));
        let h = anim::hover(ui.ctx(), id.with(salt), resp.hovered(), 0.15);
        crate::widgets::label_center(ui, rect, txt(glyph, 16.0, W::Regular, mix(p.text, p.text2, h)));
        if resp.clicked() {
            out = d;
        }
    }
    crate::widgets::label_center(ui, r, txt(&hhmm(value), 14.0, W::Semibold, p.text));
    out
}

/// `Recreation time`: a window per weekday when entries marked Recreation
/// are let through.
pub fn recreation(app: &mut App, page: &mut Page) {
    migrate_legacy_password(app);
    page.row_gap = 6.0;
    sub_header(app, page, "Recreation time", "Set a time for each day when the websites, apps and categories marked Recreation are not blocked");
    let mut days = app.s.parental.recreation.clone();
    days.resize(7, RecreationDay::default());
    let marked = app.s.parental.services.iter().chain(app.s.parental.categories.iter()).filter(|i| i.recreation).count();
    let p = page.p;
    let mut change: Option<(usize, RecreationDay)> = None;
    for (i, day) in days.iter().enumerate() {
        let rect = page.rect(60.0);
        frame(page.ui, rect, 8.0, p.s2, p.line2);
        let cy = rect.center().y;
        text_mid(page.ui, rect.left() + 17.0, cy, txt(DAYS[i], 14.0, W::Semibold, p.text));
        let id = Id::new(("recreation-day", i));
        let sw = switch_at(page.ui, &p, pos2(rect.right() - 17.0 - 38.0, cy - 11.0), day.on, id.with("on"));
        if sw.clicked() {
            change = Some((i, RecreationDay { on: !day.on, ..day.clone() }));
        }
        if day.on {
            let x_end = rect.right() - 17.0 - 38.0 - 24.0 - 118.0;
            let x_start = x_end - 30.0 - 118.0;
            let ds = stepper(page.ui, &p, pos2(x_start, cy - 16.0), day.start, id.with("start"));
            crate::widgets::label_center(page.ui, Rect::from_min_size(pos2(x_start + 118.0, cy - 10.0), vec2(30.0, 20.0)), txt("to", 13.0, W::Regular, p.text2));
            let de = stepper(page.ui, &p, pos2(x_end, cy - 16.0), day.end, id.with("end"));
            if ds != 0 || de != 0 {
                let mut d = day.clone();
                if ds != 0 {
                    d.start = (d.start as i32 + ds * 30).clamp(0, 24 * 60 - 30) as u16;
                    d.end = d.end.max(d.start + 30);
                }
                if de != 0 {
                    d.end = (d.end as i32 + de * 30).clamp(30, 24 * 60) as u16;
                    d.start = d.start.min(d.end - 30);
                }
                change = Some((i, d));
            }
        } else {
            let t = txt("Blocked all day", 13.0, W::Regular, p.text3);
            let w = text_size(page.ui, &t).x;
            text_mid(page.ui, rect.right() - 17.0 - 38.0 - 24.0 - w, cy, t);
        }
        page.y += 60.0 + page.row_gap;
    }
    page.hint(&if marked == 0 {
        "Nothing is marked Recreation yet. Open Websites, apps & games or Categories and turn on Recreation for the entries that may be used in these windows.".to_string()
    } else {
        format!("{marked} blocked {} marked Recreation. Adult websites, gambling and bypass blocking are never lifted.", if marked == 1 { "entry is" } else { "entries are" })
    });
    if let Some((i, d)) = change {
        with_password(app, move |app| {
            app.s.parental.recreation.resize(7, RecreationDay::default());
            app.s.parental.recreation[i] = d.clone();
            app.persist();
            app.configure();
        });
    }
}
