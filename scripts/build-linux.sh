#!/usr/bin/env bash
# Build CleanNet on Linux. Produces .deb and AppImage bundles under
# target/release/bundle/. Install the GTK/tray system dependencies first; see
# "Build from source" in README.md.
set -euo pipefail
cd "$(dirname "$0")/.."

if ! command -v cargo >/dev/null 2>&1; then
  echo "cargo was not found. Install Rust from https://rustup.rs and retry." >&2
  exit 1
fi
if ! command -v gsettings >/dev/null 2>&1; then
  echo "gsettings was not found. Install GNOME/glib tools for system proxy support." >&2
fi
if ! cargo packager --version >/dev/null 2>&1; then
  echo "Installing cargo-packager (one-time)…"
  cargo install cargo-packager --locked
fi

cargo build --release
cargo packager --release --formats deb,appimage "$@"
echo "Bundles are in target/release/bundle/."
