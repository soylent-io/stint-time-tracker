#!/usr/bin/env bash
# Build the .deb and .rpm for Linux x86_64.
#
#   scripts/package-linux.sh [--no-build] [--out DIR]
#
# Writes <out>/stint_<version>_linux_x86_64.{deb,rpm} (default out: dist/) and prints their paths.
# Package metadata lives in crates/tt-app/Cargo.toml. Linux packages are not signed.
# Requires: cargo-deb, cargo-generate-rpm, dpkg-dev (dpkg-shlibdeps for `$auto` dependencies).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BUILD=1
OUT="$ROOT/dist"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --no-build) BUILD=0; shift ;;
    --out) OUT="$2"; shift 2 ;;
    -h|--help) sed -n '2,/^set /{/^#/p;}' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

# shellcheck source-path=SCRIPTDIR source=lib/package.sh
. "$(dirname "$0")/lib/package.sh"

if [[ $BUILD -eq 1 ]]; then
  cargo build --release -p tt-app --locked
fi
# Debian changelog (lintian wants one); cargo-deb reads it from this path.
mkdir -p target/packaging
cat >target/packaging/changelog <<CHANGELOG
$APP_SHORT_NAME ($APP_PKG_VERSION-1) unstable; urgency=medium

  * Release $APP_VERSION.

 -- $APP_MAINTAINER  $(LC_ALL=C date -u '+%a, %d %b %Y %H:%M:%S +0000')
CHANGELOG

DEB="$OUT/$(artifact_name linux x86_64 "" deb)"
RPM="$OUT/$(artifact_name linux x86_64 "" rpm)"
cargo deb -p tt-app --no-build --deb-version "$APP_PKG_VERSION-1" -o "$DEB" >/dev/null
cargo generate-rpm -p crates/tt-app -s "version = \"$APP_PKG_VERSION\"" --target-dir "${CARGO_TARGET_DIR:-$ROOT/target}" -o "$RPM"
echo "$DEB"
echo "$RPM"
