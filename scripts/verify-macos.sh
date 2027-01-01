#!/usr/bin/env bash
# Check the signatures and notarization of a macOS disk image and the app in it.
#
#   scripts/verify-macos.sh [--require-signed] DMG
#
# A file named -unsigned must contain an ad-hoc signed app, and fails with --require-signed.
# Any other must be signed by APPLE_TEAM_ID (environment first, then the main clone's .env),
# notarized and stapled. Writes a summary to $GITHUB_STEP_SUMMARY, or else to stdout.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
REQUIRE_SIGNED=0
DMG=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --require-signed) REQUIRE_SIGNED=1; shift ;;
    -h|--help) sed -n '2,/^set /{/^#/p;}' "$0"; exit 0 ;;
    -*) echo "unknown argument: $1" >&2; exit 2 ;;
    *) [[ -z "$DMG" ]] || { echo "one disk image at a time" >&2; exit 2; }
       DMG="$1"; shift ;;
  esac
done
[[ -f "$DMG" ]] || { echo "disk image not found: $DMG" >&2; exit 2; }

# shellcheck source-path=SCRIPTDIR source=lib/signing.sh
. "$ROOT/scripts/lib/signing.sh"
# shellcheck source-path=SCRIPTDIR source=lib/macos-signing.sh
. "$ROOT/scripts/lib/macos-signing.sh"

NAME="$(basename "$DMG")"
SIGNED="$(signing_expected "$NAME" "$REQUIRE_SIGNED")"
if [[ $SIGNED -eq 1 ]]; then
  signing_load APPLE_TEAM_ID
  signing_require APPLE_TEAM_ID
fi

work="$(mktemp -d)"
mkdir "$work/mount"
cleanup() {
  hdiutil detach -quiet -force "$work/mount" 2>/dev/null || true
  # Not recursive: the image may still be mounted.
  rmdir "$work/mount" "$work" 2>/dev/null || true
}
trap cleanup EXIT
hdiutil attach -nobrowse -readonly -noautoopen -mountpoint "$work/mount" "$DMG" >/dev/null
apps=("$work/mount"/*.app)
[[ ${#apps[@]} -eq 1 && -d "${apps[0]}" ]] || { echo "$NAME: expected one app in the image" >&2; exit 1; }
APP="${apps[0]}"

RESULT=passed
REPORT=""
problem() {
  echo "$NAME: $*" >&2
  RESULT=FAILED
}
# check WHAT COMMAND...: a problem unless the command succeeds; shows its output then.
check() {
  local what="$1" output
  shift
  output="$("$@" 2>&1)" || problem "$what: $output"
}
# check_release WHAT FILE SPCTL_ARG...: signature, Gatekeeper's verdict and ticket.
check_release() {
  local what="$1" file="$2" info gatekeeper line
  shift 2
  info="$(codesign -dv --verbose=4 "$file" 2>&1)" || true
  while IFS= read -r line; do problem "$what: $line"; done < <(macos_signature_problems "$APPLE_TEAM_ID" <<<"$info")
  gatekeeper="$(spctl -a "$@" -vv "$file" 2>&1)" || true
  macos_is_notarized <<<"$gatekeeper" ||
    problem "$what: Gatekeeper does not see a notarized Developer ID: $gatekeeper"
  check "$what ticket" xcrun stapler validate "$file"
  REPORT+="- $what: $(sed -n 's/^source=//p' <<<"$gatekeeper")"$'\n'
  REPORT+="$(sed -n -E 's/^(Authority|TeamIdentifier|Timestamp)=(.*)/  - \1: \2/p' <<<"$info")"$'\n'
}

check "app signature" codesign --verify --deep --strict --verbose=2 "$APP"
if [[ $SIGNED -eq 0 ]]; then
  REPORT="- app: signed ad hoc, not notarized"
  info="$(codesign -dv --verbose=4 "$APP" 2>&1)" || true
  if ! macos_is_adhoc <<<"$info"; then
    problem "named -unsigned, but the app is not signed ad hoc"
    REPORT="- app: not signed ad hoc"
  fi
else
  check "image signature" codesign --verify --strict "$DMG"
  check_release app "$APP" -t exec
  check_release image "$DMG" -t open --context context:primary-signature
  entitlements="$(codesign -d --entitlements - "$APP" 2>/dev/null)" || problem "app: cannot read the entitlements"
  [[ -z "$entitlements" ]] || problem "app: unexpected entitlements: $entitlements"
fi
printf '### %s: signature checks %s\n\n%s\n' "$NAME" "$RESULT" "$REPORT" >>"${GITHUB_STEP_SUMMARY:-/dev/stdout}"
[[ $RESULT == passed ]]
