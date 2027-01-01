#!/usr/bin/env bash
# Build the .app bundle and the .dmg for one macOS architecture.
#
#   scripts/package-macos.sh [--target aarch64-apple-darwin|x86_64-apple-darwin] [--no-build] [--out DIR]
#                            [--require-signed]
#
# Writes <out>/stint_<version>_macos_<arch>[-unsigned].dmg (default out: dist/) and prints its path.
# Signs with Developer ID and notarizes when all APPLE_* variables from dot.env are set
# (environment first, then the main clone's .env); otherwise signs ad hoc and adds -unsigned,
# or fails before the build with --require-signed (final releases).
# Secret values are never printed.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TARGET=""
BUILD=1
REQUIRE_SIGNED=0
OUT="$ROOT/dist"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --target) TARGET="$2"; shift 2 ;;
    --no-build) BUILD=0; shift ;;
    --out) OUT="$2"; shift 2 ;;
    --require-signed) REQUIRE_SIGNED=1; shift ;;
    -h|--help) sed -n '2,/^set /{/^#/p;}' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

# shellcheck source-path=SCRIPTDIR source=lib/package.sh
. "$(dirname "$0")/lib/package.sh"
# shellcheck source-path=SCRIPTDIR source=lib/macos-signing.sh
. "$ROOT/scripts/lib/macos-signing.sh"
[[ -n "$TARGET" ]] || TARGET="$(rustc -vV | sed -n 's/^host: //p')"
case "$TARGET" in
  aarch64-apple-darwin) ARCH=arm64 ;;
  x86_64-apple-darwin) ARCH=x86_64 ;;
  *) echo "unsupported target: $TARGET" >&2; exit 2 ;;
esac
SIGNING_VARS=(APPLE_CERTIFICATE_P12 APPLE_TEAM_ID APPLE_API_KEY_ID APPLE_API_ISSUER APPLE_API_KEY_P8)
# The .p12 may have no password, so APPLE_CERTIFICATE_PASSWORD may be empty.
signing_load "${SIGNING_VARS[@]}" APPLE_CERTIFICATE_PASSWORD
if [[ $REQUIRE_SIGNED -eq 1 ]]; then signing_require "${SIGNING_VARS[@]}"; fi

if [[ $BUILD -eq 1 ]]; then
  cargo build --release -p tt-app --locked --target "$TARGET"
fi
BIN="${CARGO_TARGET_DIR:-$ROOT/target}/$TARGET/release/$APP_SHORT_NAME"
[[ -x "$BIN" ]] || { echo "binary not found: $BIN" >&2; exit 1; }
# Fail unless the binary has exactly the installer's architecture.
archs="$(lipo -archs "$BIN")"
[[ "$archs" == "$ARCH" ]] || { echo "$BIN has architecture '$archs', expected '$ARCH'" >&2; exit 1; }

work="$(mktemp -d)"
KEYCHAIN=""
cleanup() {
  # Also takes it out of the search list, and leaves that of a parallel run alone.
  if [[ -n "$KEYCHAIN" ]]; then security delete-keychain "$KEYCHAIN" 2>/dev/null || true; fi
  rm -rf "$work"
}
trap cleanup EXIT

# .app bundle
APP="$work/dmg/$APP_NAME.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/$APP_SHORT_NAME"
cp "$ROOT/packaging/icons/stint.icns" "$APP/Contents/Resources/$APP_SHORT_NAME.icns"
sed -e "s|@NAME@|$APP_NAME|g" -e "s|@SHORT_NAME@|$APP_SHORT_NAME|g" \
  -e "s|@ID@|$APP_ID|g" -e "s|@VERSION@|$APP_NUMERIC_VERSION|g" \
  "$ROOT/packaging/macos/Info.plist" >"$APP/Contents/Info.plist"
plutil -lint -s "$APP/Contents/Info.plist"

# Apple's Developer ID intermediate; an exported .p12 often lacks it.
INTERMEDIATE="$ROOT/packaging/macos/DeveloperIDG2CA.cer"
INTERMEDIATE_SHA256=f16cd3c54c7f83cea4bf1a3e6a0819c8aaa8e4a1528fd144715f350643d2df3a

SIGNED=0
if signing_complete "${SIGNING_VARS[@]}"; then
  SIGNED=1
  SUFFIX=""
  KEYCHAIN="$work/signing.keychain-db"
  kc_password="$(uuidgen)"
  base64 --decode <<<"$APPLE_CERTIFICATE_P12" >"$work/cert.p12"
  security create-keychain -p "$kc_password" "$KEYCHAIN"
  # Not locked on sleep: the .dmg is signed after the app's notarization.
  security set-keychain-settings -ut 3600 "$KEYCHAIN"
  security unlock-keychain -p "$kc_password" "$KEYCHAIN"
  security import "$work/cert.p12" -k "$KEYCHAIN" -P "${APPLE_CERTIFICATE_PASSWORD:-}" -T /usr/bin/codesign >/dev/null
  security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$kc_password" "$KEYCHAIN" >/dev/null
  rm -f "$work/cert.p12"
  shasum -a 256 -c - >/dev/null <<<"$INTERMEDIATE_SHA256  $INTERMEDIATE"
  # Fails when the .p12 had it.
  security import "$INTERMEDIATE" -k "$KEYCHAIN" >/dev/null 2>&1 || true
  # codesign finds the identity only while the keychain is in the search list
  # (as in GitHub's signing guide); deleting it on exit takes it out.
  search_list=()
  while IFS= read -r kc; do search_list+=("$kc"); done < <(security list-keychains -d user | sed 's/^ *"//; s/"$//')
  security list-keychains -d user -s "$KEYCHAIN" ${search_list[@]+"${search_list[@]}"}
  identity="$(security find-identity -p codesigning "$KEYCHAIN" | macos_identity "$APPLE_TEAM_ID")"
  [[ -n "$identity" ]] || { echo "no Developer ID Application identity for team $APPLE_TEAM_ID" >&2; exit 1; }
  security find-certificate -a -Z -p "$KEYCHAIN" | macos_certificate "$identity" >"$work/cert.pem"
  expires="$(openssl x509 -in "$work/cert.pem" -noout -enddate | cut -d= -f2)"
  case "$(macos_cert_expiry_status "$work/cert.pem")" in
    ok) ;;
    warn) echo "::warning::the Developer ID certificate expires on $expires: replace it (docs/release.md)" >&2 ;;
    *) echo "::error::the Developer ID certificate expired on $expires: replace it (docs/release.md)" >&2; exit 1 ;;
  esac
  sign() { codesign --force --options runtime --timestamp --keychain "$KEYCHAIN" --sign "$identity" "$@"; }
else
  SUFFIX="-unsigned"
  echo "Apple signing variables incomplete: building an ad-hoc signed, unsigned .dmg" >&2
  sign() { codesign --force --sign - "$@"; }
fi
sign "$APP" # also signs the main executable; the bundle has no nested code
codesign --verify --strict "$APP"

notary() {
  xcrun notarytool "$@" --key "$work/api-key.p8" --key-id "$APPLE_API_KEY_ID" --issuer "$APPLE_API_ISSUER"
}
# notarize FILE: submits FILE, waits for the result and shows the notary's log if it
# names any issues.
notarize() {
  local result status id log
  result="$(notary submit "$1" --wait --timeout 30m --output-format plist)" || true
  status="$(plutil -extract status raw -o - - <<<"$result" 2>/dev/null)" ||
    { echo "notarization did not finish: $result" >&2; return 1; }
  id="$(plutil -extract id raw -o - - <<<"$result")"
  log="$(notary log "$id")" || log="(no log)"
  if [[ "$status" != "Accepted" ]]; then
    echo "notarization $status (submission $id): $log" >&2
    return 1
  fi
  if grep -q '"severity"' <<<"$log"; then echo "notarization accepted with issues: $log" >&2; fi
}
if [[ $SIGNED -eq 1 ]]; then
  base64 --decode <<<"$APPLE_API_KEY_P8" >"$work/api-key.p8"
  # The app gets its own ticket: it is copied out of the image.
  ditto -c -k --keepParent "$APP" "$work/app.zip"
  notarize "$work/app.zip"
  xcrun stapler staple -q "$APP"
fi

# .dmg with an Applications link
ln -s /Applications "$work/dmg/Applications"
DMG="$OUT/$(artifact_name macos "$ARCH" "$SUFFIX" dmg)"
for attempt in 1 2 3; do # hdiutil sometimes fails with "Resource busy" on CI
  hdiutil create -quiet -volname "$APP_NAME" -srcfolder "$work/dmg" -format UDZO -ov "$DMG" && break
  [[ $attempt -lt 3 ]] || exit 1
  sleep 5
done

if [[ $SIGNED -eq 1 ]]; then
  sign "$DMG"
  notarize "$DMG"
  xcrun stapler staple -q "$DMG"
fi
echo "$DMG"
