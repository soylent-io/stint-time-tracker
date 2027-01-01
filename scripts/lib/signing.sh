# shellcheck shell=bash
# Shared checks of the signing variables (names in dot.env). Source after setting ROOT.

# shellcheck source-path=SCRIPTDIR source=dotenv.sh
. "$(dirname "${BASH_SOURCE[0]}")/dotenv.sh"

# signing_load NAME...: takes unset signing variables from the main clone's .env.
signing_load() {
  dotenv_export "$(dotenv_main_file "$ROOT")" "$@"
}

# signing_missing NAME...: prints the names of the empty variables, never values.
signing_missing() {
  local name missing=""
  for name in "$@"; do
    [[ -n "${!name:-}" ]] || missing+="${missing:+ }$name"
  done
  echo "$missing"
}

# signing_complete NAME...: true when every variable is non-empty. Warns (names only)
# when some are set and others missing, so a typo does not silently mean unsigned.
signing_complete() {
  local missing
  missing="$(signing_missing "$@")"
  [[ -n "$missing" ]] || return 0
  [[ "$missing" == "$*" ]] || echo "warning: signing variables missing: $missing" >&2
  return 1
}

# signing_require NAME...: fails, naming what is missing.
signing_require() {
  local missing
  missing="$(signing_missing "$@")"
  [[ -z "$missing" ]] && return 0
  echo "signing needs variables that are not set: $missing (docs/release.md)" >&2
  return 1
}

# signing_expected FILE REQUIRE: whether FILE must be signed, from its name: 1, or 0 for
# an -unsigned one. That fails if REQUIRE is 1.
signing_expected() {
  if [[ "$1" != *-unsigned.* ]]; then
    echo 1
  elif [[ "$2" -eq 0 ]]; then
    echo 0
  else
    echo "$1: a final release must be signed" >&2
    return 1
  fi
}
