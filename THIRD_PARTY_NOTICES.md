# Third-party notices

CleanNet is an independent project. The MIT License in `LICENSE` applies to
CleanNet source code only. The following third-party components, services and
data are used or referenced by the project and remain subject to their own
terms and rights.

## Independently authored software

CleanNet is an independent, open-source project. It is not affiliated with,
endorsed by, or sponsored by AdGuard or any other ad-blocking vendor. No
AdGuard source code, logos, mascots or brand artwork are included. The Windows
UI follows common ad-blocker conventions and was implemented from publicly
observable behaviour rather than copied assets.

## Third-party userscripts

CleanNet does not bundle or rebrand userscripts. The Assistant, Extra and Popup
Blocker entries in `extension/userscripts/catalog.json` refer to works
published by their original authors. The desktop app downloads a script from
its publisher only when the user chooses **Reinstall**, stores it verbatim under
`%LOCALAPPDATA%\CleanNet\userscripts`, and never executes it. Copyright and
licensing in those scripts belong to their authors; users are responsible for
complying with the applicable license.

## Filter data

CleanNet can read filter databases installed by another ad blocker at runtime
(`C:\ProgramData\Adguard\FLM`). It does not redistribute those databases.
Filter lists and their contents belong to their respective authors and are
subject to their own licenses. Users who do not have that local data can add
public filter lists through **Filter Editor → New filter subscription**; the
lists are then downloaded from their HTTPS source and stored locally.

## DNS services

AdGuard DNS, AdGuard DNS Family Protection and AdGuard DNS Non-filtering are
public third-party DNS services. CleanNet lists them for selection; it is not
affiliated with or endorsed by AdGuard. Google DNS, Cloudflare DNS, OpenDNS and
Quad9 are likewise third-party public services.

## Browser APIs and libraries

CleanNet is built with Rust and egui/eframe. Rust crates retain their own
licenses; `vendor/epaint` is a patched copy of epaint 0.31.1 (MIT OR
Apache-2.0). The browser extension uses only WebExtension APIs provided
by Chrome, Edge and Firefox.

## SponsorBlock

The browser extension queries the public SponsorBlock API
(`sponsor.ajay.app`) for segment data. SponsorBlock data is provided by its
community under its own terms.

## Trademarks

All product names, logos and brands are the property of their respective
owners. CleanNet does not include AdGuard logos, mascots or brand artwork.

## Service logos (Parental control)

`src/ui/brands/` holds the logos shown next to blockable services:

- Single-colour marks from **Simple Icons** 16.41 (https://simpleicons.org),
  CC0 1.0.
- ChatGPT (OpenAI) and Skype marks from **SVG Logos** / Iconify `logos`
  1.2.21 (https://github.com/gilbarbara/logos), CC0 1.0.
- Minecraft, Xbox, Hulu, Prime Video, Disney+ and Amazon: the services' own
  site icons.

All logos are trademarks of their owners and are used only to identify the
service a parent chooses to block; no endorsement is implied.

## Website font

The download site (`site/`) uses **Bricolage Grotesque**, Copyright 2022 The
Bricolage Grotesque Project Authors (https://github.com/ateliertriay/bricolage),
under the SIL Open Font License 1.1. The licence is in
`site/assets/fonts/OFL.txt`.

The Windows, macOS and Linux logos and the Chrome and Firefox marks on the
site are simplified drawings used only to label each download; they are
trademarks of their owners.
