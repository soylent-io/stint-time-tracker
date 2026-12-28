# shellcheck shell=bash
# Shared by the packaging scripts. Source after setting ROOT (repository root).
# Changes to ROOT (so rustup picks the pinned toolchain) and sets APP_ID, APP_NAME,
# APP_SHORT_NAME, APP_VERSION and APP_MAINTAINER from crates/tt-app/Cargo.toml, plus
# APP_NUMERIC_VERSION (26.11.0 for 26.11.0-rc1; macOS, MSI and iOS accept only numbers),
# APP_BUILD_NUMBER (of the mobile apps, see version.sh) and
# APP_PKG_VERSION (26.11.0~rc1; sorts before 26.11.0 in dpkg and rpm, which reject or misorder "-").

# shellcheck source-path=SCRIPTDIR source=dotenv.sh
. "$(dirname "${BASH_SOURCE[0]}")/dotenv.sh"
# shellcheck source-path=SCRIPTDIR source=version.sh
. "$(dirname "${BASH_SOURCE[0]}")/version.sh"
# OUT (output dir) stays relative to the caller's directory.
if [[ -n "${OUT:-}" ]]; then OUT="$(mkdir -p "$OUT" && cd "$OUT" && pwd)"; fi
cd "$ROOT" || exit 1

# Windows runners have `python`, not always `python3`.
PYTHON="$(command -v python3 || command -v python)" || { echo "python3 not found" >&2; exit 1; }

# shellcheck disable=SC2034 # used by the sourcing scripts
{
  read -r APP_ID
  read -r APP_NAME
  read -r APP_SHORT_NAME
  read -r APP_VERSION
  read -r APP_MAINTAINER
} < <(cargo metadata --no-deps --format-version 1 | "$PYTHON" -c '
import json, sys
p = next(p for p in json.load(sys.stdin)["packages"] if p["name"] == "tt-app")
app = p["metadata"]["app"]
# Binary write: no CRLF line ends on Windows.
values = [app["id"], app["name"], app["short-name"], p["version"], p["metadata"]["deb"]["maintainer"]]
sys.stdout.buffer.write("".join(v + "\n" for v in values).encode())') ||
  { echo "cannot read app metadata from Cargo.toml (cargo metadata failed?)" >&2; exit 1; }

# Releases are X.Y.Z or X.Y.Z-rcN: the mappings below cover no other SemVer forms.
# shellcheck disable=SC2034 # used by the sourcing scripts
APP_BUILD_NUMBER="$(build_number "$APP_VERSION")" || exit 1
# shellcheck disable=SC2034 # used by the sourcing scripts
{
  APP_NUMERIC_VERSION="${APP_VERSION%%-*}"
  APP_PKG_VERSION="$APP_NUMERIC_VERSION"
  if [[ "$APP_VERSION" == *-* ]]; then APP_PKG_VERSION+="~${APP_VERSION#*-}"; fi
}

# artifact_name OS ARCH SUFFIX EXT -> stint_<version>_<os>_<arch><suffix>.<ext>
artifact_name() {
  printf '%s_%s_%s_%s%s.%s' "$APP_SHORT_NAME" "$APP_VERSION" "$1" "$2" "$3" "$4"
}

# signing_load NAME...: takes unset signing variables from the main clone's .env.
signing_load() {
  dotenv_export "$(dotenv_main_file "$ROOT")" "$@"
}

# signing_complete NAME...: true when every variable is non-empty. Warns (names only)
# when some are set and others missing, so a typo does not silently mean unsigned.
signing_complete() {
  local name set=() missing=()
  for name in "$@"; do
    if [[ -n "${!name:-}" ]]; then set+=("$name"); else missing+=("$name"); fi
  done
  [[ ${#missing[@]} -eq 0 ]] && return 0
  [[ ${#set[@]} -eq 0 ]] || echo "warning: signing variables missing: ${missing[*]}" >&2
  return 1
}
