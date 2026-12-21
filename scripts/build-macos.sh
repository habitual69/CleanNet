#!/usr/bin/env bash
# Build CleanNet on macOS. Produces .app and .dmg bundles under
# target/release/bundle/. Requires Xcode Command Line Tools and Rust.
set -euo pipefail
cd "$(dirname "$0")/.."

if ! command -v cargo >/dev/null 2>&1; then
  echo "cargo was not found. Install Rust from https://rustup.rs and retry." >&2
  exit 1
fi
if ! xcode-select -p >/dev/null 2>&1; then
  echo "Xcode Command Line Tools are missing. Run: xcode-select --install" >&2
  exit 1
fi
if ! cargo packager --version >/dev/null 2>&1; then
  echo "Installing cargo-packager (one-time)…"
  cargo install cargo-packager --locked
fi

cargo build --release
cargo packager --release --formats app,dmg "$@"
echo "Bundles are in target/release/bundle/."
