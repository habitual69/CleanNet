//! Protection, Settings, Tools and Tracking (`renderProtection`,
//! `renderSettings`, `renderTools`, `renderTracking`).

use crate::anim::{self, ease_spring};
use crate::app::App;
use crate::theme::{fade, mix, txt, W};
use crate::widgets::{button_at, card, chevron, fill, frame, hit, icon, switch_at, text_at, vline, Kind, Page, RowSpec, Trailing};
use eframe::egui::{pos2, vec2, Rect};

const CARDS: [(&str, &str, &str, &str, &str); 7] = [
    ("tracking", "Tracking protection", "Protects your online activity and personal data from web trackers.", "eyeoff", "protection/tracking"),
    ("ads", "Ad blocking", "Blocks unwanted ads like popups, banners and video ads.", "adblock", "protection/adblocking"),
    ("dns", "DNS protection", "Protects you from ads, trackers, and threats at the DNS level.", "dns", "protection/dns"),
    ("annoyance", "Annoyance blocking", "Blocks elements such as cookie notices or in-page popups.", "annoy", "protection/annoyances"),
    ("parental", "Parental control", "Blocks access to undesirable content for selected users.", "parental", "protection/parental"),
    ("browsing", "Browsing security", "Blocks requests to malicious and phishing websites.", "globe", "protection/browsing"),
    ("extensions", "Extensions", "Allows userscripts and userstyles to extend CleanNet functionality and improve your web experience.", "code", "protection/extensions"),
];

pub fn protection(app: &mut App, page: &mut Page) {
    let p = page.p;
    page.title("Protection");
    page.subtitle("Choose what CleanNet blocks. Open a module for its settings.");
    page.gap(10.0);

    // HTTPS banner (httpsBannerHtml).
    if !app.s.network.https_filtering {
        let r = page.row(
            RowSpec::new("HTTPS filtering is off. Enable it for the best ad blocking quality")
                .desc("Most modern websites and trackers use HTTPS. Turn on HTTPS filtering to block them.")
                .trailing(Trailing::Button("Enable")),
        );
        if r.toggled() {
            app.s.network.https_filtering = true;
            app.persist();
            app.configure();
        }
        page.gap(4.0);
    } else if app.s.network.https_decrypt && app.ca_info.as_ref().is_some_and(|c| !c.installed) {
        let r = page.row(
            RowSpec::new("Install CleanNet Personal CA for full HTTPS decryption")
                .desc("Domain-level HTTPS blocking is active. Install the local certificate to also filter HTTPS URLs, query parameters, privacy headers, and downloads.")
                .trailing(Trailing::Button("Set up certificate")),
        );
        if r.toggled() {
            app.go("settings/network/https");
        }
        page.gap(4.0);
    }

    // Shield card.
    let x = page.x;
    let w = page.w;
    let sc = Rect::from_min_size(pos2(x, page.y), vec2(w, 96.0));
    card(page.ui, &p, sc);
    let art = Rect::from_min_size(pos2(sc.left() + 19.0, sc.center().y - 28.0), vec2(56.0, 56.0));
    fill(page.ui, art, 12.0, p.accent_soft);
    crate::icons::paint(page.ui, "browser-art", Rect::from_center_size(art.center() + vec2(-3.0, -2.0), vec2(34.0, 34.0)), p.accent_text);
    let badge = Rect::from_min_size(pos2(art.left() + 34.0, art.top() + 34.0), vec2(16.0, 16.0));
    page.ui.painter().circle_filled(badge.center(), 8.0, p.s1);
    icon(page.ui, "shield", badge.center(), 12.0, p.accent_text);
    vline(page.ui, art.right() + 8.5, sc.top() + 20.0, sc.bottom() - 20.0, p.line);
    let more = Rect::from_min_size(pos2(sc.right() - 19.0 - 34.0, sc.center().y - 17.0), vec2(34.0, 34.0));
    let bw = crate::widgets::button_width(page.ui, "Install Extension", Some("download"), 13.5);
    let install = Rect::from_min_size(pos2(more.left() - 18.0 - bw, sc.center().y - 18.0), vec2(bw, 36.0));
    let bx = art.right() + 18.0;
    let body_w = install.left() - 18.0 - bx;
    text_at(page.ui, pos2(bx, sc.top() + 17.0), txt("CleanNet Shield for your browser", 15.0, W::Heading, p.text).lh(20.0));
    text_at(
        page.ui,
        pos2(bx, sc.top() + 43.0),
        txt("Install the companion extension to block ads in Chrome, Edge or Firefox and cancel executable downloads.", 12.5, W::Regular, p.text2).wrap(body_w).lh(18.0),
    );
    let id = page.next_id("install");
    if button_at(page.ui, &p, install, "Install Extension", Some("download"), Kind::Primary, true, id).clicked() {
        let ctx = page.ui.ctx().clone();
        app.backend.spawn(&ctx, || cleannet::system::install_extension("chrome".into(), true), |app, r| {
            let msg = match r {
                Ok(m) => m,
                Err(e) => e,
            };
            let _ = app.backend.tx.send(crate::backend::Msg::Toast(msg));
        });
    }
    let mid = page.next_id("shield-more");
    let mr = hit(page.ui, more, mid);
    let mh = anim::hover(page.ui.ctx(), mid, mr.hovered(), 0.15);
    fill(page.ui, more, 8.0, fade(p.s2, mh));
    chevron(page.ui, more.center(), mix(p.text, p.text2, mh), mh);
    if mr.clicked() {
        super::protection::open_assistant(app);
    }
    page.y = sc.bottom() + 22.0;

    // Module cards, two columns.
    let cw = (w - 10.0) / 2.0;
    let mut y = page.y;
    for pair in CARDS.chunks(2) {
        let mut row_h: f32 = 92.0;
        let desc_w = cw - 2.0 - 16.0 - 40.0 - 32.0 - 16.0 - 38.0 - 16.0;
        for c in pair {
            let g = txt(c.2, 12.5, W::Regular, p.text2).wrap(desc_w).lh(18.0).galley(page.ui.ctx());
            row_h = row_h.max(g.size().y + 20.0 + 5.0 + 30.0);
        }
        for (i, c) in pair.iter().enumerate() {
            let r = Rect::from_min_size(pos2(x + i as f32 * (cw + 10.0), y), vec2(cw, row_h));
            let id = page.next_id(c.0);
            let on = app.s.module_on(c.0);
            let resp = hit(page.ui, r, id);
            let h = anim::hover(page.ui.ctx(), id, resp.hovered(), 0.15);
            frame(page.ui, r, 12.0, mix(p.s2, p.s1, h), mix(p.line2, p.line, h));
            let tile = Rect::from_min_size(pos2(r.left() + 17.0, r.center().y - 20.0), vec2(40.0, 40.0));
            let (tbg, tfg) = if on { (p.accent_soft, p.accent_text) } else { (p.s2, p.text3) };
            fill(page.ui, tile, 10.0, tbg);
            icon(page.ui, c.3, tile.center(), 21.0 * (1.0 + 0.08 * ease_spring(h)), tfg);
            let tx = r.left() + 73.0;
            let tw = r.right() - 17.0 - 38.0 - 16.0 - tx;
            let g = txt(c.2, 12.5, W::Regular, p.text2).wrap(tw).lh(18.0).galley(page.ui.ctx());
            let block = 20.0 + 5.0 + g.size().y;
            let ty = r.center().y - block / 2.0;
            text_at(page.ui, pos2(tx, ty), txt(c.1, 15.0, W::Heading, p.text).lh(20.0));
            page.ui.painter().galley(pos2(tx, ty + 25.0), g, p.text2);
            let sw = switch_at(page.ui, &p, pos2(r.right() - 17.0 - 38.0, r.center().y - 11.0), on, id.with("sw"));
            if sw.clicked() {
                super::dns_parental::toggle_module(app, c.0);
            } else if resp.clicked() {
                app.go(c.4);
            }
        }
        y += row_h + 10.0;
    }
    page.y = y - 10.0;
}

fn settings_row(app: &mut App, page: &mut Page, screen: &str, icon_name: &str, title: &str, desc: &str) {
    let r = page.row(RowSpec::new(title).desc(desc).icon(icon_name, false).trailing(Trailing::Chevron).clickable());
    if r.clicked() {
        app.go(screen);
    }
}

pub fn settings(app: &mut App, page: &mut Page) {
    page.row_gap = 10.0;
    page.title("Settings");
    page.subtitle("Appearance, app behaviour and desktop integration.");
    settings_row(app, page, "settings/app", "gear", "App settings", "Theme, accent color, startup and maintenance");
    settings_row(app, page, "settings/support", "chat", "Support", "Diagnostics, local data and documentation");
    settings_row(app, page, "settings/about", "info", "About", "App info and legal documents");
    page.section("Desktop");
    let ctx = page.ui.ctx().clone();
    let r = page.row(RowSpec::new("Start menu shortcut").desc("Add CleanNet to the Windows Start menu and taskbar search").icon("download", false).trailing(Trailing::Chevron).clickable());
    if r.clicked() {
        app.backend.call(cleannet::system::create_start_menu_shortcut, |app, r| {
            let _ = app.backend.tx.send(crate::backend::Msg::Toast(r.unwrap_or_else(|e| e)));
        });
    }
    let r = page.row(
        RowSpec::new("Pin to taskbar")
            .desc("Creates the Start menu shortcut and asks Windows to pin CleanNet to the taskbar")
            .icon("pin", false)
            .trailing(Trailing::Chevron)
            .clickable(),
    );
    if r.clicked() {
        app.backend.call(cleannet::system::pin_to_taskbar, |app, r| {
            let _ = app.backend.tx.send(crate::backend::Msg::Toast(r.unwrap_or_else(|e| e)));
        });
    }
    let r = page.row(
        RowSpec::new("Quit CleanNet")
            .desc("Closing the window keeps filtering in the background; quit here to stop it")
            .icon("power", false)
            .trailing(Trailing::Chevron)
            .clickable(),
    );
    if r.clicked() {
        app.quit(&ctx);
    }
    page.hint("CleanNet keeps the local proxy and system protection running when its window is minimized or closed. The loopback proxy works alongside VPN clients that route normal TCP traffic; a VPN that replaces the Windows proxy or only filters inside its own tunnel may bypass it.");
}

pub fn tools(app: &mut App, page: &mut Page) {
    page.row_gap = 10.0;
    page.title("Tools");
    page.subtitle("Statistics, app management, filters and updates.");
    settings_row(app, page, "statistics", "stats", "Statistics", "Traffic counters by app category and top blocked domains");
    settings_row(app, page, "apps", "grid", "App management", "Apps seen by the local proxy and their counters");
    settings_row(app, page, "filter-editor", "code", "Filter Editor", "Manage filters, user rules and subscriptions");
    settings_row(app, page, "updates", "refresh", "Updates", "Refresh downloaded filter subscriptions");
    settings_row(app, page, "settings/support", "chat", "Support", "Diagnostics, documentation and troubleshooting");
}
