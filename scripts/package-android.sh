#!/usr/bin/env bash
# Build the Android APK and the app bundle for Google Play (arm64 and x86_64).
#
#   scripts/package-android.sh [--out DIR]
#
# Writes <out>/stint_<version>_android_universal[-debug-signed].{apk,aab} (default out: dist/)
# and prints their paths. Signs with the key of the ANDROID_* variables from dot.env when all
# are set (environment first, then the main clone's .env); otherwise with the machine's debug
# key and adds -debug-signed. Secret values are never printed.
# Requires: the tools of mobile/android/build.sh.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/dist"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --out) OUT="$2"; shift 2 ;;
    -h|--help) sed -n '2,/^set /{/^#/p;}' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

# shellcheck source-path=SCRIPTDIR source=lib/package.sh
. "$(dirname "$0")/lib/package.sh"
SIGNING_VARS=(ANDROID_KEYSTORE_BASE64 ANDROID_KEYSTORE_PASSWORD ANDROID_KEY_ALIAS)
signing_load "${SIGNING_VARS[@]}"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
unset STINT_KEYSTORE
if signing_complete "${SIGNING_VARS[@]}"; then
  SUFFIX=""
  base64 --decode <<<"$ANDROID_KEYSTORE_BASE64" >"$work/upload.keystore"
  export STINT_KEYSTORE="$work/upload.keystore" ANDROID_KEYSTORE_PASSWORD ANDROID_KEY_ALIAS
  # A wrong password or alias shows before the long build.
  keytool -list -keystore "$STINT_KEYSTORE" -storepass:env ANDROID_KEYSTORE_PASSWORD \
    -alias "$ANDROID_KEY_ALIAS" >/dev/null ||
    { echo "cannot read the Android key: wrong keystore, password or alias" >&2; exit 1; }
else
  SUFFIX="-debug-signed"
  echo "Android signing variables incomplete: signing with the debug key" >&2
fi
mobile/android/build.sh --release >&2

APK="$OUT/$(artifact_name android universal "$SUFFIX" apk)"
AAB="$OUT/$(artifact_name android universal "$SUFFIX" aab)"
cp target/android/app/outputs/apk/release/app-release.apk "$APK"
cp target/android/app/outputs/bundle/release/app-release.aab "$AAB"
apksigner="$(find "$ANDROID_HOME/build-tools" -name apksigner | sort -V | tail -1)"
"$apksigner" verify "$APK"
echo "$APK"
echo "$AAB"
