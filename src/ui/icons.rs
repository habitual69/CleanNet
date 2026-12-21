//! The icon set (24px grid, 1.75 stroke, round caps and joins; originally
//! ported from the retired web UI). This file is now the source of truth:
//! add icons here. Icons are drawn white and tinted when painted, so a single
//! rasterised texture serves every colour.

use eframe::egui::{self, Color32, Rect};

/// Inner SVG markup for each named icon (viewBox 0 0 24 24).
pub fn inner(name: &str) -> &'static str {
    match name {
        "home" => r##"<path d="M3.8 10.6 12 3.8l8.2 6.8"/><path d="M5.8 9.2v9.6c0 .7.5 1.2 1.2 1.2h3.2v-5.4h3.6V20H17c.7 0 1.2-.5 1.2-1.2V9.2"/>"##,
        "shield" => r##"<path d="M12 3.1 19.3 6v5.7c0 4.5-3.1 7.8-7.3 9.2-4.2-1.4-7.3-4.7-7.3-9.2V6z"/><path d="m8.9 12.1 2.2 2.2 4-4.3"/>"##,
        "stats" => r##"<path d="M4 20h16"/><path d="M7 16.5v-5M12 16.5V6.5M17 16.5v-8"/>"##,
        "grid" => r##"<rect x="3.8" y="3.8" width="6.8" height="6.8" rx="1.8"/><rect x="13.4" y="3.8" width="6.8" height="6.8" rx="1.8"/><rect x="3.8" y="13.4" width="6.8" height="6.8" rx="1.8"/><path d="M16.8 13.6v6.4M13.6 16.8H20"/>"##,
        "gear" => r##"<path d="M12 8.6a3.4 3.4 0 1 0 0 6.8 3.4 3.4 0 0 0 0-6.8z"/><path d="M10.3 3.6h3.4l.5 2.3 1.6.9 2.2-.8 1.7 2.9-1.7 1.6v1.9l1.7 1.6-1.7 2.9-2.2-.8-1.6.9-.5 2.3h-3.4l-.5-2.3-1.6-.9-2.2.8-1.7-2.9 1.7-1.6v-1.9L4.3 8.9 6 6l2.2.8 1.6-.9z"/>"##,
        "refresh" => r##"<path d="M19.5 12a7.5 7.5 0 0 1-13.1 5"/><path d="M4.5 12a7.5 7.5 0 0 1 13.1-5"/><path d="M17.8 3.6V7h-3.4M6.2 20.4V17h3.4"/>"##,
        "adblock" => r##"<rect x="3.5" y="5.2" width="17" height="13.6" rx="2.6"/><path d="M8.4 15.6 15.6 8.4"/><circle cx="12" cy="12" r="3.6"/>"##,
        "eyeoff" => r##"<path d="M10.2 5.4A9.4 9.4 0 0 1 12 5.2c5.3 0 8.8 6.8 8.8 6.8a15 15 0 0 1-2.4 3.3"/><path d="M6.6 6.8C4.4 8.3 3.2 12 3.2 12s3.5 6.8 8.8 6.8c1.9 0 3.6-.6 5-1.5"/><path d="M9.9 9.9a3 3 0 0 0 4.2 4.2"/><path d="m3.5 3.5 17 17"/>"##,
        "annoy" => r##"<path d="M20 15c0 1-.8 1.8-1.8 1.8H8.4L4 20.2V6c0-1 .8-1.8 1.8-1.8h12.4c1 0 1.8.8 1.8 1.8z"/><path d="m9.8 8.4 4.4 4.4M14.2 8.4l-4.4 4.4"/>"##,
        "dns" => r##"<rect x="3.8" y="4.2" width="16.4" height="6.6" rx="1.8"/><rect x="3.8" y="13.2" width="16.4" height="6.6" rx="1.8"/><path d="M7.4 7.5h.1M7.4 16.5h.1M11 7.5h2M11 16.5h2"/>"##,
        "globe" => r##"<circle cx="12" cy="12" r="8.4"/><path d="M3.8 12h16.4"/><path d="M12 3.6c2.3 2.3 3.4 5.1 3.4 8.4s-1.1 6.1-3.4 8.4c-2.3-2.3-3.4-5.1-3.4-8.4S9.7 5.9 12 3.6z"/>"##,
        "parental" => r##"<circle cx="9" cy="8" r="3.2"/><path d="M3.6 19.6c0-3 2.4-5.4 5.4-5.4 1.3 0 2.5.5 3.4 1.2"/><path d="M15.4 15.4 20 20M20 15.4 15.4 20"/>"##,
        "code" => r##"<path d="m8.6 7.6-4.4 4.4 4.4 4.4M15.4 7.6l4.4 4.4-4.4 4.4M13.6 5l-3.2 14"/>"##,
        "browser" => r##"<rect x="3.3" y="5" width="17.4" height="14" rx="1.5"/><path d="M3.5 8.7h17"/><path d="M4.2 20.3L19.8 3.7"/>"##,
        "search" => r##"<circle cx="10.8" cy="10.8" r="6.4"/><path d="M15.5 15.5l4.7 4.7"/>"##,
        "upload" => r##"<path d="M12 15.5V4.5M7.5 9 12 4.5 16.5 9"/><path d="M4.5 14.5v3.2a1.8 1.8 0 0 0 1.8 1.8h11.4a1.8 1.8 0 0 0 1.8-1.8v-3.2"/>"##,
        "calendar" => r##"<rect x="4" y="5.6" width="16" height="14.4" rx="2"/><path d="M4 10.1h16M8.2 3.5v4.2M15.8 3.5v4.2"/>"##,
        "filter" => r##"<path d="M4 6.5h16l-6.2 7.2v5.1l-3.6 1.7v-6.8z"/>"##,
        "kebab" => r##"<circle cx="12" cy="5.4" r="1.15" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.15" fill="currentColor" stroke="none"/><circle cx="12" cy="18.6" r="1.15" fill="currentColor" stroke="none"/>"##,
        "check" => r##"<path d="M4.6 12.6l4.8 4.8L19.4 7"/>"##,
        "spinner" => r##"<circle cx="12" cy="12" r="8.3"/><path d="M12 3.7a8.3 8.3 0 0 1 8.3 8.3" stroke-width="2.2"/>"##,
        "user" => r##"<circle cx="12" cy="8.2" r="3.6"/><path d="M4.8 20c0-3.6 3.2-6.2 7.2-6.2s7.2 2.6 7.2 6.2"/>"##,
        "chat" => r##"<path d="M20 14.6c0 1-.8 1.8-1.8 1.8H9.2L4.6 20V6.2c0-1 .8-1.8 1.8-1.8h11.8c1 0 1.8.8 1.8 1.8z"/><path d="M8.6 9.2h6.8M8.6 12.4h4.4"/>"##,
        "info" => r##"<circle cx="12" cy="12" r="8.4"/><path d="M12 11v5.2"/><path d="M12 7.8h.01" stroke-width="2.4"/>"##,
        "tray" => r##"<rect x="4.8" y="6" width="14.4" height="12" rx="1.5"/><path d="M8.8 6v4h6.4V6"/><path d="M9.3 12.4l5.4 5.2M14.7 12.4l-5.4 5.2"/>"##,
        "download" => r##"<path d="M12 4v11"/><path d="m7.6 10.8 4.4 4.4 4.4-4.4"/><path d="M4.6 19.6h14.8"/>"##,
        "plus" => r##"<path d="M12 4.5v15M4.5 12h15"/>"##,
        "minus" => r##"<path d="M4.5 12h15"/>"##,
        "pencil" => r##"<path d="M4.4 19.6 5.3 16 16.1 5.2a1.9 1.9 0 0 1 2.7 2.7L8 18.7z"/><path d="m14.4 6.9 2.7 2.7"/>"##,
        "settings2" => r##"<circle cx="12" cy="12" r="2.7"/><path d="M12 3.2v2.2M12 18.6v2.2M3.2 12h2.2M18.6 12h2.2M5.8 5.8l1.6 1.6M16.6 16.6l1.6 1.6M18.2 5.8l-1.6 1.6M7.4 16.6l-1.6 1.6"/>"##,
        "chevron" => r##"<path d="M6 4l5 5-5 5"/>"##,
        "clock" => r##"<circle cx="12" cy="12" r="8.2"/><path d="M12 7.3v5.1l3.4 2"/>"##,
        "bell" => r##"<path d="M6.2 9.8a5.8 5.8 0 0 1 11.6 0c0 4.2 1.7 5.6 1.7 5.6H4.5s1.7-1.4 1.7-5.6z"/><path d="M10 18.6a2.2 2.2 0 0 0 4 0"/>"##,
        "close" => r##"<path d="M6 6l12 12M18 6L6 18"/>"##,
        "lock" => r##"<rect x="4.6" y="10.4" width="14.8" height="10" rx="2.4"/><path d="M8.2 10.4V7.9a3.8 3.8 0 0 1 7.6 0v2.5"/><path d="M12 14.4v2.1"/>"##,
        "sliders" => r##"<path d="M4 7h8.5M16.5 7H20M4 17h3.5M11.5 17H20"/><circle cx="14.5" cy="7" r="2.1"/><circle cx="9.5" cy="17" r="2.1"/>"##,
        "sparkle" => r##"<path d="M12 3.5c.5 4.3 2.7 6.6 7 7-4.3.5-6.5 2.7-7 7-.5-4.3-2.7-6.5-7-7 4.3-.4 6.5-2.7 7-7z"/>"##,
        "power" => r##"<path d="M12 3.8v7.4"/><path d="M7.2 6.6a7.6 7.6 0 1 0 9.6 0"/>"##,
        "pin" => r##"<path d="M9.2 3.8h5.6l-.9 5.4 3.3 3.1v1.6H6.8v-1.6l3.3-3.1z"/><path d="M12 13.9v6.3"/>"##,
        "panel" => r##"<rect x="3.8" y="4.4" width="16.4" height="15.2" rx="2.6"/><path d="M9.4 4.4v15.2"/>"##,
        _ => "",
    }
}

const HEAD: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">"##;

/// A complete SVG document for a named icon.
pub fn document(name: &str) -> String {
    format!("{HEAD}{}</svg>", inner(name).replace("currentColor", "#ffffff"))
}

/// One-off glyphs that are not 24px stroke icons.
pub fn special(name: &str) -> Option<&'static str> {
    Some(match name {
        "chevron-row" => r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 15" fill="none" stroke="#ffffff" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M1.5 1.5L7 7.5l-5.5 6"/></svg>"##,
        "caret" => r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 8" fill="none" stroke="#ffffff" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><path d="M1 1l5 5 5-5"/></svg>"##,
        "logo" => r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 26 30"><path d="M13 1.5c4.4 1.9 8.2 2.4 11.2 3v9.2c0 6.1-4.6 10.1-11.2 12.4C6.4 23.8 1.8 19.8 1.8 13.7V4.5c3-.6 6.8-1.1 11.2-3z" fill="#ffffff"/></svg>"##,
        "logo-check" => r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 26 30"><path d="M8.1 14.8l3.3 3.4 6.4-7" fill="none" stroke="#ffffff" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/></svg>"##,
        "cap-min" => r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M0 5h10" stroke="#ffffff" stroke-width="1.2"/></svg>"##,
        "cap-max" => r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect x="0.5" y="0.5" width="9" height="9" fill="none" stroke="#ffffff" stroke-width="1"/></svg>"##,
        "cap-restore" => r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect x="0.5" y="2.5" width="7" height="7" fill="none" stroke="#ffffff" stroke-width="1"/><path d="M2.5 2.5V0.5h7v7h-2" fill="none" stroke="#ffffff" stroke-width="1"/></svg>"##,
        "cap-close" => r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M0 0l10 10M10 0L0 10" stroke="#ffffff" stroke-width="1"/></svg>"##,
        "rail-panel" => r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><rect x="3.8" y="4.4" width="16.4" height="15.2" rx="2.6"/><path d="M9.4 4.4v15.2"/></svg>"##,
        "rail-arrow" => r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="m15.6 10-2 2 2 2"/></svg>"##,
        "search-bar" => r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.7" stroke-linecap="round"><circle cx="10.8" cy="10.8" r="6.4"/><path d="M15.5 15.5l4.7 4.7"/></svg>"##,
        "bell-bar" => r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M6.3 9.6a5.7 5.7 0 0 1 11.4 0c0 4 1.6 5.2 1.6 5.2H4.7s1.6-1.2 1.6-5.2z"/><path d="M10 18.2a2.1 2.1 0 0 0 4 0"/></svg>"##,
        "gear-bar" => r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.9l.1.1-2.8 2.8-.1-.1a1.7 1.7 0 0 0-1.9-.3 1.7 1.7 0 0 0-1 1.6v.2h-4v-.2a1.7 1.7 0 0 0-1-1.6 1.7 1.7 0 0 0-1.9.3l-.1.1L4.2 17l.1-.1a1.7 1.7 0 0 0 .3-1.9 1.7 1.7 0 0 0-1.6-1H2.8v-4H3a1.7 1.7 0 0 0 1.6-1 1.7 1.7 0 0 0-.3-1.9L4.2 7 7 4.2l.1.1a1.7 1.7 0 0 0 1.9.3 1.7 1.7 0 0 0 1-1.6v-.2h4V3a1.7 1.7 0 0 0 1 1.6 1.7 1.7 0 0 0 1.9-.3l.1-.1L19.8 7l-.1.1a1.7 1.7 0 0 0-.3 1.9 1.7 1.7 0 0 0 1.6 1h.2v4H21a1.7 1.7 0 0 0-1.6 1z"/></svg>"##,
        "browser-art" => r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" fill="none"><rect x="8" y="12" width="40" height="38" rx="3" stroke="#ffffff" stroke-width="2.2"/><path d="M8 21h40" stroke="#ffffff" stroke-width="2.2"/><circle cx="13" cy="16.5" r="1.3" fill="#ffffff"/><circle cx="18" cy="16.5" r="1.3" fill="#ffffff"/></svg>"##,
        _ => return None,
    })
}

fn source(name: &str) -> (&'static str, &'static [u8]) {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, (&'static str, &'static [u8])>>> = OnceLock::new();
    let mut map = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = map.get(name) {
        return *v;
    }
    // Built once per icon name (a fixed, small set) and kept for the app's life.
    let (uri, doc) = match special(name) {
        Some(doc) => (format!("bytes://cn/{name}.svg"), doc.to_string()),
        None => (format!("bytes://cn/i-{name}.svg"), document(name)),
    };
    let v: (&'static str, &'static [u8]) = (Box::leak(uri.into_boxed_str()), Box::leak(doc.into_bytes().into_boxed_slice()));
    map.insert(name.to_string(), v);
    v
}

/// Paint an icon (named PATHS icon or special glyph) tinted `color` in `rect`.
pub fn paint(ui: &egui::Ui, name: &str, rect: Rect, color: Color32) {
    let (uri, bytes) = source(name);
    egui::Image::from_bytes(uri, bytes)
        .tint(color)
        .fit_to_exact_size(rect.size())
        .paint_at(ui, rect);
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_nav_icon_exists() {
        for n in ["home", "shield", "lock", "grid", "sliders", "panel", "eyeoff", "adblock", "dns", "annoy", "globe", "parental", "code", "browser", "download"] {
            assert!(!super::inner(n).is_empty(), "{n}");
        }
    }
}
