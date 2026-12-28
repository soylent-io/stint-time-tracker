#!/usr/bin/env bash
# Generates mobile/ios/Stint.xcodeproj and builds the simulator app, signed ad hoc:
# target/xcode/Build/Products/Debug-iphonesimulator/Stint.app. Extra arguments go to xcodebuild.
# With --release, builds the unsigned archive for devices, target/ios/Stint.xcarchive.
#
#   mobile/ios/build.sh [--release] [ARG...]
#
# Requires: Xcode, XcodeGen and the Rust iOS targets (docs/mobile.md).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source-path=SCRIPTDIR source=../../scripts/lib/package.sh
. "$ROOT/scripts/lib/package.sh"

if [[ "${1:-}" == --release ]]; then
  shift
  # Xcode 27 needs an app with the UIScene life cycle, which winit lacks.
  xcode="$(xcodebuild -version | sed -n 's/^Xcode \([0-9]*\).*/\1/p')"
  [[ "$xcode" -lt 27 ]] || { echo "release builds need Xcode 26 (DEVELOPER_DIR), not $xcode" >&2; exit 1; }
  rm -rf target/ios/Stint.xcarchive
  # Unsigned: signing here would create a new development certificate on each CI machine.
  set -- -configuration Release -destination generic/platform=iOS \
    -archivePath target/ios/Stint.xcarchive CODE_SIGNING_ALLOWED=NO "$@" archive
else
  set -- -configuration Debug -sdk iphonesimulator \
    ARCHS="$(uname -m)" CODE_SIGN_IDENTITY=- "$@" build
fi

STINT_VERSION="$APP_NUMERIC_VERSION" STINT_BUILD="$APP_BUILD_NUMBER" \
  xcodegen generate --quiet --spec mobile/ios/project.yml
xcodebuild -quiet -project mobile/ios/Stint.xcodeproj -scheme Stint -derivedDataPath target/xcode "$@"
