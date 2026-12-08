#!/usr/bin/env bash
# Build release binaries on a Linux build host via acola and bring them back.
#
#   scripts/dist.sh [--host HOST] [linux] [windows] [macos-arm64] [macos-x86_64]
#
# No platform given: all four. On the host (default builder-dev): cargo for Linux,
# cargo-xwin for Windows, cargo-zigbuild for macOS. .acola keeps target/ there; only
# the binaries come back, to dist/target/<triple>/release/. Installers are made by the
# package-*.sh scripts, e.g. on a Mac:
#   CARGO_TARGET_DIR=dist/target scripts/package-macos.sh --target aarch64-apple-darwin --no-build
# Requires: acola (ACOLA, default ~/bin/acola) and the toolchains on the host; Windows
# also needs llvm-rc there (or RC_PATH), which embeds the exe's icon and version info.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ACOLA="${ACOLA:-$HOME/bin/acola}"
HOST="builder-dev"
PLATFORMS=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --host) HOST="$2"; shift 2 ;;
    linux|windows|macos-arm64|macos-x86_64) PLATFORMS+=("$1"); shift ;;
    -h|--help) sed -n '2,/^set /{/^#/p;}' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
[[ ${#PLATFORMS[@]} -gt 0 ]] || PLATFORMS=(linux windows macos-arm64 macos-x86_64)
[[ -x "$ACOLA" ]] || { echo "acola not found at $ACOLA (set ACOLA)" >&2; exit 1; }

# keep TRIPLE BIN: shell code that copies target/TRIPLE/release/BIN into dist/target/.
keep() {
  printf '; mkdir -p dist/target/%s/release && cp target/%s/release/%s dist/target/%s/release/' "$1" "$1" "$2" "$1"
}

# shellcheck disable=SC2016 # expands on the host
remote='set -eu; . ~/.acola/env/profile; PATH=~/.acola/env/bin:$PATH'
for p in "${PLATFORMS[@]}"; do
  case "$p" in
    linux)
      remote+='; cargo build --release -p tt-app --locked --target x86_64-unknown-linux-gnu'
      remote+="$(keep x86_64-unknown-linux-gnu stint)" ;;
    windows)
      remote+='; cargo xwin build --release -p tt-app --locked --target x86_64-pc-windows-msvc'
      remote+="$(keep x86_64-pc-windows-msvc stint.exe)" ;;
    macos-*)
      t="$([[ $p == macos-arm64 ]] && echo aarch64-apple-darwin || echo x86_64-apple-darwin)"
      remote+="; cargo zigbuild --release -p tt-app --locked --target $t$(keep "$t" stint)" ;;
  esac
done

cd "$ROOT"
"$ACOLA" "$HOST" -- sh -c "$remote"

find dist/target -path '*/release/stint*' -type f | sort
