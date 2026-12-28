#!/usr/bin/env bash
# Build the iOS app for devices, or upload the built one to TestFlight.
#
#   scripts/package-ios.sh [--upload]
#
# Writes the unsigned archive target/ios/Stint.xcarchive and prints its path. --upload takes
# that archive; Xcode signs it with a certificate managed by Apple, using the APPLE_* variables
# below from dot.env (environment first, then the main clone's .env). Secret values are never printed.
# Requires: Xcode, XcodeGen and the Rust iOS targets (docs/mobile.md).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
UPLOAD=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --upload) UPLOAD=1; shift ;;
    -h|--help) sed -n '2,/^set /{/^#/p;}' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

# shellcheck source-path=SCRIPTDIR source=lib/package.sh
. "$(dirname "$0")/lib/package.sh"
ARCHIVE="$ROOT/target/ios/Stint.xcarchive"
if [[ $UPLOAD -eq 0 ]]; then
  mobile/ios/build.sh --release >&2
  # XcodeGen made it; the upload may run in another checkout.
  cp mobile/ios/Stint.entitlements "$ARCHIVE/"
  echo "$ARCHIVE"
  exit 0
fi

[[ -d "$ARCHIVE" ]] || { echo "no archive at $ARCHIVE: run scripts/package-ios.sh first" >&2; exit 1; }
SIGNING_VARS=(APPLE_TEAM_ID APPLE_API_KEY_ID APPLE_API_ISSUER APPLE_API_KEY_P8)
signing_load "${SIGNING_VARS[@]}"
signing_complete "${SIGNING_VARS[@]}" ||
  { echo "the upload needs ${SIGNING_VARS[*]} (docs/release.md)" >&2; exit 1; }
build="$(plutil -extract ApplicationProperties.CFBundleVersion raw "$ARCHIVE/Info.plist")"
[[ "$build" == "$APP_BUILD_NUMBER" ]] ||
  { echo "the archive is build $build, not $APP_BUILD_NUMBER: build it again" >&2; exit 1; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
# The export takes the entitlements from the archived app's signature.
sed "s/\$(AppIdentifierPrefix)/$APPLE_TEAM_ID./" "$ARCHIVE/Stint.entitlements" >"$work/app.entitlements"
codesign --force --sign - --entitlements "$work/app.entitlements" "$ARCHIVE/Products/Applications/Stint.app"

base64 --decode <<<"$APPLE_API_KEY_P8" >"$work/api-key.p8"
cat >"$work/export.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>method</key><string>app-store-connect</string>
  <key>destination</key><string>upload</string>
  <key>teamID</key><string>$APPLE_TEAM_ID</string>
  <key>signingStyle</key><string>automatic</string>
  <key>manageAppVersionAndBuildNumber</key><false/>
  <!-- The release profile strips them. -->
  <key>uploadSymbols</key><false/>
</dict>
</plist>
PLIST
xcodebuild -exportArchive -archivePath "$ARCHIVE" -exportPath "$work/export" \
  -exportOptionsPlist "$work/export.plist" -allowProvisioningUpdates \
  -authenticationKeyPath "$work/api-key.p8" -authenticationKeyID "$APPLE_API_KEY_ID" \
  -authenticationKeyIssuerID "$APPLE_API_ISSUER" >&2
echo "uploaded $APP_NUMERIC_VERSION ($APP_BUILD_NUMBER) to TestFlight" >&2
