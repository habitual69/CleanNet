<div align="center">

<img src="icons/icon-128.png" width="96" alt="CleanNet logo">

# CleanNet

**Local ad, tracker and malware filtering for your whole computer.**

CleanNet runs a small proxy on your own machine and filters every browser and app
that uses the system proxy, with filter lists, DNS protection, parental control
and privacy options. Nothing is sent to a cloud service.

[![Build](https://github.com/habitual69/CleanNet/actions/workflows/build.yml/badge.svg)](https://github.com/habitual69/CleanNet/actions/workflows/build.yml)
[![Latest release](https://img.shields.io/github/v/release/habitual69/CleanNet?include_prereleases&label=release)](../../releases/latest)
![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-3ddc97)
![License: MIT](https://img.shields.io/badge/license-MIT-blue)
[![Listed on Rustyard](https://rustyard.store/badge.svg)](https://rustyard.store/apps/cleannet/)

[Website](https://habitual69.github.io/CleanNet/) · [Download](../../releases/latest) · [Features](#features) · [Build from source](#build-from-source) · [Contributing](CONTRIBUTING.md)

<img src="docs/screenshots/home.png" width="820" alt="CleanNet dashboard: live traffic band, blocked and allowed counts, protection modules">

</div>

## Features

| | |
|---|---|
| **Ad blocking** | AdGuard-syntax filter lists, downloaded and kept up to date by CleanNet, plus popular lists (EasyList, uBlock filters, HaGeZi, OISD, StevenBlack, ...), your own subscriptions, local files and user rules. |
| **Tracking protection** | Standard, High and Extreme levels; tracking-parameter removal, cookie and header privacy options (Do Not Track, Global Privacy Control, referrer and user agent). |
| **HTTPS filtering** | Domain-level blocking out of the box. Install CleanNet's local root certificate to also filter inside HTTPS: URL paths, element hiding, scriptlets and `$redirect` stand-ins. |
| **DNS protection** | Sites resolve through the DNS server you pick (AdGuard, Cloudflare, Google, OpenDNS, Quad9 or your own) over DNS-over-HTTPS, DNS-over-TLS or plain DNS, with DNS filters and DNS rules. |
| **Parental control** | Adult and gambling lists, 43 services (TikTok, YouTube, Roblox, ...), content categories, recreation time, Safe search, YouTube Restricted Mode, bypass blocking and a password. |
| **Browsing security** | Phishing and malware URL lists, with a clear block page that says why a site was stopped. |
| **Statistics** | Live traffic, top blocked domains and per-app counters (per-app attribution on Windows). |
| **Extensions** | Userscripts and userstyles run on filtered pages; the **CleanNet Shield** browser extension for Chrome, Edge and Firefox adds blocking, an element picker and per-site pause. |

It is a native app (Rust and [egui](https://github.com/emilk/egui)): no WebView, no
Electron, a single executable that idles in the notification area.

## Screenshots

<table>
  <tr>
    <td><img src="docs/screenshots/protection.png" alt="Protection modules"></td>
    <td><img src="docs/screenshots/parental.png" alt="Parental control"></td>
  </tr>
  <tr>
    <td align="center">Protection</td>
    <td align="center">Parental control</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/dns.png" alt="DNS protection"></td>
    <td><img src="docs/screenshots/filter-editor.png" alt="Filter Editor"></td>
  </tr>
  <tr>
    <td align="center">DNS protection</td>
    <td align="center">Filter Editor</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/https-filtering.png" alt="HTTPS filtering settings"></td>
    <td><img src="docs/screenshots/home-light.png" alt="Dashboard in the light theme"></td>
  </tr>
  <tr>
    <td align="center">HTTPS filtering</td>
    <td align="center">Light theme</td>
  </tr>
</table>

## Install

Download the installer for your system from the [website](https://habitual69.github.io/CleanNet/) or the [latest release](../../releases/latest):

| System | Download |
|---|---|
| Windows 10/11 (x64) | `-setup.exe` installer |
| macOS 12+ (Apple silicon or Intel) | `.dmg` |
| Linux (x64) | `.deb` or `.AppImage` |

The builds are not code-signed yet, so Windows SmartScreen and macOS Gatekeeper
ask before the first start. On macOS, right-click the app and choose **Open**.

## Use it

1. Start CleanNet and turn **Protection** on from the dashboard.
2. CleanNet listens on `127.0.0.1:49037` and sets it as your system proxy (Windows
   Internet Settings, macOS `networksetup`, GNOME `gsettings`). Your previous proxy
   settings are saved and put back when protection stops or CleanNet quits.
3. Optional: open **Settings → Network → HTTPS filtering** and install the
   certificate to filter inside HTTPS.
4. Close the window to keep CleanNet running in the notification area.

If a site misbehaves, add it to the allowlist in **Settings → Network**, or choose
**Don't filter this site** in the CleanNet Shield extension.

Settings, filter lists and statistics live in your data folder:
`%LOCALAPPDATA%\CleanNet` on Windows, `~/Library/Application Support/CleanNet` on
macOS, and `$XDG_DATA_HOME/CleanNet` (or `~/.local/share/CleanNet`) on Linux.

### Browser extension

CleanNet Shield ships with the app. Click **Install Extension** on the
**Protection** page, then load the folder the app shows:

- **Chrome / Edge:** `chrome://extensions` → Developer mode → **Load unpacked**.
- **Firefox:** `about:debugging#/runtime/this-firefox` → **Load Temporary Add-on**
  → `manifest.json`.

Browsers don't let apps install extensions outside their stores, so this is a
one-time manual step. The folder stays at the same path, so updates don't need a
reload. The extension works without the desktop app too; see
[`extension/README.md`](extension/README.md).

## Uninstall

If you installed CleanNet's certificate for HTTPS filtering, it stays trusted until
it's removed, and its private key stays in your data folder. Remove both before you
delete the app.

**Windows installer:** uninstall CleanNet from **Settings → Apps**. The
uninstaller takes the certificate out of the trust store (Windows asks you to
confirm), deletes the private key, and turns off launch at startup. Updating to a
newer version keeps them.

**Everything else** (the bare `.exe`, the AppImage, the `.deb`, the macOS app) has
no uninstaller that does this, so remove the certificate yourself first. Either:

- open **Settings → Network → HTTPS filtering** and choose **Remove certificate**, or
- quit CleanNet and run it once with `--remove-certificate`. This removes the
  certificate even if the app's data is already gone:

  | System | Command |
  |---|---|
  | Windows | `cleannet.exe --remove-certificate` |
  | macOS | `/Applications/CleanNet.app/Contents/MacOS/cleannet --remove-certificate` |
  | Linux AppImage | `./cleannet_*_x86_64.AppImage --remove-certificate` |
  | Linux `.deb` | `cleannet --remove-certificate` |

Then delete the app and, if you want, the data folder above.

## Build from source

You need Rust stable (pinned in `rust-toolchain.toml`).

**Windows** (Visual Studio Build Tools with the C++ workload):

```powershell
cargo build --release                  # target\release\cleannet.exe
.\scripts\build-windows.ps1 -Bundle    # NSIS installer in target\release\bundle\
```

**macOS** (Xcode Command Line Tools):

```bash
cargo build --release
./scripts/build-macos.sh               # .app and .dmg
```

**Linux** (Debian/Ubuntu packages shown):

```bash
sudo apt-get install libgtk-3-dev libxdo-dev libayatana-appindicator3-dev \
  libxkbcommon-dev libgl1-mesa-dev xdg-utils
cargo build --release
./scripts/build-linux.sh               # .deb and AppImage
```

Installers are made with [cargo-packager](https://github.com/crabnebula-dev/cargo-packager)
(configured under `[package.metadata.packager]` in `Cargo.toml`). Each system's
installer has to be built on that system; the release workflow does all of them.

To see a screen without touching your proxy settings, use screenshot mode:

```powershell
.\target\release\cleannet.exe --screenshot out.png --screen protection/parental --demo
```

## Project layout

```
src/
  main.rs, ui/      egui app: window shell, screens, widgets, tray
  blocker.rs        local proxy, filter parsing and matching, system proxy
  certs.rs          local root certificate and per-site certificates
  dns.rs            DNS-over-HTTPS / TLS / plain resolver used by the proxy
  filters.rs        filter catalogue, downloads and updates
  cosmetic.rs       element hiding, CSS and scriptlet injection
  block_page.html   page shown in place of a blocked site
extension/          CleanNet Shield (Chrome MV3, Firefox MV2) and userscripts
vendor/epaint/      egui's text renderer with CleanNet's font patches
scripts/            installer build scripts
icons/              app icons
```

## Privacy

- All filtering happens on your computer. CleanNet has no account, no telemetry and
  no server of its own.
- The proxy listens only on `127.0.0.1`.
- CleanNet connects out to download filter lists and userscript updates, and to the
  DNS server you choose.
- The HTTPS certificate is generated on your machine, its private key never leaves
  it, and you can remove or regenerate it at any time.

## Limitations

- No kernel driver: apps that ignore the system proxy are not filtered.
- Without the certificate, HTTPS is filtered by domain only. Apps that pin
  certificates can't be filtered inside HTTPS.
- Per-app statistics are Windows-only; macOS and Linux group traffic as Unknown.
- The app is developed and tested mostly on Windows; macOS and Linux builds come
  from the same code but get less testing.

## Contributing

Bug reports, fixes and filter improvements are welcome. Start with
[CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md).
Report security issues privately as described in [SECURITY.md](SECURITY.md).

## License

CleanNet is released under the [MIT License](LICENSE). Third-party userscripts
and filter lists keep their own licences; see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

CleanNet is an independent project. It is not affiliated with or endorsed by
AdGuard or any other company named here; their names appear only to describe
compatibility.
