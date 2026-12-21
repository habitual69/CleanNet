//! The notification-area icon and its menu (same items as the Tauri build).
//! Menu clicks arrive on the UI thread's message loop; they are forwarded to
//! the app as `TrayCmd`s, and "Open" restores the window directly so it works
//! while the window is hidden and not drawing frames.

use crate::backend::Msg;
use cleannet::blocker;
use cleannet::system::{self, shield_active, tray_signature, tray_tooltip, TraySignature};
use eframe::egui;
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use tray_icon::menu::{CheckMenuItem, Icon as MenuIcon, IconMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Clone, Debug)]
pub enum TrayCmd {
    Screen(String),
    Protection(bool),
    AdBlock(bool),
    SystemProxy(bool),
    Quit,
}

pub struct Tray {
    icon: TrayIcon,
    last: Option<TraySignature>,
}

fn icon(active: bool) -> Option<Icon> {
    let (rgba, w, h) = system::tray_icon_rgba(active)?;
    Icon::from_rgba(rgba, w, h).ok()
}

fn dot(active: bool) -> Option<MenuIcon> {
    let (rgba, w, h) = system::status_indicator_rgba(active);
    MenuIcon::from_rgba(rgba, w, h).ok()
}

fn menu(status: &blocker::Status) -> Option<Menu> {
    let green = shield_active(status);
    let tunnel = system::tunnel_active(status);
    let adblock = system::ad_blocking_active(status);
    let m = Menu::new();
    let protection = IconMenuItem::with_id(
        "protection-status",
        if green { "Protection active" } else { "Protection is off" },
        false,
        icon(green).and_then(|_| {
            let (rgba, w, h) = system::tray_icon_rgba(green)?;
            MenuIcon::from_rgba(rgba, w, h).ok()
        }),
        None,
    );
    let tunnel_item = IconMenuItem::with_id(
        "tunnel-status",
        if tunnel { format!("Tunnel active - 127.0.0.1:{}", status.port) } else { "Tunnel stopped".to_string() },
        false,
        dot(tunnel),
        None,
    );
    let ad_item = IconMenuItem::with_id(
        "adblock-status",
        if adblock { "Ad blocking on" } else { "Ad blocking off" },
        false,
        dot(adblock),
        None,
    );
    let item = |id: &str, label: &str| MenuItem::with_id(id, label, true, None);
    let show = item("show", "Open CleanNet");
    let open_protection = item("protection", "Protection");
    let statistics = item("statistics", "Statistics");
    let apps = item("apps", "App management");
    let editor = item("filter-editor", "Filter editor");
    let settings = item("settings", "Settings");
    let toggle = item("toggle-protection", if status.running { "Turn protection off" } else { "Turn protection on" });
    let toggle_ad = CheckMenuItem::with_id("toggle-adblock", "Ad blocking", true, status.ad_blocking, None);
    let toggle_proxy = CheckMenuItem::with_id("toggle-system-proxy", "System proxy", status.running, status.system_proxy, None);
    let about = item("about", "About CleanNet");
    let quit = item("quit", "Quit CleanNet");
    let (s1, s2, s3) = (PredefinedMenuItem::separator(), PredefinedMenuItem::separator(), PredefinedMenuItem::separator());
    m.append_items(&[
        &protection,
        &tunnel_item,
        &ad_item,
        &s1,
        &show,
        &open_protection,
        &statistics,
        &apps,
        &editor,
        &settings,
        &s2,
        &toggle,
        &toggle_ad,
        &toggle_proxy,
        &s3,
        &about,
        &quit,
    ])
    .ok()?;
    Some(m)
}

impl Tray {
    /// Create the tray icon. Must run on the thread that owns the window's
    /// message loop (eframe's main thread).
    pub fn create(ctx: &egui::Context, tx: Sender<Msg>) -> Option<Tray> {
        let status = blocker::status();
        let built = TrayIconBuilder::new()
            .with_icon(icon(shield_active(&status))?)
            .with_menu(Box::new(menu(&status)?))
            .with_tooltip(tray_tooltip(&status))
            .with_menu_on_left_click(false)
            .build()
            .ok()?;
        let sender = Mutex::new(tx.clone());
        let c = ctx.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            let id = e.id().0.as_str();
            let st = blocker::status();
            let cmd = match id {
                "show" => {
                    crate::win::show_window();
                    None
                }
                "protection" | "statistics" | "apps" | "filter-editor" | "settings" => {
                    crate::win::show_window();
                    Some(TrayCmd::Screen(id.to_string()))
                }
                "about" => {
                    crate::win::show_window();
                    Some(TrayCmd::Screen("settings/about".into()))
                }
                "toggle-protection" => Some(TrayCmd::Protection(!st.running)),
                "toggle-adblock" => Some(TrayCmd::AdBlock(!st.ad_blocking)),
                "toggle-system-proxy" if st.running => Some(TrayCmd::SystemProxy(!st.system_proxy)),
                "quit" => Some(TrayCmd::Quit),
                _ => None,
            };
            crate::trace(format!("tray menu event id={id} running={} -> {cmd:?}", st.running));
            if let (Some(cmd), Ok(tx)) = (cmd, sender.lock()) {
                let _ = tx.send(Msg::Tray(cmd));
            }
            c.request_repaint();
            crate::win::wake();
        })));
        let c = ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                crate::win::show_window();
                c.request_repaint();
            }
        }));
        Some(Tray { icon: built, last: Some(tray_signature(&status)) })
    }

    /// Rebuild the menu and icon when protection state changes.
    pub fn refresh(&mut self, status: &blocker::Status) {
        let sig = tray_signature(status);
        if self.last == Some(sig) {
            return;
        }
        self.last = Some(sig);
        crate::trace(format!("tray menu rebuilt running={} port={}", status.running, status.port));
        if let Some(m) = menu(status) {
            self.icon.set_menu(Some(Box::new(m)));
        }
        let _ = self.icon.set_icon(icon(shield_active(status)));
        let _ = self.icon.set_tooltip(Some(tray_tooltip(status)));
    }
}
