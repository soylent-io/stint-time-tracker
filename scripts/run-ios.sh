#!/usr/bin/env bash
# Builds Stint and starts it on an iOS simulator.
#
#   scripts/run-ios.sh [--no-build] [DEVICE]
#
# DEVICE is a simulator name or id, default "iPhone 17". Boots it without
# opening the Simulator app; open that to see the screen:
#   open -a Simulator
# Stop it with `xcrun simctl shutdown DEVICE`. See docs/mobile.md.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source-path=SCRIPTDIR source=lib/package.sh
. "$ROOT/scripts/lib/package.sh"

APP="$ROOT/target/xcode/Build/Products/Debug-iphonesimulator/Stint.app"
DEVICE="iPhone 17"
BUILD=1
while [[ $# -gt 0 ]]; do
  case "$1" in
    --no-build) BUILD=; shift ;;
    -h|--help) sed -n '2,/^set /{/^#/p;}' "$0"; exit 0 ;;
    -*) echo "unknown argument: $1" >&2; exit 2 ;;
    *) DEVICE="$1"; shift ;;
  esac
done
[[ -z "$BUILD" ]] || "$ROOT/mobile/ios/build.sh"

# Boots the simulator if needed and waits until it is ready.
xcrun simctl bootstatus "$DEVICE" -b >&2
xcrun simctl install "$DEVICE" "$APP"
xcrun simctl launch --terminate-running-process "$DEVICE" "$APP_ID"
