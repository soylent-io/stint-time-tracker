#!/usr/bin/env bash
# Build the per-user .msi for Windows x64 (run in Git Bash on Windows).
#
#   scripts/package-windows.sh [--install-wix] [--no-build] [--out DIR]
#
# Writes <out>/stint_<version>_windows_x86_64[-unsigned].msi (default out: dist/) and prints its path.
# Signs stint.exe and the .msi when the AZURE_* (Artifact Signing, preferred) or the
# WINDOWS_PFX_* variables from dot.env are set (environment first, then the main
# clone's .env); otherwise adds -unsigned. Secret values are never printed.
# Requires: the .NET SDK (--install-wix installs the pinned WiX as a global dotnet tool),
# signtool (Windows SDK) for signing.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BUILD=1
INSTALL_WIX=0
OUT="$ROOT/dist"
WIX_VERSION="5.0.2" # WiX 6+ requires the Open Source Maintenance Fee
while [[ $# -gt 0 ]]; do
  case "$1" in
    --install-wix) INSTALL_WIX=1; shift ;;
    --no-build) BUILD=0; shift ;;
    --out) OUT="$2"; shift 2 ;;
    -h|--help) sed -n '2,/^set /{/^#/p;}' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

# shellcheck source-path=SCRIPTDIR source=lib/package.sh
. "$(dirname "$0")/lib/package.sh"
AZURE_VARS=(AZURE_TENANT_ID AZURE_CLIENT_ID AZURE_CLIENT_SECRET AZURE_TRUSTED_SIGNING_ENDPOINT
  AZURE_TRUSTED_SIGNING_ACCOUNT AZURE_CERTIFICATE_PROFILE)
PFX_VARS=(WINDOWS_PFX_BASE64 WINDOWS_PFX_PASSWORD)
signing_load "${AZURE_VARS[@]}" "${PFX_VARS[@]}"
# Artifact Signing client (signtool dlib); DefaultAzureCredential reads the AZURE_* credentials.
DLIB_PACKAGE="microsoft.artifactsigning.client"
DLIB_VERSION="1.0.151"

if [[ $INSTALL_WIX -eq 1 ]]; then
  dotnet tool install --global wix --version "$WIX_VERSION" >/dev/null 2>&1 ||
    dotnet tool update --global wix --version "$WIX_VERSION" >/dev/null
fi
[[ "$(wix --version 2>/dev/null)" == "$WIX_VERSION"* ]] ||
  { echo "WiX $WIX_VERSION not found: run with --install-wix" >&2; exit 1; }
if [[ $BUILD -eq 1 ]]; then
  cargo build --release -p tt-app --locked
fi
BIN="${CARGO_TARGET_DIR:-$ROOT/target}/release/$APP_SHORT_NAME.exe"
[[ -f "$BIN" ]] || { echo "binary not found: $BIN" >&2; exit 1; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cp "$BIN" "$work/$APP_SHORT_NAME.exe"

signtool_path() {
  local f found=""
  for f in "/c/Program Files (x86)/Windows Kits/10/bin/"*/x64/signtool.exe; do # sorted: newest SDK last
    [[ -f "$f" ]] && found="$f"
  done
  [[ -n "$found" ]] || { echo "signtool.exe not found (install the Windows SDK)" >&2; exit 1; }
  printf '%s' "$found"
}

SIGN_ARGS=()
if signing_complete "${AZURE_VARS[@]}"; then
  curl -sSfL -o "$work/dlib.zip" \
    "https://api.nuget.org/v3-flatcontainer/$DLIB_PACKAGE/$DLIB_VERSION/$DLIB_PACKAGE.$DLIB_VERSION.nupkg"
  "$PYTHON" - "$work/dlib.zip" "$work/dlib" "$work/metadata.json" <<'PY'
import json, os, sys, zipfile
archive, dlib_dir, metadata = sys.argv[1:]
with zipfile.ZipFile(archive) as z:
    z.extractall(dlib_dir, [n for n in z.namelist() if n.startswith("bin/x64/")])
json.dump({
    "Endpoint": os.environ["AZURE_TRUSTED_SIGNING_ENDPOINT"],
    "CodeSigningAccountName": os.environ["AZURE_TRUSTED_SIGNING_ACCOUNT"],
    "CertificateProfileName": os.environ["AZURE_CERTIFICATE_PROFILE"],
}, open(metadata, "w"))
PY
  SIGN_ARGS=(-tr http://timestamp.acs.microsoft.com
    -dlib "$(cygpath -w "$work/dlib/bin/x64/Azure.CodeSigning.Dlib.dll")"
    -dmdf "$(cygpath -w "$work/metadata.json")")
elif signing_complete "${PFX_VARS[@]}"; then
  base64 --decode <<<"$WINDOWS_PFX_BASE64" >"$work/cert.pfx"
  SIGN_ARGS=(-tr http://timestamp.digicert.com -f "$(cygpath -w "$work/cert.pfx")" -p "$WINDOWS_PFX_PASSWORD")
fi
if [[ ${#SIGN_ARGS[@]} -gt 0 ]]; then
  SUFFIX=""
  SIGNTOOL="$(signtool_path)"
  sign() { "$SIGNTOOL" sign -fd SHA256 -td SHA256 "${SIGN_ARGS[@]}" "$(cygpath -w "$1")" >/dev/null; }
else
  SUFFIX="-unsigned"
  echo "Windows signing variables incomplete: building an unsigned .msi" >&2
  sign() { :; }
fi

sign "$work/$APP_SHORT_NAME.exe"
MSI="$OUT/$(artifact_name windows x86_64 "$SUFFIX" msi)"
wix build "$ROOT/packaging/windows/main.wxs" -arch x64 \
  -d "Name=$APP_NAME" -d "ShortName=$APP_SHORT_NAME" -d "Version=$APP_NUMERIC_VERSION" \
  -d "Binary=$(cygpath -w "$work/$APP_SHORT_NAME.exe")" \
  -d "Icon=$(cygpath -w "$ROOT/packaging/icons/stint.ico")" \
  -o "$(cygpath -w "$MSI")"
# WiX writes a debug .wixpdb next to the MSI; keep it out of dist/ and the release.
rm -f "${MSI%.msi}.wixpdb"
sign "$MSI"
echo "$MSI"
