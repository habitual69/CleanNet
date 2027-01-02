# Changelog

All notable changes to CleanNet are documented here.

## [Unreleased]

## [8.1.4] - 2027-01-02

### Fixed

- Linux: curl, wget, git, pip and other terminal tools no longer fail with a
  certificate error while HTTPS filtering is on. Only browsers, which trust
  CleanNet's certificate, are filtered inside HTTPS; other programs still get
  domain-level blocking.
- A program that refuses CleanNet's certificate (its own certificate store, or a
  pinned site) is remembered and no longer decrypted, so it works from its next
  connection instead of failing every time.
- Linux: App management and Statistics show the real apps in their categories
  instead of a single "Unknown".

## [8.1.3] - 2027-01-02

### Fixed

- Linux: CleanNet starts again. The `.deb` stopped with "GTK has not been
  initialized", and the AppImage with "NoGlutinConfigs" on newer systems such as
  Ubuntu 26.10. The tray icon no longer uses GTK or libappindicator, and the
  AppImage no longer carries its own copies of the system's graphics libraries.
- Linux: closing the window sends CleanNet to the tray, **Open CleanNet** brings
  it back, and starting it a second time shows the running window.
- Linux: the `.deb` now lists the libraries it needs.

## [8.1.2] - 2026-12-23

### Added

- A Windows `.msi` installer next to the setup program. Uninstalling it removes
  CleanNet's root certificate and private key the same way; upgrades keep them.

## [8.1.1] - 2026-12-22

### Fixed

- Uninstalling CleanNet on Windows now removes its root certificate from the
  trust store and deletes the private key, so nothing it trusted stays behind.
  It also turns off launch at startup and puts back a system proxy left set by a
  forced quit. Updating to a newer version keeps the certificate.
- New `--remove-certificate` option for copies without an uninstaller (the bare
  `.exe`, the AppImage, the `.deb` and the macOS app): it removes the certificate
  and its private key, even when the app's data is already gone. See README,
  "Uninstall".

## [8.1.0] - 2026-12-22

### Added

- Parental control: **Block adult websites** now uses the OISD NSFW list
  (about 477,000 domains), downloaded in the background and refreshed every
  4 days. It applies whenever Parental control is on, whatever the other
  modules say, and cannot be lifted by the general allowlist or the browser
  extension, only by the Parental allowlist. The built-in names are now
  matched under any ending (`pornhub.*` covers .org, .net, ...).
- Parental control: **Family-safe DNS** (on by default) resolves names through
  Cloudflare for Families while Parental control is on, which blocks adult and
  malware sites by category.
- The Parental blocklist and user rules accept `name.*` to block a site under
  every ending.
- Redesigned block page (`src/block_page.html`).
- Parental control, NextDNS-style controls:
  - **Websites, apps & games**: block any of 43 services (TikTok, Instagram,
    X, Reddit, YouTube, Discord, Roblox, Fortnite, Netflix, ChatGPT, ...)
    from a searchable picker.
  - **Categories**: dating, mixed-content platforms, piracy (HaGeZi
    Anti-Piracy list), online gaming, social media, remote-access tools,
    video streaming, messaging and AI assistants.
  - **Recreation time**: a daily window (local time) when entries marked
    Recreation are let through; adult, gambling and bypass blocking never
    are.
  - **Safe search** now works over HTTPS without decryption: Google, Bing and
    DuckDuckGo connect to their SafeSearch-enforcing servers.
  - **YouTube Restricted Mode** the same way (restrict.youtube.com).
  - **Block bypass methods**: blocks VPN, proxy and Tor sites (HaGeZi
    DoH/VPN/proxy bypass list), puts the system proxy back within a second if
    something switches it off, and, with a password set, asks for it before
    quitting CleanNet, turning protection off or removing the system proxy.
  - Gambling blocking adds the HaGeZi gambling list. All downloaded lists
    refresh every 4 days and retry hourly after a failed download.
  - The Parental blocklist can no longer be lifted by the general allowlist.

- Add filters window (Filter Editor > +) with four tabs: AdGuard filters,
  Popular lists (EasyList, EasyPrivacy, uBlock filters, Fanboy, Peter Lowe,
  HaGeZi, OISD, StevenBlack, phishing and anti-malware lists), From a URL and
  From a file (choose or drop a .txt). Each list can count as ads, trackers or
  annoyances.
- Custom lists understand `!#include` (same site), `!#if`/`!#else`/`!#endif`,
  hosts files (`0.0.0.0 domain`, tabs, `*.domain`) and read the list's own
  title, version and `Expires`; lists added by URL re-download on that
  schedule (at least daily).

- Page-level ("cosmetic") filtering, as in AdGuard: element hiding (`##`),
  CSS injection (`#$#`), extended CSS (`#?#`, `:contains`, `:upward`,
  `:matches-css`, ...), scriptlets (`#%#//scriptlet(...)`, the ~35 most used)
  and their exceptions (`#@#`, `$elemhide`, `$generichide`, `$jsinject`,
  `$document`). Applied by the proxy on decrypted HTTPS pages (with the
  page's Content-Security-Policy admitting only the injected code by hash)
  and by the CleanNet Shield extension.
- Built-in pop-up blocker (Ad blocking > Block pop-ups): stops pop-ups opened
  without a click, pop-unders fired from page-wide click handlers and any
  pop-up to a `$popup` filter target; real links and buttons keep working.
- `$redirect` / `$redirect-rule` stand-ins (noopjs, google-ima3, adsbygoogle,
  GPT, Analytics, VAST, ...): a request blocked by such a rule gets a harmless
  stand-in resource instead of failing.
- DNS server choice is applied: the proxy resolves sites through the selected
  server over DNS-over-HTTPS, DNS-over-TLS or plain DNS (falling back to the
  system resolver if it is unreachable), so an ISP's DNS blocking no longer
  applies while the proxy is on.
- CleanNet downloads and updates its own filter lists from
  filters.adtidy.org (every 12 hours, or Filters > Check for updates) into
  `%LOCALAPPDATA%\CleanNet\filterlists`; an installed AdGuard database is only
  a fallback.
- Language filters are enabled by default from the system languages.
- Enabled userscripts (AdGuard Extra, AdGuard Popup Blocker and your own) run
  on filtered pages, admitted under the page's CSP by nonce.
- Site-scoped network rules (`$domain=`, `~type`, `$1p`, `@@...$domain=`,
  `$important`) and `$redirect` rules limited to sites, plus ~25 more
  scriptlets (trusted-*, prevent-*, *-in-shadow-dom, xml/m3u-prune,
  json-prune-fetch/xhr-response, ...).
- Plain HTTP pages get page rules and userscripts as well.
- The extension serves stand-ins for blocked ad scripts, frames and images
  without the desktop app.
- CleanNet Assistant: a shield button in the corner of filtered pages with a
  menu for the site: filtering on/off, "Don't filter for 30 seconds", "Block
  an element" (saved to User rules), a VirusTotal check, and moving or hiding
  the button. Served by the app on decrypted and plain-HTTP pages
  (Ad blocking > Show the CleanNet Assistant on pages) and shown by the
  CleanNet Shield extension (popup switch "Shield button on pages"); when both
  are present only the extension's button is shown.
- Local API for the extension on `127.0.0.1:<port>/cleannet/v1/`: the
  extension fetches per-site rules, sends element-picker rules to User rules
  and "Pause on site" to the allowlist.


- Windows, macOS and Linux builds share one source tree. macOS uses
  `networksetup` and Linux/GNOME uses `gsettings` for the system proxy, with the
  previous configuration saved and restored on stop, exit or crash recovery.
- A rebuilt tray menu on every platform shows a green shield and
  **Protection active** while the tunnel is running, a red shield and
  **Protection is off** otherwise, the live tunnel address, ad-blocking status,
  Statistics/Settings shortcuts, a protection toggle and Quit. The tray updates
  only when protection state changes.
- Per-platform data folders (`%LOCALAPPDATA%\CleanNet`,
  `~/Library/Application Support/CleanNet`, `$XDG_DATA_HOME/CleanNet`), launch
  at startup through a Windows Run entry, macOS LaunchAgent or XDG autostart
  entry, and platform-aware browsers, extension folders and file openers.
- Tauri bundle metadata, a generated macOS `.icns`, bundled extension
  resources, local build scripts for each OS, and a GitHub Actions matrix that
  builds Windows NSIS, macOS `.app`/`.dmg` and Linux `.deb`/AppImage artifacts.
- The UI reads the host platform and hides Windows-only Start menu/taskbar rows
  and Windows OS-ad wording elsewhere.
- A generated built-in list of ~190 public ad/tracker hostnames plus ad and
  analytics label heuristics. It is loaded even without a local filter
  database, and the same list feeds the Chrome and Firefox extensions.
- Tracking protection High now blocks ad-labelled hostnames (`ads.*`,
  `adserver.*` and related) and Extreme additionally blocks analytics, metrics
  and telemetry hostnames, so the levels affect HTTPS domains without
  decryption.
- The Assistant/Shield install button now copies the extension to the stable
  `%LOCALAPPDATA%\CleanNet\extension\<browser>` folder, opens it with the
  browser's extensions page, and shows the exact Load unpacked / Load Temporary
  Add-on steps plus a Copy folder path button. The stable path keeps the unpacked
  extension working across CleanNet updates.
- CleanNet Shield popup now shows a per-page blocked-request counter, a
  per-site Pause/Resume toggle and a "Block an element" picker; cosmetic
  cleanup gained common ad-container selectors.
- Extension network blocking expanded from 43 to 265 declarativeNetRequest
  rules (Chrome/Edge) and the shared domain/label list (Firefox).
- Statistics are now real: the proxy attributes each connection to its owning
  Windows process (`GetExtendedTcpTable` + `QueryFullProcessImageNameW`),
  groups apps into Browsers/Other/System apps, records top blocked domains and
  persists counts under `%LOCALAPPDATA%\CleanNet\statistics.json`. The sample
  stats, companies and data-usage values were removed, and Clear statistics now
  resets the real backend counters.
- Custom window caption buttons now have a robust tray: the tray icon is
  created from an embedded PNG fallback, and Close minimizes instead of hiding
  if the tray is unavailable. The close button is labelled "Close to
  notification area".

### Changed

- Native interface: on Windows the app is now a native egui window
  (`cleannet-native`, shipped as `cleannet.exe`) instead of a WebView2 page.
  Every screen, dialog and option of the previous interface is ported with
  the same design (dark and light themes, collapsible rail, motion), measured
  against the web build screen by screen. It no longer needs the WebView2
  runtime and starts faster with less memory. Settings move from WebView
  storage to `settings.json` in the data folder; a previous install's
  parental-control password is migrated on first start. From the
  notification area the app keeps working (tray commands, rules sent by
  CleanNet Shield, statistics) and uses under 1% CPU; with the window open
  and the live chart running it uses about 13% of one core.
- Native text matches the web build's typesetting: Segoe UI Variable at the
  stylesheet's weights (400/500/600/650/700), with the font's own (GPOS)
  kerning and unrounded sizes and advances. This needs a patched copy of
  epaint 0.31.1 in `vendor/epaint` (see `[patch.crates-io]` in Cargo.toml;
  every change there is marked `CleanNet patch`).

- New interface design: pine side rail, ink-slate content, calmer type scale,
  one token set for dark and light themes, colour reserved for state. Home
  shows live traffic as a per-second band with a tracker-load grade
  ("Moderate tracker load · 13% of 1k requests blocked in the last minute").
- Collapsible side menu (button or Ctrl+B) that shrinks to an icon rail with
  tooltips, a sliding selection highlight and a live "Protected · N blocked"
  card; redrawn icon set; motion for page changes, dialogs, menus, switches,
  changing figures and the live traffic band (respects reduced motion).
- `$popup` rules no longer block the target site itself, and `$third-party`
  rules only block when another site loads the domain (about 7,000 rules
  previously over-blocked whole sites).
- The allowlist is page-based: requests made by an allowlisted site are not
  filtered.
- The extension hides its generic ad selectors with CSS instead of removing
  elements.


- New application shell: expanded sidebar with Home, Protection, Privacy, Tools
  and Settings, a command bar with Ctrl+K search, notifications bell and
  settings shortcut, and a redesigned Protection page with an extension install
  banner and two-column module cards.
- All pages now use the same dark/light visual language for headings, cards,
  rows, inputs, buttons and dialogs.
- Theme setting in App settings: System, Light and Dark, applied live and
  persisted.
- Accent color setting in App settings with Mint, Blue, Violet, Orange and Rose
  presets plus a custom color picker; accent drives navigation, toggles,
  buttons, links and icons.
- Pin to taskbar now creates the Start menu shortcut and invokes the Windows
  taskbar pin verb, with a folder fallback and instructions when Windows
  blocks it.
- Support is functional: local diagnostic report, data/HAR folder shortcuts,
  local documentation buttons and troubleshooting guidance.
- Advanced settings are now functional: HAR 1.2 capture of plain HTTP and
  CONNECT metadata, Java (.jar) and Flash (.swf) download blocking, filtering
  log, diagnostics and data-folder actions. Unsupported kernel, TLS, DNS-proxy
  and scriptlet placeholder controls were removed.


- CleanNet is documented as an independent open-source alternative. Third-party
  userscripts are no longer bundled or rebranded, filter names are shown as
  published, and the decompilation-derived notes were removed from MECHANICS.
- Removed the placeholder License, Products and simulated Updates screens. The
  Updates screen now only refreshes downloaded filter subscriptions and states
  that this build has no application update service.
- Removed the stored-only WFP/TDI/SockFilter driver selector and app-update
  proxy screens. Network settings now cover only the system proxy, port and
  HTTPS filtering.
- Launch at system startup now writes the current user's
  `Software\Microsoft\Windows\CurrentVersion\Run` entry and reflects the real
  registry state.
- Removed inert Windows-tracking, browser-API, cookie-lifetime, hide-search and
  DPI switches from the Custom tracking screen; the remaining controls all
  affect domain blocking or plain HTTP headers. The stored-only language,
  update-channel, update-interval, silent-update, telemetry and
  browsing-notification controls were removed for the same reason.
- The local proxy listener is closed when protection stops, and SECURITY.md
  documents that any process running as the same user can use the loopback
  proxy while it is active.
- Parental keyword blocking matches labels and hyphen-separated tokens instead
  of arbitrary substrings, so ordinary domains such as `abetting.example` are
  no longer blocked.
- The Cargo package was renamed to `cleannet` (binary `cleannet.exe`), the
  version now comes from `Cargo.toml` via an `app_version` command instead of
  duplicated strings, and the parental password code moved to `ui/parental.js`.
  Settings now use the `cleannet-state` local-storage key, migrating the old
  `clearnet-state` value on first launch. Advanced settings are labelled as
  stored-for-compatibility where not implemented.

### Removed

- The Tauri/WebView2 front end (`src/main.rs` Tauri app, `ui/`,
  `tauri.conf.json`) and its web-only checks. The egui app is now the crate's
  only binary: `cargo build --release` produces `cleannet.exe`. Installers are
  built with cargo-packager instead of the Tauri bundler (same identifier,
  icons and bundled `extension/`), and `build.rs` embeds the Windows icon,
  version info and manifest with winresource.

### Fixed

- Sites behind Cloudflare's bot protection (for example the Cloudflare
  dashboard login) no longer answer with a "Just a moment..." challenge or a
  403 through the proxy: request header names are forwarded in the case the
  browser sent them instead of lowercased.
- Settings > Support > Documents opens the README, changelog, licence, notices
  and security policy in installed copies too: the installers now include them.

- Blocked requests now fail in the browser (no answer, as when an ad blocker
  cancels them) instead of getting an empty stand-in, unless a `$redirect`
  rule asks for one; blocked frames still get a blank page. Ad-block tests
  (app and extension) previously counted the stand-ins as "reachable" (e.g. 3-11% scores; now
  87-93% on Super Adblock Test, Obfusgated and Blockify with default lists).
- The dashboard's "Recent blocks" card updates live and shows the newest
  blocks (it showed the oldest five, and only after re-opening the page).
- Filtered pages are sent with `Cache-Control: no-store`, and HTML fetched by
  page scripts is not stored either, so a later visit cannot show a cached,
  unfiltered copy of the page.
- The injected page runtime's CSP hash is computed on LF line endings, as
  browsers hash it, so it is not refused on strict-CSP sites (e.g. GitHub).
- Proxied HTTP responses are streamed instead of buffered in memory, so large
  downloads no longer grow the process to the size of the file.
- CONNECT tunnels no longer inherit the 20-second request timeouts, so
  long-lived HTTPS/HTTP2/WebSocket connections stay open.
- The parsed filter map is cached and rebuilt only when the enabled filters,
  custom files or filter databases change.
- Browsing-security rules stay active even when no standard filters are
  enabled, and user rules (including the parental blocklist) are enforced
  regardless of the Ad blocking module switch.
- Proxy crash recovery keeps the recorded proxy address current after a port
  change.
- The Parental control password is stored as a salted SHA-256 hash and is
  required to change Parental control settings; the misleading
  "access blocked websites" claim was removed.
- The extension popup's YouTube and SponsorBlock switches are honored by the
  page hook.
- Duplicate request headers are preserved when forwarding and additional
  hop-by-hop headers are stripped.
- `curl.exe` is resolved from System32, and filter subscriptions and userscript
  updates require HTTPS end to end. Downloaded userscripts are stored
  verbatim instead of being rewritten.
- Screenshot mode no longer deletes the saved settings state, the theme
  selector reflects the single dark theme that is actually implemented, and
  the fake HTTPS certificate date/actions were removed.
- Protection starts only after an explicit opt-in on a fresh install, so the
  Windows system proxy is not rewritten on first launch.
- A Content Security Policy is now applied to the WebView.
- Notification and filtering-log rows use theme-aware text colors, so blocked
  domains and categories are readable in the light theme. The browser-extension
  install dialog uses the same theme-aware colors.
- Statistics request counters no longer draw an outline box around each value;
  the numbers and bars sit directly on the section card.
- Unit tests cover domain normalization, conservative rule parsing, tracking
  parameter stripping, safe search, executable detection and authority
  splitting.

## [8.0.5] - 2026-12-09

### Added

- CleanNet dashboard, icon rail, command bar and global search.
- Loopback HTTP proxy with Windows system proxy management and crash recovery.
- Filter catalogue, Filter Editor, custom subscriptions, local import and
  rule previews.
- User rules Create-rule form and line-numbered Rule editor with syntax and
  hotkeys.
- Tracking protection Standard/High/Extreme and Custom settings.
- Annoyance filter switches, DNS protection, DNS server details and DNS rules.
- Parental control with adult and gambling/poker blocking, allowlist,
  blocklist, users and password storage.
- Statistics dashboard with live traffic graph and app detail pages.
- Extensions centre with import, create, edit, storage, reinstall and bundled
  userscripts.
- Background filtering, notification-area tray, Start menu shortcut and
  taskbar-pin helper.
- CleanNet Shield browser extension for Chrome/Edge (MV3) and Firefox (MV2):
  network ad/tracker blocking, YouTube ad removal, SponsorBlock, HTTPS
  executable download blocking.
- Original CleanNet application icon and custom window caption buttons.

### Security

- System proxy backups are scoped to CleanNet and restored on stop, quit or
  startup after a crash.
- The loopback proxy is bound to `127.0.0.1` only.
