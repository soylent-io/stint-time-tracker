#!/usr/bin/env bash
# Generates mobile/ios/Stint.xcodeproj and builds the simulator app, signed ad hoc:
# target/xcode/Build/Products/Debug-iphonesimulator/Stint.app. Extra arguments go to xcodebuild.
#
#   mobile/ios/build.sh [ARG...]
#
# Requires: Xcode, XcodeGen and the Rust iOS targets (docs/mobile.md).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source-path=SCRIPTDIR source=../../scripts/lib/package.sh
. "$ROOT/scripts/lib/package.sh"

STINT_VERSION="$APP_NUMERIC_VERSION" xcodegen generate --quiet --spec mobile/ios/project.yml
xcodebuild -quiet -project mobile/ios/Stint.xcodeproj -scheme Stint -configuration Debug \
  -sdk iphonesimulator -derivedDataPath target/xcode \
  ARCHS="$(uname -m)" CODE_SIGN_IDENTITY=- "$@" build
