//! Window helpers: show/hide from the tray, single instance, and (Windows) the
//! rounded corners and hairline border of the Tauri window.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

static HWND: AtomicIsize = AtomicIsize::new(0);
/// The window is in the notification area (cloaked, see `hide_window`).
static HIDDEN: AtomicBool = AtomicBool::new(false);

/// The running window, for `show_window` calls from the tray's own thread.
#[cfg(target_os = "linux")]
static CTX: std::sync::OnceLock<eframe::egui::Context> = std::sync::OnceLock::new();
/// Held for the app's lifetime; a second launch connects to it.
#[cfg(target_os = "linux")]
static INSTANCE: std::sync::Mutex<Option<std::os::unix::net::UnixListener>> = std::sync::Mutex::new(None);

/// Run through X11 (XWayland in a Wayland session) whenever it is there:
/// Wayland has no way for an app to hide its window and bring it back, which
/// closing to the tray needs.
#[cfg(target_os = "linux")]
pub fn uses_x11() -> bool {
    std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty())
}

/// This user's single-instance socket. An abstract name leaves no file behind.
#[cfg(target_os = "linux")]
fn instance_addr() -> std::io::Result<std::os::unix::net::SocketAddr> {
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::fs::MetadataExt;
    let uid = std::fs::metadata("/proc/self")?.uid();
    std::os::unix::net::SocketAddr::from_abstract_name(format!("com.cleannet.desktop.{uid}"))
}

#[cfg(windows)]
mod ffi {
    use core::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        pub fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
        pub fn IsIconic(hwnd: isize) -> i32;
        pub fn SetForegroundWindow(hwnd: isize) -> i32;
        pub fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        pub fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
        pub fn InvalidateRect(hwnd: isize, rect: *const c_void, erase: i32) -> i32;
        pub fn AllowSetForegroundWindow(pid: u32) -> i32;
        pub fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, flags: u32) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        pub fn CreateMutexW(attrs: *const c_void, owner: i32, name: *const u16) -> isize;
        pub fn GetLastError() -> u32;
        pub fn CreateEventW(attrs: *const c_void, manual: i32, initial: i32, name: *const u16) -> isize;
        pub fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> isize;
        pub fn SetEvent(event: isize) -> i32;
        pub fn WaitForSingleObject(handle: isize, ms: u32) -> u32;
        pub fn CloseHandle(handle: isize) -> i32;
    }
    #[link(name = "dwmapi")]
    extern "system" {
        pub fn DwmSetWindowAttribute(hwnd: isize, attribute: u32, value: *const c_void, size: u32) -> i32;
    }
}

pub const TITLE: &str = "CleanNet";

pub fn set_hwnd(hwnd: isize) {
    HWND.store(hwnd, Ordering::SeqCst);
}

pub fn hwnd() -> isize {
    HWND.load(Ordering::SeqCst)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
const GWL_EXSTYLE: i32 = -20;
#[cfg(windows)]
const WS_EX_TOOLWINDOW: isize = 0x80;
#[cfg(windows)]
const WS_EX_APPWINDOW: isize = 0x0004_0000;
#[cfg(windows)]
const DWMWA_CLOAK: u32 = 13;

pub fn is_hidden() -> bool {
    HIDDEN.load(Ordering::SeqCst)
}

/// Restore and focus the window (from the tray, or a second launch).
pub fn show_window() {
    #[cfg(windows)]
    unsafe {
        let h = hwnd();
        if h == 0 {
            return;
        }
        if HIDDEN.swap(false, Ordering::SeqCst) {
            // Undo `hide_window`: give the taskbar button back, then uncloak.
            ffi::ShowWindow(h, 0); // SW_HIDE
            let ex = ffi::GetWindowLongPtrW(h, GWL_EXSTYLE);
            ffi::SetWindowLongPtrW(h, GWL_EXSTYLE, (ex & !WS_EX_TOOLWINDOW) | WS_EX_APPWINDOW);
            let off: i32 = 0;
            ffi::DwmSetWindowAttribute(h, DWMWA_CLOAK, &off as *const i32 as *const _, 4);
        }
        ffi::ShowWindow(h, if ffi::IsIconic(h) != 0 { 9 } else { 5 }); // SW_RESTORE / SW_SHOW
        ffi::SetForegroundWindow(h);
        ffi::InvalidateRect(h, std::ptr::null(), 0);
    }
    #[cfg(target_os = "linux")]
    if let Some(ctx) = CTX.get() {
        use eframe::egui::ViewportCommand;
        HIDDEN.store(false, Ordering::SeqCst);
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }
}

/// Send the window to the notification area.
///
/// The window is cloaked rather than hidden: Windows sends no WM_PAINT to a
/// hidden window, so eframe would stop calling `update` and tray commands,
/// extension events and statistics would wait until the window came back.
/// A cloaked tool window keeps running (the app draws nothing while hidden,
/// see `App::update`) but has no taskbar button, Alt+Tab entry or pixels.
pub fn hide_window() {
    #[cfg(windows)]
    unsafe {
        let h = hwnd();
        if h == 0 || HIDDEN.swap(true, Ordering::SeqCst) {
            return;
        }
        let on: i32 = 1;
        ffi::DwmSetWindowAttribute(h, DWMWA_CLOAK, &on as *const i32 as *const _, 4);
        ffi::ShowWindow(h, 0); // SW_HIDE, so the taskbar drops the button
        let ex = ffi::GetWindowLongPtrW(h, GWL_EXSTYLE);
        ffi::SetWindowLongPtrW(h, GWL_EXSTYLE, (ex | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW);
        ffi::ShowWindow(h, 8); // SW_SHOWNA: visible to Windows, still cloaked
        ffi::InvalidateRect(h, std::ptr::null(), 0);
    }
    #[cfg(target_os = "linux")]
    if let Some(ctx) = CTX.get() {
        use eframe::egui::ViewportCommand;
        if uses_x11() {
            HIDDEN.store(true, Ordering::SeqCst);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        } else {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
    }
}

/// Make eframe run a frame soon. A repaint request alone is not enough after
/// the tray menu's modal loop: winit then waits for a window message, so the
/// window is invalidated as well (a WM_PAINT is that message).
pub fn wake() {
    #[cfg(windows)]
    unsafe {
        let h = hwnd();
        if h != 0 {
            ffi::InvalidateRect(h, std::ptr::null(), 0);
        }
    }
}

/// Windows 11 rounded corners and the same subtle border as the Tauri window.
pub fn apply_frame_style(dark: bool) {
    #[cfg(windows)]
    unsafe {
        let h = hwnd();
        if h == 0 {
            return;
        }
        let corner: i32 = 2; // DWMWCP_ROUND
        ffi::DwmSetWindowAttribute(h, 33, &corner as *const i32 as *const _, 4);
        let border: u32 = if dark { 0x0032_3232 } else { 0x00d8_dcd2 }; // COLORREF BBGGRR
        ffi::DwmSetWindowAttribute(h, 34, &border as *const u32 as *const _, 4);
    }
    let _ = dark;
}

const SHOW_EVENT: &str = "Local\\CleanNet.Desktop.Show";

/// Hold a named mutex (Linux: a socket) for the app's lifetime. Returns false (after asking the
/// running instance to show its window) when CleanNet is already open.
pub fn single_instance() -> bool {
    #[cfg(windows)]
    unsafe {
        let name = wide("Local\\CleanNet.Desktop.SingleInstance");
        let m = ffi::CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if m != 0 && ffi::GetLastError() == 183 {
            // ERROR_ALREADY_EXISTS: only the running instance can uncloak its
            // window, so signal it, and let it take the foreground.
            let ev = ffi::OpenEventW(0x0002, 0, wide(SHOW_EVENT).as_ptr()); // EVENT_MODIFY_STATE
            if ev != 0 {
                ffi::AllowSetForegroundWindow(u32::MAX); // ASFW_ANY
                ffi::SetEvent(ev);
                ffi::CloseHandle(ev);
            }
            return false;
        }
    }
    #[cfg(target_os = "linux")]
    if let Ok(addr) = instance_addr() {
        use std::os::unix::net::{UnixListener, UnixStream};
        match UnixListener::bind_addr(&addr) {
            Ok(listener) => *INSTANCE.lock().unwrap() = Some(listener),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                let _ = UnixStream::connect_addr(&addr);
                return false;
            }
            Err(_) => {}
        }
    }
    true
}

/// Whether CleanNet is open, without asking it to show its window.
#[cfg(windows)]
pub fn already_running() -> bool {
    unsafe {
        let name = wide("Local\\CleanNet.Desktop.SingleInstance");
        let m = ffi::CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        let running = m != 0 && ffi::GetLastError() == 183; // ERROR_ALREADY_EXISTS
        if m != 0 {
            ffi::CloseHandle(m);
        }
        running
    }
}

#[cfg(target_os = "linux")]
pub fn already_running() -> bool {
    instance_addr()
        .and_then(|addr| std::os::unix::net::UnixListener::bind_addr(&addr))
        .is_err_and(|e| e.kind() == std::io::ErrorKind::AddrInUse)
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn already_running() -> bool {
    false
}

/// Report the result of a command-line action. The Windows build has no
/// console, so it shows a message box there.
#[cfg(windows)]
pub fn tell(text: &str, error: bool) {
    let flags = if error { 0x10 } else { 0x40 }; // MB_ICONERROR / MB_ICONINFORMATION
    unsafe {
        ffi::MessageBoxW(0, wide(text).as_ptr(), wide(TITLE).as_ptr(), flags);
    }
}

#[cfg(not(windows))]
pub fn tell(text: &str, error: bool) {
    if error {
        eprintln!("{text}");
    } else {
        println!("{text}");
    }
}

/// Show the window whenever a second launch signals (see `single_instance`).
pub fn listen_for_show(ctx: eframe::egui::Context) {
    #[cfg(windows)]
    unsafe {
        let ev = ffi::CreateEventW(std::ptr::null(), 0, 0, wide(SHOW_EVENT).as_ptr());
        if ev == 0 {
            return;
        }
        std::thread::Builder::new()
            .name("cleannet-show".into())
            .spawn(move || loop {
                if ffi::WaitForSingleObject(ev, u32::MAX) == 0 {
                    show_window();
                    ctx.request_repaint();
                }
            })
            .ok();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = CTX.set(ctx);
        let Some(listener) = INSTANCE.lock().unwrap().take() else { return };
        std::thread::Builder::new()
            .name("cleannet-show".into())
            .spawn(move || {
                for _ in listener.incoming().flatten() {
                    show_window();
                }
            })
            .ok();
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = ctx;
}
