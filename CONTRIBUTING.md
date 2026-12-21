# Contributing to CleanNet

Thanks for helping make CleanNet better. Bug reports, fixes, filter-handling
improvements and translations of confusing text into plain words are all welcome.

| I want to | Go to |
|---|---|
| Report something that's broken | [Report a bug](#report-a-bug) |
| Suggest a feature | [Suggest a feature](#suggest-a-feature) |
| Report a security problem | [SECURITY.md](SECURITY.md) (privately, not as an issue) |
| Build and run CleanNet | [Work on CleanNet](#work-on-cleannet) |
| Send a change | [Pull requests](#pull-requests) |
| Cut a release | [Maintainers](#maintainers) |

## Report a bug

Open an issue with the **Bug report** form. The most useful reports include:

- your system (Windows 11 24H2, macOS 15, Ubuntu 24.04, ...) and CleanNet version
  (**Settings → About**);
- what you did, what you expected and what happened;
- for a site that breaks or isn't filtered: the address, your browser, and whether
  HTTPS filtering and its certificate are on;
- a diagnostic report if you can (**Settings → Support → Create diagnostic report**). Check it
  for addresses or names you don't want to share before attaching it.

## Suggest a feature

Open an issue with the **Feature request** form and describe the problem before the
solution. CleanNet aims to stay small, local and honest (see
[Principles](#principles)), so explain who needs the feature and why.

## Work on CleanNet

You need Rust stable (the version is pinned in `rust-toolchain.toml`) and:

- **Windows:** Visual Studio Build Tools with the C++ workload.
- **macOS:** Xcode Command Line Tools.
- **Linux:** `libgtk-3-dev libxdo-dev libayatana-appindicator3-dev libxkbcommon-dev
  libgl1-mesa-dev xdg-utils`.

```bash
cargo build                        # debug build: target/debug/cleannet
cargo build --release              # release build: target/release/cleannet
cargo test --release               # unit tests (what CI runs)
cargo clippy --all-targets         # lints: don't add new warnings
```

There's no Node or WebView step: the interface is egui code in `src/main.rs` and
`src/ui/`. CI builds and tests on Windows, macOS and Linux.

### Seeing your change

Running CleanNet for real changes your system proxy. To look at a screen without
doing that, use screenshot mode, which draws one screen with demo data, saves it and
exits:

```powershell
.\target\debug\cleannet.exe --screenshot out.png --screen protection/parental --demo
.\target\debug\cleannet.exe --screenshot out.png --screen home --demo --theme Light
```

Screen names are the routes in `src/ui/app.rs` (`home`, `protection`,
`protection/dns`, `settings/network/https`, `filter-editor`, ...). Add
`--click x,y`, `--type text` or `--key Enter` steps to drive a dialog.

Only one CleanNet runs at a time: starting a second copy just brings the first one
forward. Quit the installed app before testing your build live.

### Where things live

| Area | Files |
|---|---|
| Proxy, filter parsing and matching, system proxy | `src/blocker.rs` |
| Filter catalogue, downloads, updates | `src/filters.rs`, `src/listfmt.rs` |
| Element hiding, CSS and scriptlets | `src/cosmetic.rs`, `src/redirects.rs` |
| HTTPS certificate | `src/certs.rs` |
| DNS resolver | `src/dns.rs` |
| Interface | `src/ui/` (one file per screen group in `src/ui/screens/`) |
| Browser extension | `extension/` |
| Text rendering patches | `vendor/epaint` (changes marked `CleanNet patch`) |

### Principles

- **Local first.** Nothing about what someone browses leaves their computer. No
  telemetry, accounts or remote logging. Network access is limited to filter lists,
  userscript updates and the DNS server the user picked.
- **Never widen a rule.** If CleanNet can't apply a filter rule exactly as written,
  it skips the rule. It never turns it into a bigger block. An unblocked ad beats a
  broken site.
- **Honest interface.** A switch does what its label says. If an option is only
  stored and not enforced, the text says so.
- **Don't break saved settings.** New fields in `settings.json` get
  `#[serde(default)]`, so older files keep loading.
- **Keep it small.** A new dependency needs a reason a reviewer can check. State it
  in the pull request.
- **Original artwork only.** Don't copy logos, artwork or long text from AdGuard or
  any other product. Third-party scripts and lists need an entry in
  [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Pull requests

- Keep a pull request to one change and describe what users will notice.
- Add or update a unit test for parser, matcher or proxy changes. The tests sit at
  the bottom of each file.
- For interface changes, attach before and after screenshots from screenshot mode.
- Add a line under **[Unreleased]** in [CHANGELOG.md](CHANGELOG.md), written for
  users.
- Don't reformat code you didn't change. The codebase isn't uniformly `rustfmt`ed
  yet, and whole-file reformatting buries the real change.
- Don't commit build output, screenshots outside `docs/screenshots/`, proxy backups,
  certificates or personal files.

### Pull request titles

Pull requests are squash-merged, so the title becomes the commit message. Use a
[Conventional Commits](https://www.conventionalcommits.org/) prefix; it tells the
maintainers how the next version number changes:

| Title starts with | Next release |
|---|---|
| `feat:` | minor (8.1.0 → 8.2.0) |
| `fix:`, `perf:` | patch (8.1.0 → 8.1.1) |
| `docs:`, `ci:`, `chore:`, `refactor:`, `test:` | no release on its own |
| `BREAKING CHANGE:` in the description | major (8.x → 9.0.0) |

Example: `fix: keep header name case so Cloudflare logins work through the proxy`.

## Maintainers

### Triage labels

| Label | Whose turn |
|---|---|
| `needs info` | the reporter: we asked a question |
| `confirmed` | anyone: reproduced and ready for a fix |
| `waiting on author` | the pull request author |
| `waiting on maintainer` | a maintainer: review or decision needed |

### Releases

1. Move the **[Unreleased]** entries in `CHANGELOG.md` under a new
   `## [x.y.z] - YYYY-MM-DD` heading.
2. Set the same `version` in `Cargo.toml` and run `cargo build` to update
   `Cargo.lock`.
3. Commit as `chore: release x.y.z`, then tag and push:

   ```bash
   git tag -a vx.y.z -m "CleanNet x.y.z"
   git push origin main vx.y.z
   ```

4. The `release` workflow builds the Windows, macOS (Apple silicon and Intel) and
   Linux installers and attaches them to a **draft** GitHub release. Check the
   files, paste the changelog section into the notes, and publish.

## License

By contributing you agree that your contribution is released under the
[MIT License](LICENSE).
