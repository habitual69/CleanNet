//! Parental control's catalogue: services (websites, apps and games) with the
//! domains they use, categories built from them, and the downloaded lists
//! some categories use. Domains block their subdomains too; `name.*` blocks
//! a name under every top-level domain.

/// A website, app or game Parental control can block.
/// `color` is the tile behind the service's mark (src/ui/brands/<id>.svg or
/// .png, drawn by `brands::paint`).
pub struct Service {
    pub id: &'static str,
    pub name: &'static str,
    /// Tile colour (0xRRGGBB) behind the service's initial.
    pub color: u32,
    pub domains: &'static [&'static str],
}

const fn svc(id: &'static str, name: &'static str, color: u32, domains: &'static [&'static str]) -> Service {
    Service { id, name, color, domains }
}

pub const SERVICES: &[Service] = &[
    svc("tiktok", "TikTok", 0x000000, &["tiktok.com", "tiktokv.com", "tiktokv.us", "tiktokcdn.com", "tiktokcdn-us.com", "tiktokcdn-eu.com", "tiktokw.us", "ttwstatic.com", "byteoversea.com", "ibytedtos.com", "ibyteimg.com", "musical.ly", "tiktok.us"]),
    svc("instagram", "Instagram", 0xff0069, &["instagram.com", "cdninstagram.com", "ig.me", "instagr.am", "instagram.net"]),
    svc("x", "X", 0x000000, &["x.com", "twitter.com", "twimg.com", "t.co", "twttr.com", "twitter.co"]),
    svc("tinder", "Tinder", 0xfe3c72, &["tinder.com", "gotinder.com", "tindersparks.com"]),
    svc("snapchat", "Snapchat", 0xfffc00, &["snapchat.com", "snap.com", "sc-cdn.net", "sc-static.net", "snapkit.com", "bitmoji.com", "snap-dev.net"]),
    svc("facebook", "Facebook", 0x0866ff, &["facebook.com", "fb.com", "fbcdn.net", "facebook.net", "fb.me", "fbsbx.com", "fb.watch", "facebook.de", "fb.gg"]),
    svc("reddit", "Reddit", 0xff4500, &["reddit.com", "redd.it", "redditmedia.com", "redditstatic.com", "reddituploads.com", "reddit.map.fastly.net"]),
    svc("youtube", "YouTube", 0xff0000, &["youtube.com", "youtu.be", "ytimg.com", "googlevideo.com", "youtube-nocookie.com", "youtubei.googleapis.com", "youtube.googleapis.com", "yt.be", "yt3.ggpht.com", "youtubekids.com"]),
    svc("telegram", "Telegram", 0x26a5e4, &["telegram.org", "t.me", "telegram.me", "telegra.ph", "telesco.pe", "tdesktop.com", "telegram.dog"]),
    svc("roblox", "Roblox", 0x111111, &["roblox.com", "rbxcdn.com", "rbx.com", "robloxlabs.com", "roblox.qq.com", "rbxinfra.com"]),
    svc("tumblr", "Tumblr", 0x36465d, &["tumblr.com", "tumblr.co"]),
    svc("twitch", "Twitch", 0x9146ff, &["twitch.tv", "ttvnw.net", "jtvnw.net", "twitchcdn.net", "twitchsvc.net", "ext-twitch.tv", "twitch.a2z.com"]),
    svc("discord", "Discord", 0x5865f2, &["discord.com", "discord.gg", "discordapp.com", "discordapp.net", "discord.media", "discordcdn.com", "discord.new", "discord.gift", "dis.gd", "discordstatus.com"]),
    svc("vk", "VK", 0x0077ff, &["vk.com", "vk.me", "vkontakte.ru", "userapi.com", "vk-cdn.net", "vkuser.net", "vkuseraudio.net", "vkuservideo.net", "vk.ru", "vkvideo.ru"]),
    svc("fortnite", "Fortnite", 0x9d4dbb, &["fortnite.com", "epicgames.com", "epicgames.dev", "epicgamescdn.com"]),
    svc("9gag", "9GAG", 0x000000, &["9gag.com", "9cache.com"]),
    svc("lol", "League of Legends", 0xc89b3c, &["leagueoflegends.com", "riotgames.com", "riotcdn.net", "lolstatic.com", "lolesports.com", "pvp.net", "leagueoflegends.co.kr"]),
    svc("dailymotion", "Dailymotion", 0x0d0d0d, &["dailymotion.com", "dmcdn.net", "dm-event.net", "dai.ly", "dmxleo.com"]),
    svc("minecraft", "Minecraft", 0x62b47a, &["minecraft.net", "mojang.com", "minecraftservices.com", "minecraft-services.net", "minecraftshop.com"]),
    svc("pinterest", "Pinterest", 0xe60023, &["pinterest.*", "pinimg.com", "pin.it", "pinterest.co.uk", "pinterest.com.au"]),
    svc("messenger", "Messenger", 0x0866ff, &["messenger.com", "m.me", "msngr.com"]),
    svc("bereal", "BeReal", 0x000000, &["bereal.com", "bere.al", "bereal.team"]),
    svc("vimeo", "Vimeo", 0x1ab7ea, &["vimeo.com", "vimeocdn.com", "player.vimeo.com", "vimeo.tv"]),
    svc("mastodon", "Mastodon", 0x6364ff, &["joinmastodon.org", "mastodon.social", "mastodon.online", "mstdn.social", "mastodon.world", "mas.to", "mastodon.cloud"]),
    svc("netflix", "Netflix", 0xe50914, &["netflix.com", "netflix.net", "nflxext.com", "nflximg.com", "nflximg.net", "nflxso.net", "nflxvideo.net", "nflxsearch.net"]),
    svc("xbox", "Xbox", 0x107c10, &["xbox.com", "xboxlive.com", "xboxab.com", "xboxservices.com", "xbox.live"]),
    svc("steam", "Steam", 0x171a21, &["steampowered.com", "steamcommunity.com", "steamstatic.com", "steamcontent.com", "steamserver.net", "steam-chat.com", "steamgames.com", "steamusercontent.com", "valvesoftware.com"]),
    svc("imgur", "Imgur", 0x1bb76e, &["imgur.com", "imgur.io"]),
    svc("blizzard", "Blizzard", 0x4381c3, &["blizzard.com", "battle.net", "battlenet.com.cn", "blizzard.cn", "blz-contentstack.com"]),
    svc("psn", "PlayStation Network", 0x0070d1, &["playstation.com", "playstation.net", "sonyentertainmentnetwork.com", "playstationnetwork.com", "psn.com"]),
    svc("hulu", "Hulu", 0x1ce783, &["hulu.com", "huluim.com", "hulustream.com", "hulu.tv"]),
    svc("primevideo", "Prime Video", 0x00a8e1, &["primevideo.com", "aiv-cdn.net", "aiv-delivery.net", "amazonvideo.com", "pv-cdn.net"]),
    svc("skype", "Skype", 0xffffff, &["skype.com", "skypeassets.com", "skype.net", "skypeforbusiness.com"]),
    svc("hbomax", "HBO Max", 0x000000, &["max.com", "hbomax.com", "hbo.com", "hbomaxcdn.com", "hbonow.com", "hbogo.com"]),
    svc("signal", "Signal", 0x3b45fd, &["signal.org", "signal.art", "signal.me", "signal.group", "whispersystems.org", "signal.tube"]),
    svc("disneyplus", "Disney+", 0x113ccf, &["disneyplus.com", "disney-plus.net", "dssott.com", "bamgrid.com", "disneystreaming.com", "disneyplus.co"]),
    svc("googlechat", "Google Chat", 0x00ac47, &["chat.google.com"]),
    svc("ebay", "eBay", 0xe53238, &["ebay.*", "ebaystatic.com", "ebayimg.com", "ebay.co.uk", "ebay.com.au", "ebaydesc.com"]),
    svc("spotify", "Spotify", 0x1ed760, &["spotify.com", "scdn.co", "spotifycdn.com", "spotify.link", "spotifycdn.net", "pscdn.co", "spoti.fi"]),
    svc("whatsapp", "WhatsApp", 0x25d366, &["whatsapp.com", "whatsapp.net", "wa.me", "whatsapp.biz"]),
    svc("amazon", "Amazon", 0xff9900, &["amazon.*", "amazon.co.uk", "amazon.com.au", "amazon.co.jp", "amazon.com.br", "amazon.com.mx", "amzn.to", "a.co"]),
    svc("chatgpt", "ChatGPT", 0x10a37f, &["chatgpt.com", "openai.com", "oaistatic.com", "oaiusercontent.com", "chat.com", "sora.com"]),
    svc("zoom", "Zoom", 0x0b5cff, &["zoom.us", "zoom.com", "zoomgov.com", "zoom.com.cn", "zoomcdn.com"]),
];

/// A category: services it contains, extra domains, and optionally a
/// downloaded list (stored filter id, URL).
pub struct Category {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub services: &'static [&'static str],
    pub domains: &'static [&'static str],
    pub list: Option<(&'static str, &'static str)>,
}

pub const CATEGORIES: &[Category] = &[
    Category {
        id: "dating",
        name: "Dating",
        desc: "Blocks dating websites and apps such as Tinder, Bumble and Hinge.",
        services: &["tinder"],
        domains: &["bumble.com", "bumble.net", "bumbleapp.com", "hinge.co", "okcupid.com", "match.com", "pof.com", "plentyoffish.com", "badoo.com", "badoocdn.com", "grindr.com", "grindr.net", "happn.com", "happn.fr", "zoosk.com", "eharmony.com", "coffeemeetsbagel.com", "hily.com", "feeld.co", "aisle.co", "trulymadly.com", "tantanapp.com", "meetme.com", "lovoo.com", "jdate.com", "elitesingles.com", "christianmingle.com", "taimi.com", "her.app", "boo.world", "lovoo.net"],
        list: None,
    },
    Category {
        id: "mixed",
        name: "Mixed-content platforms",
        desc: "Blocks platforms that allow pornography, including X, Reddit, Discord and Tumblr.",
        services: &["x", "reddit", "discord", "tumblr", "imgur"],
        domains: &["4chan.org", "4cdn.org", "4channel.org", "fansly.com", "kick.com", "erome.com", "redgifs.com", "rule34.xxx"],
        list: None,
    },
    Category {
        id: "piracy",
        name: "Piracy",
        desc: "Blocks P2P websites, torrent sites and streaming sites mainly used to share copyrighted content (HaGeZi Anti-Piracy list).",
        services: &[],
        domains: &[],
        list: Some(("parental-piracy", "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/anti.piracy.txt")),
    },
    Category {
        id: "gaming",
        name: "Online gaming",
        desc: "Blocks online games, game stores and gaming networks (Roblox, Fortnite, Steam, Xbox, PlayStation Network and more).",
        services: &["roblox", "fortnite", "minecraft", "steam", "xbox", "psn", "blizzard", "lol"],
        domains: &["ea.com", "origin.com", "ubisoft.com", "ubi.com", "ubisoftconnect.com", "gog.com", "gogalaxy.com", "nintendo.com", "nintendo.net", "miniclip.com", "poki.com", "crazygames.com", "y8.com", "friv.com", "kizi.com", "agame.com", "addictinggames.com", "coolmathgames.com", "valorant.com", "playvalorant.com", "pubg.com", "garena.com", "supercell.com", "clashofclans.com", "brawlstars.com", "rockstargames.com", "activision.com", "callofduty.com", "mihoyo.com", "hoyoverse.com", "genshin.hoyoverse.com", "wargaming.net", "worldoftanks.com", "itch.io", "kongregate.com", "armorgames.com", "battlefield.com", "playhearthstone.com", "amongus.com", "innersloth.com"],
        list: None,
    },
    Category {
        id: "social",
        name: "Social media",
        desc: "Blocks social networks such as Facebook, Instagram, TikTok, Snapchat, X and Reddit.",
        services: &["facebook", "instagram", "tiktok", "snapchat", "x", "reddit", "tumblr", "vk", "pinterest", "bereal", "mastodon", "9gag"],
        domains: &["linkedin.com", "licdn.com", "lnkd.in", "threads.net", "threads.com", "ok.ru", "weibo.com", "weibo.cn", "bsky.app", "bsky.social", "likee.video", "lemon8-app.com", "quora.com", "ask.fm", "yubo.live", "wattpad.com", "kuaishou.com", "douyin.com", "xiaohongshu.com", "mewe.com", "gab.com", "truthsocial.com", "clubhouse.com", "vero.co", "flickr.com", "deviantart.com", "periscope.tv", "triller.co", "sharechat.com", "mojapp.in", "koo.in"],
        list: None,
    },
    Category {
        id: "remote",
        name: "Remote access tools",
        desc: "Blocks tools such as AnyDesk and TeamViewer that allow remote control of a device and are often misused in tech-support scams.",
        services: &[],
        domains: &["anydesk.com", "anydesk.de", "teamviewer.com", "teamviewer.cn", "rustdesk.com", "splashtop.com", "remotedesktop.google.com", "logmein.com", "logme.in", "logmeininc.com", "gotomypc.com", "goto.com", "supremocontrol.com", "ultraviewer.net", "screenconnect.com", "connectwise.com", "parsec.app", "parsecgaming.com", "assist.zoho.com", "ammyy.com", "remotepc.com", "aeroadmin.com", "remoteutilities.com", "dwservice.net", "getscreen.me", "zohoassist.com", "islonline.com", "bomgar.com", "beyondtrust.com", "netsupportsoftware.com", "nomachine.com", "realvnc.com", "tightvnc.com", "airdroid.com", "rsupport.com", "showmypc.com", "iperius.net", "hoptodesk.com"],
        list: None,
    },
    Category {
        id: "streaming",
        name: "Video streaming",
        desc: "Blocks video streaming services (YouTube, Netflix, Disney+, Twitch and more) and video-based social networks such as TikTok.",
        services: &["youtube", "netflix", "twitch", "disneyplus", "hulu", "primevideo", "hbomax", "dailymotion", "vimeo", "tiktok"],
        domains: &["crunchyroll.com", "vrv.co", "peacocktv.com", "paramountplus.com", "pplusstatic.com", "tubitv.com", "pluto.tv", "rumble.com", "kick.com", "bilibili.com", "bilibili.tv", "hotstar.com", "jiocinema.com", "zee5.com", "sonyliv.com", "mxplayer.in", "viki.com", "iq.com", "iqiyi.com", "youku.com", "funimation.com", "mubi.com", "appletv.apple.com", "tv.apple.com", "sling.com", "fubo.tv", "philo.com", "plex.tv", "dazn.com", "discoveryplus.com", "crackle.com", "roku.com", "britbox.com", "nowtv.com", "stan.com.au", "voot.com", "altbalaji.com", "aha.video", "hoichoi.tv", "erosnow.com"],
        list: None,
    },
    Category {
        id: "messaging",
        name: "Messaging",
        desc: "Blocks personal messaging apps such as WhatsApp, Telegram, Signal, Messenger and Discord.",
        services: &["whatsapp", "telegram", "signal", "messenger", "discord", "skype", "googlechat"],
        domains: &["viber.com", "line.me", "line-apps.com", "line-scdn.net", "kik.com", "wechat.com", "weixin.qq.com", "wx.qq.com", "threema.ch", "wire.com", "element.io", "matrix.org", "session.org", "getsession.org", "imo.im", "kakao.com", "kakaotalk.com", "botim.me", "zalo.me", "icq.com", "icq.net", "chatous.com", "omegle.com", "ome.tv", "chatroulette.com", "monkey.cool", "wizz.chat", "azarlive.com"],
        list: None,
    },
    Category {
        id: "ai",
        name: "AI assistants",
        desc: "Blocks AI chat assistants such as ChatGPT, Claude, Gemini, Copilot and Perplexity.",
        services: &["chatgpt"],
        domains: &["claude.ai", "claude.com", "anthropic.com", "gemini.google.com", "bard.google.com", "aistudio.google.com", "notebooklm.google.com", "copilot.microsoft.com", "copilot.cloud.microsoft", "perplexity.ai", "pplx.ai", "poe.com", "character.ai", "c.ai", "deepseek.com", "grok.com", "x.ai", "meta.ai", "chat.mistral.ai", "you.com", "pi.ai", "inflection.ai", "janitorai.com", "chai-research.com", "talkie-ai.com", "replika.com", "replika.ai", "chatsonic.com", "writesonic.com", "jasper.ai", "quillbot.com", "kimi.com", "moonshot.cn", "qwen.ai", "chat.qwen.ai", "tongyi.aliyun.com", "doubao.com", "yiyan.baidu.com", "phind.com", "blackbox.ai", "chatbot.app", "felo.ai", "manus.im", "lmarena.ai", "openrouter.ai", "muse.ai"],
        list: None,
    },
];

/// Downloaded lists behind built-in switches: (stored filter id, URL).
pub const ADULT_LIST: (&str, &str) = ("parental-adult", "https://nsfw.oisd.nl/");
pub const GAMBLING_LIST: (&str, &str) = ("parental-gambling", "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/gambling.medium.txt");
pub const BYPASS_LIST: (&str, &str) = ("parental-bypass", "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/doh-vpn-proxy-bypass.txt");

pub fn service(id: &str) -> Option<&'static Service> {
    SERVICES.iter().find(|s| s.id == id)
}

pub fn category(id: &str) -> Option<&'static Category> {
    CATEGORIES.iter().find(|c| c.id == id)
}

/// Every domain a category blocks: its services' and its own.
pub fn category_domains(c: &Category) -> impl Iterator<Item = &'static str> + '_ {
    c.services.iter().filter_map(|id| service(id)).flat_map(|s| s.domains.iter().copied()).chain(c.domains.iter().copied())
}

/// The URL of a stored Parental list.
pub fn list_url(id: &str) -> Option<&'static str> {
    [ADULT_LIST, GAMBLING_LIST, BYPASS_LIST]
        .into_iter()
        .chain(CATEGORIES.iter().filter_map(|c| c.list))
        .find(|(i, _)| *i == id)
        .map(|(_, u)| u)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_is_consistent() {
        let mut ids = std::collections::HashSet::new();
        for s in SERVICES {
            assert!(ids.insert(s.id), "duplicate service {}", s.id);
            assert!(!s.domains.is_empty(), "{} has no domains", s.id);
            for d in s.domains {
                assert_eq!(*d, d.trim().to_ascii_lowercase(), "{d}");
                assert!(!d.contains('/') && !d.starts_with('.'), "{d}");
            }
        }
        assert_eq!(SERVICES.len(), 43);
        for c in CATEGORIES {
            for id in c.services {
                assert!(service(id).is_some(), "{} lists unknown service {id}", c.id);
            }
            assert!(c.list.is_some() || category_domains(c).next().is_some(), "{} blocks nothing", c.id);
        }
        assert_eq!(list_url("parental-piracy"), Some("https://raw.githubusercontent.com/hagezi/dns-blocklists/main/adblock/anti.piracy.txt"));
    }
}
