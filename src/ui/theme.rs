//! Design tokens, fonts and text helpers. These values were ported from the
//! retired web UI's stylesheet and are now the source of truth for the
//! design system (see DESIGN.md).

use eframe::egui::{
    self, text::LayoutJob, Color32, FontData, FontDefinitions, FontFamily, FontId, Galley, TextFormat,
};
use std::sync::Arc;

pub const DEFAULT_ACCENT: &str = "#3ddc97";

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Palette {
    pub dark: bool,
    pub rail: Color32,
    pub rail_line: Color32,
    pub bg: Color32,
    pub bg_fe: Color32,
    pub s1: Color32,
    pub s2: Color32,
    pub s3: Color32,
    pub line: Color32,
    pub line2: Color32,
    pub line_strong: Color32,
    pub text: Color32,
    pub text2: Color32,
    pub text3: Color32,
    pub accent: Color32,
    pub accent_contrast: Color32,
    pub accent_ink: Color32,
    pub accent_soft: Color32,
    pub accent_line: Color32,
    pub accent_text: Color32,
    pub bad: Color32,
    pub warn: Color32,
    pub info: Color32,
}

pub fn hex(s: &str) -> Color32 {
    let s = s.trim_start_matches('#');
    let p = |i: usize| u8::from_str_radix(s.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    Color32::from_rgb(p(0), p(2), p(4))
}

/// `color-mix(in srgb, c p%, transparent)`.
pub fn alpha(c: Color32, a: f32) -> Color32 {
    // Premultiply in gamma space, as browsers composite. egui's
    // from_rgba_unmultiplied premultiplies in linear space, which makes a
    // 13% tint over a dark surface look like ~40%.
    let a = a.clamp(0.0, 1.0);
    let k = if c.a() == 0 { 0.0 } else { a * 255.0 / c.a() as f32 };
    let ch = |v: u8| (v as f32 * k).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_premultiplied(ch(c.r()), ch(c.g()), ch(c.b()), (a * 255.0).round() as u8)
}

/// Mix two opaque colours (`color-mix(in srgb, a t, b)`), t = share of a.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 * t + y as f32 * (1.0 - t)).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Multiply a colour's alpha (for fades).
pub fn fade(c: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |v: u8| (v as f32 * t).round() as u8;
    Color32::from_rgba_premultiplied(ch(c.r()), ch(c.g()), ch(c.b()), ch(c.a()))
}

pub fn normalized_accent(value: &str) -> String {
    let v = value.trim();
    let ok = v.len() == 7 && v.starts_with('#') && v[1..].chars().all(|c| c.is_ascii_hexdigit());
    if ok && !v.eq_ignore_ascii_case("#22e48a") {
        v.to_string()
    } else {
        DEFAULT_ACCENT.to_string()
    }
}

/// Text colour on an accent fill: whichever of white or near-black has the
/// higher WCAG contrast ratio (`accentContrast` in app.js).
fn accent_contrast(c: Color32) -> Color32 {
    let ch = |v: u8| {
        let c = v as f32 / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let lum = 0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b());
    let white = 1.05 / (lum + 0.05);
    let dark = (lum + 0.05) / (0.003 + 0.05);
    if white > dark {
        Color32::WHITE
    } else {
        hex("#05130b")
    }
}

fn darken(c: Color32, amount: f32) -> Color32 {
    let d = |v: u8| ((v as f32) * (1.0 - amount)).round().max(0.0) as u8;
    Color32::from_rgb(d(c.r()), d(c.g()), d(c.b()))
}

impl Palette {
    pub fn new(dark: bool, accent_hex: &str) -> Self {
        let accent = hex(&normalized_accent(accent_hex));
        let accent_ink = darken(accent, 0.45);
        let accent_contrast = accent_contrast(accent);
        if dark {
            Palette {
                dark,
                rail: hex("#0b1d1a"),
                rail_line: hex("#17302b"),
                bg: hex("#0f1619"),
                bg_fe: hex("#0d1316"),
                s1: hex("#141d21"),
                s2: hex("#1a252a"),
                s3: hex("#223035"),
                line: hex("#1e2a2f"),
                line2: hex("#29373d"),
                line_strong: hex("#3b4c53"),
                text: hex("#e8efed"),
                text2: hex("#a8b7b4"),
                text3: hex("#7f908c"),
                accent,
                accent_contrast,
                accent_ink,
                accent_soft: alpha(accent, 0.13),
                accent_line: alpha(accent, 0.38),
                accent_text: accent,
                bad: hex("#f2705e"),
                warn: hex("#e9b949"),
                info: hex("#6db3f2"),
            }
        } else {
            Palette {
                dark,
                rail: hex("#e4efeb"),
                rail_line: hex("#cfe0d9"),
                bg: hex("#f4f7f6"),
                bg_fe: hex("#eef3f1"),
                s1: hex("#ffffff"),
                s2: hex("#eef3f1"),
                s3: hex("#e1eae7"),
                line: hex("#e2e9e6"),
                line2: hex("#d2dcd8"),
                line_strong: hex("#b3c1bc"),
                text: hex("#11201b"),
                text2: hex("#475954"),
                text3: hex("#5f716b"),
                accent,
                accent_contrast,
                accent_ink,
                accent_soft: alpha(accent, 0.16),
                accent_line: alpha(accent_ink, 0.45),
                accent_text: accent_ink,
                bad: hex("#c7412f"),
                warn: hex("#9a6a00"),
                info: hex("#2c6fb3"),
            }
        }
    }

    /// `--shadow-pop`: the shadow under menus and dialogs.
    pub fn shadow_pop(&self) -> [egui::epaint::Shadow; 2] {
        let a = if self.dark { (115u8, 77u8) } else { (41, 20) };
        let tint = if self.dark { (0, 0, 0) } else { (16, 40, 32) };
        [
            egui::epaint::Shadow {
                offset: [0, 18],
                blur: 48,
                spread: 0,
                color: alpha(Color32::from_rgb(tint.0, tint.1, tint.2), a.0 as f32 / 255.0),
            },
            egui::epaint::Shadow {
                offset: [0, 2],
                blur: 6,
                spread: 0,
                color: alpha(Color32::from_rgb(tint.0, tint.1, tint.2), a.1 as f32 / 255.0),
            },
        ]
    }
}

// ---- Radii ----
pub const R: f32 = 8.0;
/// Chromium's default `::placeholder` colour (#757575), used where the web
/// sets none (textareas and modal URL fields).
pub const PLACEHOLDER: Color32 = Color32::from_rgb(117, 117, 117);
pub const R_LG: f32 = 12.0;

// ---- Fonts ----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum W {
    Regular,
    /// CSS 500 (Segoe UI Variable only; static Segoe UI has no Medium).
    Medium,
    Semibold,
    /// CSS 650: the web's headings (page, section and dialog titles).
    Heading,
    Bold,
    /// Consolas: what the web's `Consolas, "Cascadia Mono", monospace` resolves to.
    Mono,
    /// Cascadia Mono, for the few web styles that name it first.
    Cascadia,
}

pub fn family(w: W) -> FontFamily {
    match w {
        W::Regular => FontFamily::Proportional,
        W::Medium => FontFamily::Name("medium".into()),
        W::Semibold => FontFamily::Name("semibold".into()),
        W::Heading => FontFamily::Name("heading".into()),
        W::Bold => FontFamily::Name("bold".into()),
        W::Mono => FontFamily::Monospace,
        W::Cascadia => FontFamily::Name("cascadia".into()),
    }
}

pub fn font(size: f32, w: W) -> FontId {
    FontId::new(size, family(w))
}

fn read_font(dir: &std::path::Path, names: &[&str]) -> Option<Vec<u8>> {
    names.iter().find_map(|n| std::fs::read(dir.join(n)).ok())
}

/// Segoe UI (the same system face the web UI asks for) in three weights,
/// Consolas and Cascadia Mono for code and domains, and Segoe UI Symbol/Emoji as fallbacks.
pub fn install_fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let windir = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
    let fonts = windir.join("Fonts");
    let mut add = |key: &str, names: &[&str]| -> bool {
        if let Some(bytes) = read_font(&fonts, names) {
            defs.font_data.insert(key.to_string(), Arc::new(FontData::from_owned(bytes)));
            true
        } else {
            false
        }
    };
    // The web UI asks for "Segoe UI Variable Text" first; its weights come
    // from the variable face (epaint is patched to pin axes named in the
    // key). Static Segoe UI stands in where the variable face is missing.
    // "Segoe UI Variable Text" is the face's opsz 10.5 instance.
    let opsz = 10.5;
    let var = read_font(&fonts, &["SegUIVar.ttf"]);
    let vkey = |w: u32| format!("segvar@wght={w},opsz={opsz}");
    let mut var_data = Vec::new();
    if let Some(bytes) = &var {
        for w in [400, 500, 600, 650, 700] {
            var_data.push((vkey(w), Arc::new(FontData::from_owned(bytes.clone()))));
        }
    }
    let (regular, semi, bold) = if var.is_some() {
        (true, true, true)
    } else {
        (add("segoe", &["segoeui.ttf"]), add("segoe-sb", &["seguisb.ttf", "segoeuib.ttf"]), add("segoe-b", &["segoeuib.ttf", "seguisb.ttf"]))
    };
    // Without the variable face, 500 falls back to Regular and 650 to Bold.
    let (k_reg, k_med, k_sb, k_h, k_b) = if var.is_some() {
        (vkey(400), vkey(500), vkey(600), vkey(650), vkey(700))
    } else {
        ("segoe".into(), "segoe".into(), "segoe-sb".into(), "segoe-b".into(), "segoe-b".into())
    };
    let mono = add("mono", &["consola.ttf", "CascadiaMono.ttf"]);
    let cascadia = add("cascadia", &["CascadiaMono.ttf", "consola.ttf"]);
    let sym = add("symbol", &["seguisym.ttf"]);
    let emoji = add("emoji", &["seguiemj.ttf"]);

    let fallbacks: Vec<String> = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let chain = |first: Option<&str>| -> Vec<String> {
        let mut v = Vec::new();
        if let Some(f) = first {
            v.push(f.to_string());
        }
        if sym {
            v.push("symbol".into());
        }
        if emoji {
            v.push("emoji".into());
        }
        v.extend(fallbacks.iter().cloned());
        v
    };
    let reg = chain(regular.then_some(k_reg.as_str()));
    let md = chain(regular.then_some(k_med.as_str()));
    let sb = chain(if semi { Some(k_sb.as_str()) } else if regular { Some(k_reg.as_str()) } else { None });
    let bd = chain(if bold { Some(k_b.as_str()) } else if semi { Some(k_sb.as_str()) } else { None });
    let hd = chain(if bold { Some(k_h.as_str()) } else if semi { Some(k_sb.as_str()) } else { None });
    let mut mn = chain(mono.then_some("mono"));
    if let Some(m) = defs.families.get(&FontFamily::Monospace) {
        mn.extend(m.iter().cloned());
    }
    defs.families.insert(FontFamily::Proportional, reg);
    defs.font_data.extend(var_data);
    defs.families.insert(FontFamily::Name("medium".into()), md);
    defs.families.insert(FontFamily::Name("semibold".into()), sb);
    defs.families.insert(FontFamily::Name("bold".into()), bd);
    defs.families.insert(FontFamily::Name("heading".into()), hd);
    let mut cs = chain(if cascadia { Some("cascadia") } else if mono { Some("mono") } else { None });
    cs.extend(mn.iter().cloned());
    defs.families.insert(FontFamily::Name("cascadia".into()), cs);
    defs.families.insert(FontFamily::Monospace, mn);
    ctx.set_fonts(defs);
}

// ---- Text ----

/// A single-style text run, with CSS-like letter spacing.
pub struct Txt<'a> {
    pub text: &'a str,
    pub size: f32,
    pub w: W,
    pub color: Color32,
    pub spacing: f32,
    pub wrap: Option<f32>,
    pub line_height: Option<f32>,
}

pub fn txt(text: &str, size: f32, w: W, color: Color32) -> Txt<'_> {
    Txt { text, size, w, color, spacing: 0.0, wrap: None, line_height: None }
}

impl<'a> Txt<'a> {
    pub fn spacing(mut self, s: f32) -> Self {
        self.spacing = s;
        self
    }
    pub fn wrap(mut self, width: f32) -> Self {
        self.wrap = Some(width);
        self
    }
    pub fn lh(mut self, lh: f32) -> Self {
        self.line_height = Some(lh);
        self
    }
    pub fn galley(&self, ctx: &egui::Context) -> Arc<Galley> {
        let mut job = LayoutJob::default();
        job.append(
            self.text,
            0.0,
            TextFormat {
                font_id: font(self.size, self.w),
                color: self.color,
                extra_letter_spacing: self.spacing,
                line_height: self.line_height,
                ..Default::default()
            },
        );
        if let Some(w) = self.wrap {
            job.wrap.max_width = w;
        } else {
            job.wrap.max_width = f32::INFINITY;
        }
        ctx.fonts(|f| f.layout_job(job))
    }
}

/// Truncate a galley to `width` with an ellipsis (`text-overflow: ellipsis`).
pub fn ellipsize(ctx: &egui::Context, t: &Txt, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    job.append(
        t.text,
        0.0,
        TextFormat {
            font_id: font(t.size, t.w),
            color: t.color,
            extra_letter_spacing: t.spacing,
            line_height: t.line_height,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    ctx.fonts(|f| f.layout_job(job))
}

/// `fmt()` from core.js: 999, 1.2k, 3.4M.
pub fn fmt(n: u64) -> String {
    if n < 1000 {
        return n.to_string();
    }
    let trim = |v: f64| {
        if (v - v.trunc()).abs() < 1e-9 {
            format!("{}", v as i64)
        } else {
            format!("{v:.1}")
        }
    };
    if n >= 1_000_000 {
        return format!("{}M", trim((n as f64 / 100_000.0).round() / 10.0));
    }
    format!("{}k", trim((n as f64 / 100.0).round() / 10.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fmt_matches_core_js() {
        assert_eq!(fmt(999), "999");
        assert_eq!(fmt(1000), "1k");
        assert_eq!(fmt(1700), "1.7k");
        assert_eq!(fmt(1_250_000), "1.3M");
    }
    #[test]
    fn accent_migrates_old_default() {
        assert_eq!(normalized_accent("#22e48a"), DEFAULT_ACCENT);
        assert_eq!(normalized_accent("#4c8dff"), "#4c8dff");
        assert_eq!(normalized_accent("nope"), DEFAULT_ACCENT);
    }
}

#[cfg(test)]
mod font_tests {
    use eframe::egui;

    /// The vendored epaint keeps fractional font scales and pen positions,
    /// so text is as wide as the font says (a browser sets it so too).
    #[test]
    #[ignore = "reads C:\\Windows\\Fonts"]
    fn text_width_matches_the_font() {
        let ctx = egui::Context::default();
        super::install_fonts(&ctx);
        let _ = ctx.run(Default::default(), |_| {});
        // Sum of Segoe UI (Variable) advances at 14 px: 222.35.
        let g = super::txt("limits the rule to scripts and images.", 14.0, super::W::Regular, egui::Color32::WHITE).galley(&ctx);
        assert!((g.size().x - 222.35).abs() < 1.0, "width {}", g.size().x);
    }
}
