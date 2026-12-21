// Platform-aware folders for CleanNet's local data. Keep every per-user file
// (statistics, filters, backups, extension copy) under one root so the app can
// move between systems without changing its file layout.
use std::path::PathBuf;

#[cfg(unix)]
fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// Root folder for CleanNet's local state.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CLEARNET_DATA_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("CleanNet");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = home_dir() {
            return home.join("Library").join("Application Support").join("CleanNet");
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            return PathBuf::from(xdg).join("CleanNet");
        }
        if let Some(home) = home_dir() {
            return home.join(".local").join("share").join("CleanNet");
        }
    }
    PathBuf::from(".cleannet")
}

/// Folder for login/startup entries (Linux autostart, macOS LaunchAgents).
pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CLEARNET_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = home_dir() {
            return home.join("Library").join("LaunchAgents");
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg).join("autostart");
        }
        if let Some(home) = home_dir() {
            return home.join(".config").join("autostart");
        }
    }
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs");
        }
    }
    data_dir()
}
