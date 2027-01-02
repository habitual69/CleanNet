//! CleanNet's desktop window (egui). The engine is the `cleannet` library;
//! this binary is its only front end.
#![windows_subsystem = "windows"]

/// Diagnostic trace, written only when CLEANNET_TRACE names a file.
pub fn trace(msg: impl AsRef<str>) {
    use std::io::Write;
    static FILE: std::sync::OnceLock<Option<std::sync::Mutex<std::fs::File>>> = std::sync::OnceLock::new();
    let file = FILE.get_or_init(|| {
        let path = std::env::var_os("CLEANNET_TRACE")?;
        std::fs::OpenOptions::new().create(true).append(true).open(path).ok().map(std::sync::Mutex::new)
    });
    if let Some(Ok(mut f)) = file.as_ref().map(|m| m.lock()) {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let _ = writeln!(f, "{t} {}", msg.as_ref());
    }
}

// The interface modules live in src/ui/; `#[path]` keeps them at the crate
// root so their `crate::app`, `crate::theme`, ... paths stay short.
#[path = "ui/anim.rs"]
mod anim;
#[path = "ui/app.rs"]
mod app;
#[path = "ui/backend.rs"]
mod backend;
#[path = "ui/catalog.rs"]
mod catalog;
#[path = "ui/brands.rs"]
mod brands;
#[path = "ui/data.rs"]
mod data;
#[path = "ui/filedlg.rs"]
mod filedlg;
#[path = "ui/icons.rs"]
mod icons;
#[path = "ui/screens/mod.rs"]
mod screens;
#[path = "ui/shell.rs"]
mod shell;
#[path = "ui/state.rs"]
mod state;
#[path = "ui/theme.rs"]
mod theme;
#[path = "ui/tray.rs"]
mod tray;
#[path = "ui/widgets.rs"]
mod widgets;
#[path = "ui/win.rs"]
mod win;

use app::{App, Launch};
use eframe::egui;
use std::path::PathBuf;

fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

/// `--click x,y` / `--type text` / `--key Name`, in command-line order.
fn parse_steps(args: &[String]) -> Vec<app::Step> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < args.len() {
        let v = &args[i + 1];
        match args[i].as_str() {
            "--click" => {
                if let Some((x, y)) = v.split_once(',') {
                    if let (Ok(x), Ok(y)) = (x.trim().parse(), y.trim().parse()) {
                        out.push(app::Step::Click(x, y));
                    }
                }
            }
            "--type" => out.push(app::Step::Type(v.clone())),
            "--drop" => out.push(app::Step::Drop(std::path::PathBuf::from(v))),
            "--dialog" => out.push(app::Step::Dialog(v.clone())),
            "--scroll" => {
                let n: Vec<f32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                if let [x, y, dy] = n[..] {
                    out.push(app::Step::Scroll(x, y, dy));
                }
            }
            "--key" => {
                if let Some(k) = egui::Key::from_name(v) {
                    out.push(app::Step::Key(k));
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

/// Remove CleanNet's root certificate and private key. The uninstaller also
/// puts the system proxy back if a forced quit left it set, and turns off
/// launch at startup; it reports nothing, since Windows asks before removing
/// the certificate. Returns the process exit code.
fn remove_from_system(uninstall: bool) -> i32 {
    if win::already_running() {
        if !uninstall {
            win::tell("Quit CleanNet first: right-click its tray icon and choose Quit CleanNet. Then run this again.", true);
        }
        return 2;
    }
    let result = cleannet::certs::remove_ca_and_key();
    if uninstall {
        cleannet::blocker::recover_stale_proxy();
        let _ = cleannet::system::set_launch_at_startup(false);
        return i32::from(result.is_err());
    }
    match result {
        Ok(()) => {
            win::tell("CleanNet's certificate is no longer trusted, and its certificate files and private key are deleted.", false);
            0
        }
        Err(e) => {
            win::tell(&format!("CleanNet couldn't finish removing its certificate: {e}\n\nIf \"CleanNet Personal CA\" is still among your trusted root certificates, remove it by hand."), true);
            1
        }
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    // `--remove-certificate` is for copies without an uninstaller (the bare
    // .exe, the AppImage, the macOS app); the Windows uninstaller runs
    // `--uninstall`. See README, "Uninstall".
    let uninstall = args.iter().any(|a| a == "--uninstall");
    if uninstall || args.iter().any(|a| a == "--remove-certificate") {
        std::process::exit(remove_from_system(uninstall));
    }
    let launch = Launch {
        screenshot: arg_value(&args, "--screenshot").map(PathBuf::from),
        screen: arg_value(&args, "--screen"),
        theme: arg_value(&args, "--theme"),
        collapsed: args.iter().any(|a| a == "--collapsed"),
        demo: args.iter().any(|a| a == "--demo"),
        protection_off: args.iter().any(|a| a == "--off"),
        steps: parse_steps(&args),
    };
    let shot = launch.screenshot.is_some();
    if shot {
        let _ = state::FIXED_LANGUAGE.set("en-US".into());
    }
    if !shot {
        if !win::single_instance() {
            return Ok(());
        }
        cleannet::blocker::recover_stale_proxy();
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(win::TITLE)
        .with_inner_size([1145.0, 844.0])
        .with_min_inner_size([940.0, 640.0])
        .with_decorations(false)
        .with_resizable(!shot);
    if let Some((rgba, w, h)) = cleannet::system::tray_icon_rgba(true) {
        viewport = viewport.with_icon(egui::IconData { rgba, width: w, height: h });
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport,
        centered: true,
        // OpenGL without vsync: drivers busy-wait for vsync in SwapBuffers on
        // Windows (81% of a core for the live dashboard). Animations are paced
        // by `anim::frame` instead; the compositor prevents tearing.
        vsync: false,
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    if win::uses_x11() {
        options.event_loop_builder = Some(Box::new(|builder| {
            use winit::platform::x11::EventLoopBuilderExtX11;
            builder.with_x11();
        }));
    }
    let result = eframe::run_native(win::TITLE, options, Box::new(move |cc| Ok(Box::new(App::new(cc, launch)))));
    cleannet::blocker::shutdown();
    result
}
