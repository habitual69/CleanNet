//! Operating-system integration shared by every CleanNet front end:
//! shortcuts, autostart, opening folders and documents, the browser
//! extension folder, diagnostics, window capture and tray artwork.

use std::path::PathBuf;

use crate::{blocker, certs, paths, userscripts};

/// Open a folder, document or URL with the desktop's default handler.
pub fn open_external(target: impl AsRef<std::ffi::OsStr>) -> Result<(), String> {
    let target = target.as_ref();
    #[cfg(windows)]
    let mut command = {
        // Explorer opens folders, documents and URLs with their registered
        // handler without going through a shell string.
        let mut command = std::process::Command::new("explorer.exe");
        command.arg(target);
        command
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = std::process::Command::new("open");
        command.arg(target);
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(target);
        command
    };
    command
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("could not open the item: {e}"))
}

#[cfg(windows)]
pub fn start_menu_shortcut() -> Result<PathBuf, String> {
    Ok(paths::config_dir().join("CleanNet.lnk"))
}

#[cfg(windows)]
pub fn ensure_start_menu_shortcut() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let shortcut = start_menu_shortcut()?;
    let workdir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let ps = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}'); $s.TargetPath='{}'; $s.WorkingDirectory='{}'; $s.IconLocation='{},0'; $s.Description='CleanNet desktop protection'; $s.Save()",
        shortcut.display().to_string().replace('\'', "''"),
        exe.display().to_string().replace('\'', "''"),
        workdir.display().to_string().replace('\'', "''"),
        exe.display().to_string().replace('\'', "''")
    );
    let status = background_command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
        .status()
        .map_err(|e| format!("could not create the shortcut: {e}"))?;
    if !status.success() {
        return Err("the shortcut could not be created".to_string());
    }
    Ok(shortcut)
}

pub fn create_start_menu_shortcut() -> Result<String, String> {
    #[cfg(windows)]
    {
        return Ok(ensure_start_menu_shortcut()?.display().to_string());
    }
    #[cfg(not(windows))]
    {
        Err("Start menu shortcuts are a Windows feature. Use your desktop's own launcher instead.".to_string())
    }
}

#[cfg(windows)]
pub fn pin_to_taskbar() -> Result<String, String> {
    let shortcut = ensure_start_menu_shortcut()?;
    let folder = shortcut
        .parent()
        .ok_or("the Start menu folder is unavailable")?
        .to_path_buf();
    let ps = format!(
        "$shell=New-Object -ComObject Shell.Application; $folder=$shell.Namespace('{}'); $item=$folder.ParseName('CleanNet.lnk'); if(-not $item){{exit 1}}; $verb=$item.Verbs() | Where-Object {{ $_.Name -match '(?i)taskbar' }} | Select-Object -First 1; if($verb){{$verb.DoIt(); exit 0}}; try {{ $item.InvokeVerb('taskbarpin'); exit 0 }} catch {{ exit 2 }}",
        folder.display().to_string().replace('\'', "''")
    );
    let status = background_command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
        .status()
        .map_err(|e| format!("could not run the taskbar pin command: {e}"))?;
    if status.success() {
        Ok(shortcut.display().to_string())
    } else {
        let _ = std::process::Command::new("explorer.exe").arg(&folder).spawn();
        Err("Windows did not expose the taskbar pin command. Right-click CleanNet.lnk in the opened Start menu folder and choose Pin to taskbar.".to_string())
    }
}

#[cfg(not(windows))]
pub fn pin_to_taskbar() -> Result<String, String> {
    Err("Pinning to the taskbar is a Windows feature. Use your desktop's own launcher instead.".to_string())
}

pub fn load_extension_code(id: String) -> String {
    // Third-party userscripts are not bundled: they are downloaded from their
    // publisher on demand. Only a locally installed copy is read.
    userscripts::file_for(&id)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default()
}

pub fn update_userscript_blocking(id: String, url: Option<String>) -> Result<String, String> {
    let custom = url.unwrap_or_default();
    let url = match id.as_str() {
        "assistant" => "https://userscripts.adtidy.org/release/assistant/4.3/assistant.user.js",
        "extra" => "https://userscripts.adtidy.org/release/adguard-extra/1.0/adguard-extra.user.js",
        "popup" => "https://userscripts.adtidy.org/release/popup-blocker/2.5/popupblocker.user.js",
        _ if custom.starts_with("https://") => custom.as_str(),
        _ => return Err("no update source for this extension (an https:// address is needed)".to_string()),
    };
    let path = userscripts::file_for(&id).ok_or("bad extension id")?;
    let output = background_command(blocker::curl_exe())
        .args([
            "--fail",
            "--location",
            "--silent",
            "--show-error",
            "--max-time",
            "30",
            "--max-filesize",
            "5242880",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            url,
        ])
        .output()
        .map_err(|e| format!("could not run curl: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    // Store the script exactly as published: blind brand-name replacement can
    // corrupt JavaScript identifiers and is not safe for downloaded code.
    let text = String::from_utf8_lossy(&output.stdout).to_string();
    if text.trim().is_empty() {
        return Err("the downloaded userscript was empty".to_string());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

pub fn open_start_menu_shortcut() -> Result<(), String> {
    #[cfg(windows)]
    {
        let shortcut = start_menu_shortcut()?;
        if !shortcut.exists() {
            return Err("Create the Start menu shortcut first.".to_string());
        }
        std::process::Command::new("explorer.exe")
            .arg(format!("/select,{}", shortcut.display()))
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    #[cfg(not(windows))]
    {
        Err("Start menu shortcuts are a Windows feature. Use your desktop's own launcher instead.".to_string())
    }
}

pub fn extension_dir(browser: &str) -> Result<PathBuf, String> {
    let folder = if browser == "firefox" { "firefox" } else { "chrome" };
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent();
        for _ in 0..4 {
            if let Some(current) = dir {
                roots.push(current.to_path_buf());
                dir = current.parent();
            }
        }
        // A macOS .app keeps resources under Contents/Resources.
        #[cfg(target_os = "macos")]
        if let Some(macos) = exe.parent() {
            if let Some(contents) = macos.parent() {
                roots.push(contents.join("Resources"));
            }
        }
    }
    // Installed Linux bundles place resources under /usr/lib/<product>.
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        roots.push(PathBuf::from("/usr/lib/CleanNet"));
        roots.push(PathBuf::from("/usr/share/CleanNet"));
        roots.push(PathBuf::from("/opt/CleanNet"));
        if let Some(appdir) = std::env::var_os("APPDIR") {
            roots.push(PathBuf::from(appdir).join("usr").join("lib").join("CleanNet"));
        }
    }
    roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    for root in roots {
        let candidate = root.join("extension").join(folder);
        if candidate.is_dir() {
            return Ok(candidate);
        }
    }
    Err("the CleanNet Shield extension folder was not found next to the app".to_string())
}

/// Copy the bundled extension to a stable per-user folder. Chrome remembers
/// the exact folder used by "Load unpacked", so the path must not change when
/// the app is updated or moved.
pub fn copy_extension_tree(source: &std::path::Path, target: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(target)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let target_path = target.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_extension_tree(&entry.path(), &target_path)?;
        } else {
            std::fs::copy(entry.path(), target_path)?;
        }
    }
    Ok(())
}

pub fn stable_extension_dir(browser: &str) -> Result<PathBuf, String> {
    let source = extension_dir(browser)?;
    let folder = if browser == "firefox" { "firefox" } else { "chrome" };
    let target = paths::data_dir().join("extension").join(folder);
    if target == source {
        return Ok(target);
    }
    // If the copy fails (locked files, permissions), the bundled folder still
    // works for the one-time setup, so fall back instead of failing the action.
    if copy_extension_tree(&source, &target).is_ok() {
        Ok(target)
    } else {
        Ok(source)
    }
}

#[cfg(windows)]
pub fn browser_executable(browser: &str) -> Option<(PathBuf, &'static str)> {
    let mut candidates: Vec<(PathBuf, &'static str)> = Vec::new();
    if browser == "firefox" {
        if let Some(base) = std::env::var_os("ProgramFiles") {
            let base = PathBuf::from(base);
            candidates.push((base.join("Mozilla Firefox").join("firefox.exe"), "about:debugging#/runtime/this-firefox"));
        }
        if let Some(base) = std::env::var_os("ProgramFiles(x86)") {
            let base = PathBuf::from(base);
            candidates.push((base.join("Mozilla Firefox").join("firefox.exe"), "about:debugging#/runtime/this-firefox"));
        }
    } else {
        if let Some(base) = std::env::var_os("ProgramFiles") {
            let base = PathBuf::from(base);
            candidates.push((base.join("Google").join("Chrome").join("Application").join("chrome.exe"), "chrome://extensions"));
            candidates.push((base.join("Microsoft").join("Edge").join("Application").join("msedge.exe"), "edge://extensions"));
        }
        if let Some(base) = std::env::var_os("ProgramFiles(x86)") {
            let base = PathBuf::from(base);
            candidates.push((base.join("Google").join("Chrome").join("Application").join("chrome.exe"), "chrome://extensions"));
            candidates.push((base.join("Microsoft").join("Edge").join("Application").join("msedge.exe"), "edge://extensions"));
        }
        if let Some(base) = std::env::var_os("LOCALAPPDATA") {
            let base = PathBuf::from(base);
            candidates.push((base.join("Google").join("Chrome").join("Application").join("chrome.exe"), "chrome://extensions"));
        }
    }
    candidates.into_iter().find(|(path, _)| path.is_file())
}

#[cfg(target_os = "macos")]
pub fn browser_executable(browser: &str) -> Option<(PathBuf, &'static str)> {
    let candidates: Vec<(PathBuf, &'static str)> = if browser == "firefox" {
        vec![(
            PathBuf::from("/Applications/Firefox.app/Contents/MacOS/firefox"),
            "about:debugging#/runtime/this-firefox",
        )]
    } else {
        vec![
            (
                PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
                "chrome://extensions",
            ),
            (
                PathBuf::from("/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"),
                "edge://extensions",
            ),
            (
                PathBuf::from("/Applications/Chromium.app/Contents/MacOS/Chromium"),
                "chrome://extensions",
            ),
        ]
    };
    candidates.into_iter().find(|(path, _)| path.is_file())
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn find_in_path(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn browser_executable(browser: &str) -> Option<(PathBuf, &'static str)> {
    if browser == "firefox" {
        find_in_path(&["firefox"]).map(|path| (path, "about:debugging#/runtime/this-firefox"))
    } else {
        let names = [
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
            "microsoft-edge",
            "microsoft-edge-stable",
            "brave-browser",
        ];
        names.iter().find_map(|name| {
            find_in_path(&[*name]).map(|path| (path, "chrome://extensions"))
        })
    }
}

/// Open the stable CleanNet Shield extension folder (and the browser's
/// extensions page) so the user can load it once with "Load unpacked".
pub fn install_extension(browser: String, open: bool) -> Result<String, String> {
    let dir = stable_extension_dir(&browser)?;
    if open {
        open_external(&dir)?;
        if let Some((exe, url)) = browser_executable(&browser) {
            let _ = std::process::Command::new(exe).arg(url).spawn();
        }
    }
    Ok(dir.display().to_string())
}

#[cfg(windows)]
pub fn startup_run_key() -> Result<winreg::RegKey, String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .map_err(|e| format!("cannot open the startup registry key: {e}"))?;
    Ok(key)
}

#[cfg(target_os = "macos")]
pub fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(target_os = "macos")]
pub fn launch_agent_file() -> PathBuf {
    paths::config_dir().join("com.cleannet.desktop.plist")
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn autostart_file() -> PathBuf {
    paths::config_dir().join("CleanNet.desktop")
}

pub fn set_launch_at_startup(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let key = startup_run_key()?;
        if enabled {
            key.set_value("CleanNet", &format!("\"{}\"", exe.display()))
                .map_err(|e| format!("cannot update the startup entry: {e}"))?;
        } else {
            let _ = key.delete_value("CleanNet");
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let file = launch_agent_file();
        if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            let plist = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                 <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
                 <plist version=\"1.0\">\n<dict>\n  <key>Label</key><string>com.cleannet.desktop</string>\n\
                 <key>ProgramArguments</key><array><string>{}</string></array>\n\
                 <key>RunAtLoad</key><true/>\n</dict>\n</plist>\n",
                xml_escape(&exe.display().to_string())
            );
            std::fs::write(&file, plist).map_err(|e| format!("cannot create the login item: {e}"))?;
        } else if file.exists() {
            std::fs::remove_file(&file).map_err(|e| format!("cannot remove the login item: {e}"))?;
        }
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let file = autostart_file();
        if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            let exec = exe.display().to_string().replace('\\', "\\\\").replace('"', "\\\"");
            let desktop = format!(
                "[Desktop Entry]\nType=Application\nName=CleanNet\nComment=CleanNet desktop protection\n\
                 Exec=\"{exec}\"\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
            );
            std::fs::write(&file, desktop)
                .map_err(|e| format!("cannot create the autostart entry: {e}"))?;
        } else if file.exists() {
            std::fs::remove_file(&file).map_err(|e| format!("cannot remove the autostart entry: {e}"))?;
        }
        Ok(())
    }
}

pub fn launch_at_startup() -> bool {
    #[cfg(windows)]
    {
        if let Ok(key) = startup_run_key() {
            return key.get_value::<String, _>("CleanNet").is_ok();
        }
    }
    #[cfg(target_os = "macos")]
    {
        return launch_agent_file().is_file();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        return autostart_file().is_file();
    }
    #[allow(unreachable_code)]
    false
}

fn clean_net_data_dir() -> Result<PathBuf, String> {
    Ok(paths::data_dir())
}

pub fn open_data_folder(kind: String) -> Result<String, String> {
    let base = clean_net_data_dir()?;
    let dir = match kind.as_str() {
        "har" => base.join("har"),
        "support" => base.join("support"),
        "filters" => base.join("filters"),
        "certs" => base.join("certs"),
        _ => base,
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not create the data folder: {e}"))?;
    open_external(&dir)?;
    Ok(dir.display().to_string())
}

pub fn create_diagnostic_report() -> Result<String, String> {
    let status = blocker::status();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut report = String::new();
    report.push_str("CleanNet diagnostic report\n");
    report.push_str(&format!("Version: {}\n", env!("CARGO_PKG_VERSION")));
    report.push_str(&format!("OS: {} {}\n", std::env::consts::OS, std::env::consts::ARCH));
    report.push_str(&format!("Generated (Unix): {now}\n"));
    report.push_str(&format!("Protection running: {}\n", status.running));
    report.push_str(&format!("Proxy port: {}\n", status.port));
    report.push_str(&format!("System proxy applied: {}\n", status.system_proxy));
    report.push_str(&format!("HTTPS filtering: {}\n", status.https_filtering));
    report.push_str(&format!("HTTPS decryption: {}\n", status.https_decrypt));
    report.push_str(&format!("Root CA installed: {}\n", status.ca_installed));
    report.push_str(&format!(
        "Domains loaded: {} (security: {})\n",
        status.domain_count, status.security_count
    ));
    report.push_str(&format!(
        "Counters: ads={} trackers={} annoyances={} dns={} requests={}\n",
        status.ads, status.trackers, status.annoyances, status.dns, status.requests
    ));
    if let Some(error) = &status.error {
        report.push_str(&format!("Last error: {error}\n"));
    }
    report.push_str("\nApps:\n");
    if status.apps.is_empty() {
        report.push_str("  (none)\n");
    } else {
        for app in &status.apps {
            report.push_str(&format!(
                "  {} [{}] requests={} ads={} trackers={}\n",
                app.name, app.category, app.requests, app.ads, app.trackers
            ));
        }
    }
    report.push_str("\nRecent blocked domains:\n");
    if status.recent.is_empty() {
        report.push_str("  (none)\n");
    } else {
        for item in status.recent.iter().take(20) {
            report.push_str(&format!(
                "  {} [{}] app={} at={}\n",
                item.domain, item.category, item.app, item.at
            ));
        }
    }
    let dir = clean_net_data_dir()?.join("support");
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not create the support folder: {e}"))?;
    let path = dir.join(format!("diagnostic-{now}.txt"));
    std::fs::write(&path, report).map_err(|e| format!("could not write the report: {e}"))?;
    Ok(path.display().to_string())
}

pub fn open_project_document(name: String) -> Result<(), String> {
    const ALLOWED: &[&str] = &[
        "README.md",
        "LICENSE",
        "CHANGELOG.md",
        "THIRD_PARTY_NOTICES.md",
        "SECURITY.md",
    ];
    if !ALLOWED.contains(&name.as_str()) {
        return Err("unknown document".to_string());
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent();
        for _ in 0..5 {
            if let Some(current) = dir {
                roots.push(current.to_path_buf());
                dir = current.parent();
            }
        }
    }
    roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    let path = roots
        .into_iter()
        // Installers put the documents beside the executable, or in
        // Contents/Resources inside a macOS app bundle.
        .flat_map(|root| [root.join(&name), root.join("Resources").join(&name)])
        .find(|candidate| candidate.is_file())
        .ok_or_else(|| "the document was not found next to the app".to_string())?;
    open_external(&path)
}

/// Open a web page (a filter list's homepage) in the default browser. Only
/// plain https:// addresses are accepted.
pub fn open_web_link(url: String) -> Result<(), String> {
    let ok = url.starts_with("https://")
        && url.len() < 2048
        && url[8..].split('/').next().is_some_and(|h| h.contains('.'))
        && !url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '<' || c == '>');
    if !ok {
        return Err("not a web address".to_string());
    }
    open_external(&url)
}

pub fn windows_user() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "This account".to_string())
}

pub fn open_ca_folder() -> Result<String, String> {
    let _ = certs::ca_info();
    let dir = certs::certs_folder();
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not create the certs folder: {e}"))?;
    open_external(&dir)?;
    Ok(dir.display().to_string())
}

#[cfg(windows)]
pub mod win_capture {
    use std::ffi::c_void;

    type Hwnd = isize;
    type Hdc = isize;

    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct BitmapInfoHeader {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bit_count: u16,
        compression: u32,
        size_image: u32,
        x_pels_per_meter: i32,
        y_pels_per_meter: i32,
        clr_used: u32,
        clr_important: u32,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct BitmapInfo {
        header: BitmapInfoHeader,
        colors: [u32; 1],
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetWindowRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
        fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
        fn ClientToScreen(hwnd: Hwnd, point: *mut Point) -> i32;
        fn PrintWindow(hwnd: Hwnd, hdc: Hdc, flags: u32) -> i32;
        fn GetDC(hwnd: Hwnd) -> Hdc;
        fn ReleaseDC(hwnd: Hwnd, hdc: Hdc) -> i32;
        fn SetWindowPos(
            hwnd: Hwnd,
            insert_after: Hwnd,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
        fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
        fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
        fn CreateCompatibleBitmap(hdc: Hdc, width: i32, height: i32) -> isize;
        fn SelectObject(hdc: Hdc, object: isize) -> isize;
        fn GetDIBits(
            hdc: Hdc,
            bitmap: isize,
            start: u32,
            lines: u32,
            bits: *mut u8,
            info: *mut BitmapInfo,
            usage: u32,
        ) -> i32;
        fn DeleteObject(object: isize) -> i32;
        fn DeleteDC(hdc: Hdc) -> i32;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: Hwnd,
            attribute: u32,
            value: *const c_void,
            size: u32,
        ) -> i32;
    }

    const PW_RENDERFULLCONTENT: u32 = 0x0000_0002;
    const BI_RGB: u32 = 0;
    const DIB_RGB_COLORS: u32 = 0;
    const HWND_BOTTOM: Hwnd = 1;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    const SW_SHOWNOACTIVATE: i32 = 4;
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_NOACTIVATE: isize = 0x0800_0000;

    pub fn prepare(hwnd: Hwnd, screenshot_mode: bool) {
        unsafe {
            // Rounded corners and a subtle border, like the reference window.
            let corner: i32 = 2; // DWMWCP_ROUND
            let _ = DwmSetWindowAttribute(
                hwnd,
                33, // DWMWA_WINDOW_CORNER_PREFERENCE
                &corner as *const i32 as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
            let border: u32 = 0x0032_3232; // COLORREF (BBGGRR)
            let _ = DwmSetWindowAttribute(
                hwnd,
                34, // DWMWA_BORDER_COLOR
                &border as *const u32 as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );

            if screenshot_mode {
                let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_NOACTIVATE);
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                SetWindowPos(
                    hwnd,
                    HWND_BOTTOM,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }

    pub fn capture(hwnd: Hwnd) -> Result<(u32, u32, Vec<u8>), String> {
        unsafe {
            let mut rect = Rect::default();
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return Err("GetWindowRect failed".into());
            }
            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;
            if width <= 0 || height <= 0 {
                return Err(format!("bad window size {width}x{height}"));
            }
            let mut client = Rect::default();
            let _ = GetClientRect(hwnd, &mut client);
            let mut origin = Point::default();
            let _ = ClientToScreen(hwnd, &mut origin);
            let offset_x = origin.x - rect.left;
            let offset_y = origin.y - rect.top;
            let client_w = if client.right > 0 { client.right } else { width };
            let client_h = if client.bottom > 0 { client.bottom } else { height };

            let screen = GetDC(0);
            if screen == 0 {
                return Err("GetDC failed".into());
            }
            let memory = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            if memory == 0 || bitmap == 0 {
                ReleaseDC(0, screen);
                return Err("GDI allocation failed".into());
            }
            let old = SelectObject(memory, bitmap);
            let printed = PrintWindow(hwnd, memory, PW_RENDERFULLCONTENT);

            let mut info = BitmapInfo::default();
            info.header.size = std::mem::size_of::<BitmapInfoHeader>() as u32;
            info.header.width = width;
            info.header.height = -height;
            info.header.planes = 1;
            info.header.bit_count = 32;
            info.header.compression = BI_RGB;

            let mut buffer = vec![0u8; (width as usize) * (height as usize) * 4];
            let lines = GetDIBits(
                memory,
                bitmap,
                0,
                height as u32,
                buffer.as_mut_ptr(),
                &mut info,
                DIB_RGB_COLORS,
            );

            SelectObject(memory, old);
            DeleteObject(bitmap);
            DeleteDC(memory);
            ReleaseDC(0, screen);

            if printed == 0 {
                return Err("PrintWindow failed".into());
            }
            if lines == 0 {
                return Err("GetDIBits failed".into());
            }

            // BGRA -> RGBA
            for px in buffer.chunks_exact_mut(4) {
                px.swap(0, 2);
                px[3] = 255;
            }

            // PrintWindow includes the invisible resize border of a frameless
            // window; keep only the client area so the picture matches the UI.
            let (offset_x, offset_y, client_w, client_h) = (
                offset_x.max(0) as usize,
                offset_y.max(0) as usize,
                (client_w as usize).min(width as usize - offset_x.max(0) as usize),
                (client_h as usize).min(height as usize - offset_y.max(0) as usize),
            );
            if client_w == 0 || client_h == 0 {
                return Err("empty client area".into());
            }
            let mut cropped = Vec::with_capacity(client_w * client_h * 4);
            for row in 0..client_h {
                let start = ((offset_y + row) * width as usize + offset_x) * 4;
                cropped.extend_from_slice(&buffer[start..start + client_w * 4]);
            }
            Ok((client_w as u32, client_h as u32, cropped))
        }
    }

    pub fn looks_blank(rgba: &[u8]) -> bool {
        let mut first: Option<[u8; 4]> = None;
        let mut distinct = 0usize;
        for px in rgba.chunks_exact(4).step_by(37) {
            let p = [px[0], px[1], px[2], px[3]];
            match first {
                None => {
                    first = Some(p);
                    distinct = 1;
                }
                Some(f) => {
                    if p != f {
                        distinct += 1;
                        if distinct > 4 {
                            return false;
                        }
                    }
                }
            }
        }
        distinct <= 2
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TraySignature {
    pub running: bool,
    pub ad_blocking: bool,
    pub system_proxy: bool,
    pub port: u16,
}

pub fn tray_signature(status: &blocker::Status) -> TraySignature {
    TraySignature {
        running: status.running,
        ad_blocking: status.ad_blocking,
        system_proxy: status.system_proxy,
        port: if status.running { status.port } else { 0 },
    }
}

pub fn tunnel_active(status: &blocker::Status) -> bool {
    status.running
}

pub fn ad_blocking_active(status: &blocker::Status) -> bool {
    status.running && status.ad_blocking
}

/// The tray shield is green whenever the tunnel or ad blocking is active,
/// and red when protection is off.
pub fn shield_active(status: &blocker::Status) -> bool {
    tunnel_active(status) || ad_blocking_active(status)
}

pub fn tray_tooltip(status: &blocker::Status) -> &'static str {
    if !shield_active(status) {
        "CleanNet - protection off"
    } else if ad_blocking_active(status) {
        "CleanNet - protection on (ad blocking active)"
    } else {
        "CleanNet - tunnel active"
    }
}

/// The app shield as RGBA, tinted red when protection is off.
pub fn tray_icon_rgba(active: bool) -> Option<(Vec<u8>, u32, u32)> {
    let decoded = image::load_from_memory(include_bytes!("../icons/icon-32.png")).ok()?;
    let mut rgba = decoded.to_rgba8();
    if !active {
        for px in rgba.pixels_mut() {
            let [r, g, b, a] = px.0;
            if a > 0 && g > r && g > b {
                // Swap the green shield for a red one; the white check and
                // transparent edges are left untouched.
                px.0 = [g, r, (b as u16 * 3 / 5) as u8, a];
            }
        }
    }
    let (width, height) = rgba.dimensions();
    Some((rgba.into_raw(), width, height))
}

/// Small 16x16 green/red dot badge for status items inside the tray menu.
pub fn status_indicator_rgba(active: bool) -> (Vec<u8>, u32, u32) {
    const SIZE: u32 = 16;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
    let center = (SIZE as f32 - 1.0) / 2.0;
    let radius = 5.2_f32;
    let [r, g, b] = if active { [61u8, 220u8, 151u8] } else { [239u8, 68u8, 68u8] };
    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let dist = (dx * dx + dy * dy).sqrt();
            let coverage = (radius + 0.6 - dist).clamp(0.0, 1.0);
            if coverage > 0.0 {
                let idx = ((y * SIZE + x) * 4) as usize;
                rgba[idx] = r;
                rgba[idx + 1] = g;
                rgba[idx + 2] = b;
                rgba[idx + 3] = (coverage * 255.0).round() as u8;
            }
        }
    }
    (rgba, SIZE, SIZE)
}

/// Capture a window's client area to a PNG file (Windows only).
pub fn capture_hwnd(hwnd: isize, path: &std::path::Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        let mut last = String::from("capture failed");
        for _ in 0..4 {
            match win_capture::capture(hwnd) {
                Ok((w, h, rgba)) => {
                    if win_capture::looks_blank(&rgba) {
                        last = format!("blank frame {}x{}", w, h);
                        std::thread::sleep(std::time::Duration::from_millis(400));
                        continue;
                    }
                    let img = image::RgbaImage::from_raw(w, h, rgba)
                        .ok_or_else(|| "bad image buffer".to_string())?;
                    img.save(path).map_err(|e| e.to_string())?;
                    return Ok(());
                }
                Err(e) => {
                    last = e;
                    std::thread::sleep(std::time::Duration::from_millis(400));
                }
            }
        }
        Err(last)
    }
    #[cfg(not(windows))]
    {
        let _ = (hwnd, path);
        Err("screenshot capture is implemented for Windows".to_string())
    }
}

/// Where the app's settings are kept as JSON, shared by every front end.
pub fn settings_file() -> PathBuf {
    paths::data_dir().join("settings.json")
}

/// Save the app's settings (a JSON document) atomically.
pub fn save_settings(json: &str) -> Result<(), String> {
    if json.len() > 16 * 1024 * 1024 {
        return Err("settings are too large".to_string());
    }
    serde_json::from_str::<serde_json::Value>(json).map_err(|e| format!("settings are not valid JSON: {e}"))?;
    let file = settings_file();
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("could not write settings: {e}"))?;
    std::fs::rename(&tmp, &file).map_err(|e| format!("could not save settings: {e}"))
}

pub fn load_settings() -> Option<String> {
    std::fs::read_to_string(settings_file()).ok()
}



/// A command for a console program (curl, PowerShell, certutil) run in the
/// background: on Windows it gets no console window, so downloads and
/// updates never flash a terminal on screen. Use it for every helper
/// program; GUI programs (explorer, a browser) may use `Command::new`.
pub fn background_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut command = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

#[cfg(test)]
mod tests {
    /// Console helpers must start through `background_command`, or a
    /// terminal window flashes up during downloads and updates.
    #[test]
    fn console_programs_start_without_a_window() {
        for (file, text) in [
            ("blocker.rs", include_str!("blocker.rs")),
            ("filters.rs", include_str!("filters.rs")),
            ("system.rs", include_str!("system.rs")),
            ("certs.rs", include_str!("certs.rs")),
        ] {
            // Built at run time so this test's own source doesn't match.
            for program in ["curl_exe", "blocker::curl_exe", "crate::blocker::curl_exe", "\"powershell", "certutil_exe"] {
                let bad = format!("{}::new({program}", "Command");
                assert!(!text.contains(&bad), "{file} starts a console program with a visible window: {bad}");
            }
        }
    }

    #[test]
    fn extension_dirs_are_available() {
        for browser in ["chrome", "firefox"] {
            let dir = super::extension_dir(browser).expect("extension folder");
            assert!(dir.join("manifest.json").is_file(), "{browser} manifest missing");
        }
    }

    #[test]
    fn extension_tree_copies_to_a_new_folder() {
        let source = super::extension_dir("chrome").expect("extension folder");
        let target = std::env::temp_dir().join(format!("cleannet-extension-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&target);
        super::copy_extension_tree(&source, &target).expect("copy extension");
        assert!(target.join("manifest.json").is_file());
        assert!(target.join("icons").join("icon16.png").is_file());
        let _ = std::fs::remove_dir_all(&target);
    }

    fn test_status(running: bool, ad_blocking: bool) -> crate::blocker::Status {
        crate::blocker::Status {
            running,
            port: if running { 49037 } else { 0 },
            ads: 0,
            trackers: 0,
            annoyances: 0,
            dns: 0,
            requests: 0,
            recent: Vec::new(),
            apps: Vec::new(),
            top_domains: Vec::new(),
            https_filtering: false,
            https_decrypt: false,
            ca_installed: false,
            system_proxy: false,
            ad_blocking,
            domain_count: 0,
            security_count: 0,
            error: None,
            driver: String::new(),
        }
    }

    #[test]
    fn shield_is_green_when_tunnel_or_ad_blocking_is_active_and_red_otherwise() {
        assert!(!super::shield_active(&test_status(false, false)));
        assert!(!super::shield_active(&test_status(false, true)));
        assert!(super::shield_active(&test_status(true, false)));
        assert!(super::shield_active(&test_status(true, true)));
    }

    #[test]
    fn tray_shield_icon_turns_green_when_active_and_red_when_inactive() {
        let (green, _, _) = super::tray_icon_rgba(true).expect("green tray icon");
        let (red, _, _) = super::tray_icon_rgba(false).expect("red tray icon");
        let is_green = |px: &[u8]| px[3] > 20 && px[1] > px[0] && px[1] > px[2];
        let is_red = |px: &[u8]| px[3] > 20 && px[0] > px[1] && px[0] > px[2];
        let green_count = green.chunks_exact(4).filter(|p| is_green(p)).count();
        assert!(green_count > 100);
        assert_eq!(green.chunks_exact(4).filter(|p| is_red(p)).count(), 0);
        assert_eq!(red.chunks_exact(4).filter(|p| is_green(p)).count(), 0);
        assert_eq!(red.chunks_exact(4).filter(|p| is_red(p)).count(), green_count);
    }

    #[test]
    fn status_indicator_icons_render_green_and_red_badges() {
        let (green, _, _) = super::status_indicator_rgba(true);
        let (red, _, _) = super::status_indicator_rgba(false);
        assert!(green.chunks_exact(4).any(|px| px[3] == 255 && px[1] > px[0] && px[1] > px[2]));
        assert!(red.chunks_exact(4).any(|px| px[3] == 255 && px[0] > px[1] && px[0] > px[2]));
    }
}
