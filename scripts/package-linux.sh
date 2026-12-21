#!/usr/bin/env bash
# Package the Linux .deb and AppImage from an existing release build.
# Usage: scripts/package-linux.sh [--target <triple>]
set -euo pipefail
cd "$(dirname "$0")/.."

cargo packager --release --formats deb "$@"

# appimagetool refuses an AppDir whose AppRun other users can't execute, and
# cargo-packager copies its cached AppRun with mode 0744. If the AppImage fails,
# make the cached AppRun executable for everyone, clear the half-built AppDir
# (cp onto an existing file keeps that file's mode) and package again.
if ! cargo packager --release --formats appimage "$@"; then
  cache="${XDG_CACHE_HOME:-$HOME/.cache}/.cargo-packager/AppImage"
  ls "$cache"/AppRun-* >/dev/null 2>&1 || exit 1
  chmod a+rx "$cache"/AppRun-*
  rm -rf target/release/bundle/.cargo-packager/appimage
  cargo packager --release --formats appimage "$@"
fi
