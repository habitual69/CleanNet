//! Service logos for Parental control (src/ui/brands/). Single-colour marks
//! are from Simple Icons (CC0), ChatGPT and Skype from SVG Logos (CC0), and
//! Minecraft, Xbox, Hulu, Prime Video, Disney+ and Amazon are the services'
//! own site icons. Each is a trademark of its owner, shown only to name the
//! service being blocked.

use eframe::egui::{self, Color32, Rect, Ui};

enum Mark {
    /// White glyph, tinted to contrast with the tile.
    Mono(&'static [u8]),
    /// Full-colour vector logo, drawn as is.
    Color(&'static [u8]),
    /// Full-colour app icon that fills the tile.
    Raster(&'static [u8]),
}

macro_rules! svg {
    ($id:literal) => {
        Mark::Mono(include_bytes!(concat!("brands/", $id, ".svg")))
    };
}

fn mark(id: &str) -> Option<(&'static str, Mark)> {
    Some(match id {
        "tiktok" => ("bytes://brand/tiktok.svg", svg!("tiktok")),
        "instagram" => ("bytes://brand/instagram.svg", svg!("instagram")),
        "x" => ("bytes://brand/x.svg", svg!("x")),
        "tinder" => ("bytes://brand/tinder.svg", svg!("tinder")),
        "snapchat" => ("bytes://brand/snapchat.svg", svg!("snapchat")),
        "facebook" => ("bytes://brand/facebook.svg", svg!("facebook")),
        "reddit" => ("bytes://brand/reddit.svg", svg!("reddit")),
        "youtube" => ("bytes://brand/youtube.svg", svg!("youtube")),
        "telegram" => ("bytes://brand/telegram.svg", svg!("telegram")),
        "roblox" => ("bytes://brand/roblox.svg", svg!("roblox")),
        "tumblr" => ("bytes://brand/tumblr.svg", svg!("tumblr")),
        "twitch" => ("bytes://brand/twitch.svg", svg!("twitch")),
        "discord" => ("bytes://brand/discord.svg", svg!("discord")),
        "vk" => ("bytes://brand/vk.svg", svg!("vk")),
        "fortnite" => ("bytes://brand/fortnite.svg", svg!("fortnite")),
        "9gag" => ("bytes://brand/9gag.svg", svg!("9gag")),
        "lol" => ("bytes://brand/lol.svg", svg!("lol")),
        "dailymotion" => ("bytes://brand/dailymotion.svg", svg!("dailymotion")),
        "pinterest" => ("bytes://brand/pinterest.svg", svg!("pinterest")),
        "messenger" => ("bytes://brand/messenger.svg", svg!("messenger")),
        "bereal" => ("bytes://brand/bereal.svg", svg!("bereal")),
        "vimeo" => ("bytes://brand/vimeo.svg", svg!("vimeo")),
        "mastodon" => ("bytes://brand/mastodon.svg", svg!("mastodon")),
        "netflix" => ("bytes://brand/netflix.svg", svg!("netflix")),
        "steam" => ("bytes://brand/steam.svg", svg!("steam")),
        "imgur" => ("bytes://brand/imgur.svg", svg!("imgur")),
        "blizzard" => ("bytes://brand/blizzard.svg", svg!("blizzard")),
        "psn" => ("bytes://brand/psn.svg", svg!("psn")),
        "hbomax" => ("bytes://brand/hbomax.svg", svg!("hbomax")),
        "signal" => ("bytes://brand/signal.svg", svg!("signal")),
        "googlechat" => ("bytes://brand/googlechat.svg", svg!("googlechat")),
        "ebay" => ("bytes://brand/ebay.svg", svg!("ebay")),
        "spotify" => ("bytes://brand/spotify.svg", svg!("spotify")),
        "whatsapp" => ("bytes://brand/whatsapp.svg", svg!("whatsapp")),
        "zoom" => ("bytes://brand/zoom.svg", svg!("zoom")),
        "chatgpt" => ("bytes://brand/chatgpt.svg", svg!("chatgpt")),
        "skype" => ("bytes://brand/skype.svg", Mark::Color(include_bytes!("brands/skype.svg"))),
        "minecraft" => ("bytes://brand/minecraft.png", Mark::Raster(include_bytes!("brands/minecraft.png"))),
        "xbox" => ("bytes://brand/xbox.png", Mark::Raster(include_bytes!("brands/xbox.png"))),
        "hulu" => ("bytes://brand/hulu.png", Mark::Raster(include_bytes!("brands/hulu.png"))),
        "primevideo" => ("bytes://brand/primevideo.png", Mark::Raster(include_bytes!("brands/primevideo.png"))),
        "disneyplus" => ("bytes://brand/disneyplus.png", Mark::Raster(include_bytes!("brands/disneyplus.png"))),
        "amazon" => ("bytes://brand/amazon.png", Mark::Raster(include_bytes!("brands/amazon.png"))),
        _ => return None,
    })
}

#[cfg(test)]
fn has(id: &str) -> bool {
    mark(id).is_some()
}

/// A dark or light glyph colour that reads on `bg`.
pub fn ink_on(bg: Color32) -> Color32 {
    let lum = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if lum > 170.0 {
        Color32::from_rgb(17, 24, 22)
    } else {
        Color32::WHITE
    }
}

/// The service's app-icon style tile: brand colour with its mark. Returns
/// false when there is no mark for `id` (nothing painted).
pub fn paint(ui: &Ui, id: &str, rect: Rect, color: Color32, outline: Color32) -> bool {
    let Some((uri, m)) = mark(id) else { return false };
    let radius: f32 = (rect.width() * 0.24).round();
    let painter = ui.painter();
    match m {
        Mark::Mono(bytes) => {
            painter.rect_filled(rect, radius, color);
            // Wordmarks (eBay, Zoom) are wide: let them use more of the tile.
            let inset = if matches!(id, "ebay" | "zoom") { 0.1 } else { 0.22 };
            let g = rect.shrink(rect.width() * inset);
            egui::Image::from_bytes(uri, bytes).tint(ink_on(color)).fit_to_exact_size(g.size()).paint_at(ui, g);
        }
        Mark::Color(bytes) => {
            painter.rect_filled(rect, radius, Color32::WHITE);
            let g = rect.shrink(rect.width() * 0.17);
            egui::Image::from_bytes(uri, bytes).fit_to_exact_size(g.size()).paint_at(ui, g);
        }
        Mark::Raster(bytes) => {
            painter.rect_filled(rect, radius, Color32::WHITE);
            egui::Image::from_bytes(uri, bytes).corner_radius(radius).fit_to_exact_size(rect.size()).paint_at(ui, rect);
        }
    }
    painter.rect_stroke(rect, radius, egui::Stroke::new(1.0_f32, outline), egui::StrokeKind::Inside);
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_service_has_a_mark() {
        for s in crate::catalog::SERVICES {
            assert!(super::has(s.id), "{} has no logo", s.id);
        }
    }
}
