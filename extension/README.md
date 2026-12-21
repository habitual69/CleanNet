# CleanNet Shield browser extension

A small companion extension for CleanNet. It blocks ad/tracker hosts at the
network level, removes YouTube video ad placements before the player reads
them, skips SponsorBlock segments, and hides common ad surfaces.

## Chrome / Edge (Manifest V3)

1. In CleanNet, open Protection and click **Install** on the CleanNet Shield
   card. The app copies the extension to
   `%LOCALAPPDATA%\CleanNet\extension\chrome` and opens that folder with
   `chrome://extensions`.
2. Turn on **Developer mode**.
3. Choose **Load unpacked** and select that folder.
4. Open YouTube and reload the tab. The CleanNet Shield icon opens the popup.

Chrome and Edge require this one-time manual step for extensions outside their
stores on unmanaged PCs. The installed folder path does not change when CleanNet
updates, so the extension does not need to be loaded again.

Chrome uses `rules.json` (declarativeNetRequest) for network blocking and
`page-hook.js` for the YouTube player response rewrite.

## Firefox (Manifest V2)

1. Open `about:debugging#/runtime/this-firefox`.
2. Choose **Load Temporary Add-on** and pick `extension/firefox/manifest.json`.
3. Reload YouTube.

Firefox uses `background.js` + `webRequest` for network blocking and the same
content/page hook scripts.

## Third-party userscripts

CleanNet does not bundle userscripts and does not rebrand them. The Assistant,
Extra and Popup Blocker scripts are third-party works by their original
authors; `userscripts/catalog.json` records their names, versions and canonical
download URLs. The popup's **YouTube video ads** and **SponsorBlock** switches
are read when a YouTube tab loads; reload the tab after changing them.

In the desktop app, Protection → Extensions → kebab → **Reinstall** downloads
the latest source and writes it verbatim to
`%LOCALAPPDATA%\CleanNet\userscripts`. User-created scripts use **Add extension
→ Create userscript/userstyle**. The app runs the enabled scripts itself on
plain HTTP pages and on decrypted HTTPS pages, following each script's
`@match`/`@include`/`@exclude` and `@run-at`, with a `GM_*` API (values in the
site's localStorage; `GM_xmlhttpRequest` is a `fetch`, so it obeys CORS).

## What it does

- Blocks a built-in list of ~190 public ad/tracker hostnames plus ad/analytics
  subdomain labels (ads.*, analytics.*, metrics.*, tracking.* and similar).
- Rewrites YouTube `/youtubei/v1/player` responses (fetch and XHR) so
  `adPlacements`, `playerAds` and `adSlots` are empty; the player never
  requests the in-stream ad.
- Queries the public SponsorBlock API for each YouTube video and skips
  sponsor, self-promo, interaction, intro and outro segments.
- Hides YouTube display/in-feed/masthead ad elements with CSS and removes
  common ad iframes and ad containers on other sites.
- Cancels executable downloads (`.exe`, `.msi`, `.msix`, `.dmg`, `.pkg`) using
  the downloads API. The desktop proxy already refuses these over HTTP; the
  extension extends the same rule to HTTPS downloads without decrypting the
  web page.
- Blocked ad scripts, frames and images get a harmless stand-in from
  `stubs/` (an empty script, blank page or 1x1 GIF, or a working stub of
  AdSense, Google Publisher Tags, Analytics and Amazon apstag), so pages that
  expect them do not break.
- Blocks the analytics endpoints that path-based filter lists miss: Google
  Analytics 4, Tag Manager, Facebook Pixel, LinkedIn Insight, AdMob, AdsWizz,
  Spotify's ad event tracker and Hotjar.

## Working with the CleanNet app

When the CleanNet desktop app is running, the extension finds it on
`127.0.0.1:49037` (or the next few ports) and uses the app's filter engine:

- Before each page commits it fetches that site's page rules and injects the
  hiding CSS as a user stylesheet and `runtime.js` (scriptlets, extended CSS,
  pop-up blocker) into the page's own JavaScript world.
- Pop-up tabs opened to known pop-up ad domains are closed.
- **Block an element…** also saves the rule to the app's User rules.
- **Pause on site** also allowlists the site in the app (refused for sites
  blocked by a user rule or Parental control).

This works whether or not the app's HTTPS decryption is on. The popup shows
whether the app is connected. Without the app, the built-in list is used.

## Shield button on pages

A round shield button sits in the bottom-right corner of each page. Its menu:

- **Filtering on this website**: the same as **Pause on site** in the popup.
- **Don't filter for 30 seconds**: pauses the site and reloads; filtering
  resumes on its own (an alarm undoes the pause, or the next browser start if
  the browser was closed).
- **Block an element**: pick an element, optionally widen to its parent
  ("Bigger area"), then **Block**. Saved like the popup's picker.
- **Check this site on VirusTotal**, **Move icon to the next corner** and
  **Hide icon on this page**.

The popup's **Shield button on pages** switch turns it off. The CleanNet app
shows the same button on the pages it filters; when the extension is present
the app's copy steps aside, so there is only one.

## Popup features

- **Blocked on this page** — matched declarativeNetRequest rules (Chrome/Edge)
  or webRequest counts (Firefox).
- **Pause / Resume on this site** — stored per host and applied through a DNR
  allow rule (Chrome) or the webRequest filter and content cleanup (Firefox).
- **Block an element…** — enters a picker on the page; clicking an element
  stores a selector for that host and hides it on future loads. Press Esc to
  cancel.
- **YouTube video ads / SponsorBlock** — switches applied on the next YouTube
  load.

The extension is intentionally self-contained and does not need the desktop
app running. Settings, paused sites and manual element selectors are stored
with `chrome.storage.sync`; reload the page after changing them.
