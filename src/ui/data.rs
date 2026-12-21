//! Static data generated from ui/app.js (MODULES, the parental domain lists,
//! LANGUAGE_FILTERS, GLOBAL_PAGES, FILTER_GROUPS). Keep in step with it.

#[allow(dead_code)]
pub struct Module {
    pub id: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    pub icon: &'static str,
    pub link: bool,
    pub on: bool,
}

pub const MODULES: &[Module] = &[
    Module { id: "assistant", title: "CleanNet Shield for your browser", desc: "Install the companion extension to block ads in Chrome, Edge or Firefox and cancel executable downloads", icon: "browser", link: true, on: false },
    Module { id: "ads", title: "Ad blocking", desc: "Blocks unwanted ads like popups, banners and video ads", icon: "adblock", link: false, on: true },
    Module { id: "tracking", title: "Tracking protection", desc: "Protects your online activity and personal data from web trackers", icon: "eyeoff", link: false, on: true },
    Module { id: "annoyance", title: "Annoyance blocking", desc: "Blocks elements such as cookie notices or in-page popups", icon: "annoy", link: false, on: true },
    Module { id: "dns", title: "DNS protection", desc: "Protects you from ads, trackers, and threats at the DNS level", icon: "dns", link: false, on: true },
    Module { id: "browsing", title: "Browsing security", desc: "Blocks requests to malicious and phishing websites", icon: "globe", link: false, on: true },
    Module { id: "parental", title: "Parental control", desc: "Blocks access to undesirable content for selected users", icon: "parental", link: false, on: false },
    Module { id: "extensions", title: "Extensions", desc: "Allows adding userscripts and userstyles to extend CleanNet' functionality and improve your web experience", icon: "code", link: false, on: true },
];

pub const ADULT_DOMAINS: &[&str] = &["pornhub.com", "xvideos.com", "xnxx.com", "redtube.com", "youporn.com", "tube8.com", "spankbang.com", "xhamster.com", "beeg.com", "brazzers.com", "onlyfans.com", "chaturbate.com", "porn.com", "sex.com", "livejasmin.com", "cam4.com", "stripchat.com", "txxx.com", "hqporner.com", "motherless.com", "eporner.com", "youjizz.com", "xhamster.desi", "xvideos.es"];

pub const GAMBLING_DOMAINS: &[&str] = &["pokerstars.com", "partypoker.com", "888poker.com", "wsop.com", "fulltiltpoker.com", "bet365.com", "draftkings.com", "fanduel.com", "williamhill.com", "betway.com", "betfair.com", "poker.com", "888casino.com", "casino.com", "bwin.com", "unibet.com", "leovegas.com", "pokerdom.com", "teenpatti.com", "teenpattistars.com", "teenpattigame.com", "teenpattimania.com", "teenpattionline.com", "teenpattireal.com", "teenpattirummy.com", "rummycircle.com", "rummyculture.com", "adda52.com", "pokerbaazi.com", "pokerhigh.com", "mpl.live", "dream11.com", "my11circle.com", "1xbet.com", "betwinner.com", "melbet.com", "parimatch.com", "mostbet.com", "dafabet.com", "10cric.com", "betsson.com"];

/// (language code, filter id, filter name)
pub const LANGUAGE_FILTERS: &[(&str, i64, &str)] = &[
    ("ar", 112, "Liste AR"),
    ("bg", 103, "Bulgarian list"),
    ("cs", 105, "EasyList Czech and Slovak"),
    ("sk", 105, "EasyList Czech and Slovak"),
    ("da", 249, "Dandelion Sprout's Nordic Filters"),
    ("no", 249, "Dandelion Sprout's Nordic Filters"),
    ("nb", 249, "Dandelion Sprout's Nordic Filters"),
    ("is", 249, "Dandelion Sprout's Nordic Filters"),
    ("de", 6, "AdGuard German filter"),
    ("es", 9, "AdGuard Spanish/Portuguese filter"),
    ("pt", 9, "AdGuard Spanish/Portuguese filter"),
    ("et", 218, "Estonian List"),
    ("fa", 235, "Persian Blocker"),
    ("fi", 233, "Adblock List for Finland"),
    ("fr", 16, "AdGuard French filter"),
    ("he", 108, "EasyList Hebrew"),
    ("hi", 253, "IndianList"),
    ("hr", 252, "Dandelion Sprout's Serbo-Croatian List"),
    ("sr", 252, "Dandelion Sprout's Serbo-Croatian List"),
    ("hu", 203, "Hungarian filter"),
    ("id", 120, "AdBlockID"),
    ("it", 26, "AdGuard Italian filter"),
    ("ja", 7, "AdGuard Japanese filter"),
    ("ko", 227, "filterslist-KO Classic filter list"),
    ("lt", 110, "EasyList Lithuania"),
    ("lv", 111, "Latvian List"),
    ("mk", 254, "Macedonian adBlock Filters"),
    ("nl", 8, "AdGuard Dutch filter"),
    ("pl", 27, "AdGuard Polish filter"),
    ("ru", 1, "AdGuard Russian filter"),
    ("sv", 243, "Frellwit's Swedish Filter"),
    ("th", 202, "EasyList Thailand"),
    ("tr", 13, "AdGuard Turkish filter"),
    ("uk", 23, "AdGuard Ukrainian filter"),
    ("vi", 214, "ABPVN List"),
    ("zh", 224, "AdGuard Chinese filter"),
];

pub const LANGUAGE_DEFAULTS_VERSION: i64 = 2;

/// (title, screen, group) for the command-bar search.
pub const GLOBAL_PAGES: &[(&str, &str, &str)] = &[
    ("Home", "home", "Overview"),
    ("Protection", "protection", "Overview"),
    ("Ad blocking", "protection/adblocking", "Protection"),
    ("User rules", "protection/adblocking/rules", "Ad blocking"),
    ("Create rule", "protection/adblocking/rules/create", "Ad blocking"),
    ("Language-specific ad blocking", "protection/adblocking/language", "Ad blocking"),
    ("Tracking protection", "protection/tracking", "Protection"),
    ("Custom tracking protection", "protection/tracking/custom", "Protection"),
    ("Annoyance blocking", "protection/annoyances", "Protection"),
    ("DNS protection", "protection/dns", "Protection"),
    ("DNS server", "protection/dns/server", "DNS"),
    ("DNS user rules", "protection/dns/rules", "DNS"),
    ("DNS filter editor", "protection/dns/editor", "DNS"),
    ("Browsing security", "protection/browsing", "Protection"),
    ("Parental control", "protection/parental", "Parental"),
    ("Parental allowlist", "protection/parental/allowlist", "Parental"),
    ("Parental blocklist", "protection/parental/blocklist", "Parental"),
    ("Parental users", "protection/parental/users", "Parental"),
    ("Blocked websites, apps & games", "protection/parental/services", "Parental"),
    ("Blocked categories", "protection/parental/categories", "Parental"),
    ("Recreation time", "protection/parental/recreation", "Parental"),
    ("Extensions", "protection/extensions", "Protection"),
    ("Statistics", "statistics", "Tools"),
    ("App management", "apps", "Tools"),
    ("Tools", "tools", "Tools"),
    ("Privacy", "protection/tracking", "Privacy"),
    ("Settings", "settings", "Settings"),
    ("App settings", "settings/app", "Settings"),
    ("Network", "settings/network", "Settings"),
    ("HTTPS filtering", "settings/network/https", "Settings"),
    ("Advanced settings", "settings/advanced", "Settings"),
    ("Support", "settings/support", "Settings"),
    ("About", "settings/about", "Settings"),
    ("Updates", "updates", "Settings"),
    ("Filter Editor", "filter-editor", "Filters"),
];

pub struct BuiltinFilter {
    pub id: &'static str,
    pub db_id: i64,
    pub name: &'static str,
    pub version: &'static str,
    pub updated: &'static str,
    pub rules: u64,
    pub tags: &'static [&'static str],
    pub on: bool,
}

pub struct BuiltinGroup {
    pub id: &'static str,
    pub title: &'static str,
    pub filters: &'static [BuiltinFilter],
}

pub const FILTER_GROUPS: &[BuiltinGroup] = &[
    BuiltinGroup { id: "custom", title: "Custom filters", filters: &[
        BuiltinFilter { id: "user", db_id: -2147483648, name: "User rules", version: "", updated: "", rules: 0, tags: &["#trusted"], on: true },
    ] },
    BuiltinGroup { id: "adblocking", title: "Ad blocking", filters: &[
        BuiltinFilter { id: "base", db_id: 2, name: "AdGuard Base filter", version: "2.5.10.2", updated: "2026-12-08T05:08:11Z", rules: 142627, tags: &["#recommended", "#trusted"], on: true },
    ] },
    BuiltinGroup { id: "privacy", title: "Privacy", filters: &[
        BuiltinFilter { id: "tracking", db_id: 3, name: "AdGuard Tracking Protection filter", version: "2.1.17.26", updated: "2026-12-08T03:10:04Z", rules: 533359, tags: &["#recommended", "#trusted"], on: true },
    ] },
    BuiltinGroup { id: "annoyances", title: "Annoyances", filters: &[
        BuiltinFilter { id: "cookies", db_id: 18, name: "AdGuard Cookie Notices filter", version: "2.1.1.44", updated: "2026-12-08T05:09:19Z", rules: 22543, tags: &["#recommended", "#trusted"], on: true },
        BuiltinFilter { id: "popups", db_id: 19, name: "AdGuard Popups filter", version: "2.0.89.38", updated: "2026-12-07T20:08:48Z", rules: 23095, tags: &["#recommended", "#trusted"], on: true },
        BuiltinFilter { id: "banners", db_id: 20, name: "AdGuard Mobile App Banners filter", version: "2.0.34.84", updated: "2026-12-08T05:09:21Z", rules: 4385, tags: &["#recommended", "#trusted"], on: true },
        BuiltinFilter { id: "other-annoyances", db_id: 21, name: "AdGuard Other Annoyances filter", version: "2.0.51.7", updated: "2026-12-07T15:08:19Z", rules: 8791, tags: &["#recommended", "#trusted"], on: true },
        BuiltinFilter { id: "widgets", db_id: 22, name: "AdGuard Widgets filter", version: "2.0.15.87", updated: "2026-12-07T14:09:27Z", rules: 2780, tags: &["#recommended", "#trusted"], on: true },
    ] },
    BuiltinGroup { id: "language", title: "Language-specific", filters: &[
        BuiltinFilter { id: "german", db_id: 6, name: "AdGuard German filter", version: "2.0.55.13", updated: "2026-12-07T18:09:39Z", rules: 11569, tags: &["#recommended", "#trusted"], on: true },
        BuiltinFilter { id: "spanish", db_id: 9, name: "AdGuard Spanish/Portuguese filter", version: "2.0.36.65", updated: "2026-12-07T17:08:04Z", rules: 5791, tags: &["#recommended", "#trusted"], on: true },
        BuiltinFilter { id: "indian", db_id: 253, name: "IndianList", version: "2.0.95.83", updated: "2026-12-08T04:35:54Z", rules: 10782, tags: &["#recommended", "#trusted"], on: true },
    ] },
];
