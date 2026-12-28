#!/usr/bin/env bash
# Copy filled-in values from the main clone's .env to GitHub Actions secrets
# (keys, tokens) and repository variables (non-secret settings such as URLs).
#
#   scripts/push-ci-settings.sh [--dry-run] [--env FILE]
#
# Only known variable names (see dot.env) are pushed, and only when non-empty;
# an empty optional secret (EMPTY_OK) deletes its old value instead.
# Secret values are never printed; --dry-run lists the names that would be set.
# Requires: gh (authenticated) unless --dry-run.
set -euo pipefail

REPO="soylent-io/stint-time-tracker"
SECRETS=(
  JIBBLE_CLIENT_ID JIBBLE_CLIENT_SECRET CLOCKIFY_API_KEY
  SOLIDTIME_API_TOKEN SOLIDTIME_EMPLOYEE_API_TOKEN KIMAI_API_TOKEN TOGGL_API_TOKEN
  APPLE_CERTIFICATE_P12 APPLE_CERTIFICATE_PASSWORD APPLE_API_KEY_P8
  AZURE_CLIENT_SECRET WINDOWS_PFX_BASE64 WINDOWS_PFX_PASSWORD
  ANDROID_KEYSTORE_BASE64 ANDROID_KEYSTORE_PASSWORD
)
# Secrets that may be empty (a .p12 without password). GitHub can't store an
# empty secret, and a missing one reads as empty in workflows.
EMPTY_OK=(APPLE_CERTIFICATE_PASSWORD)
# Read in workflows as `vars.NAME`. Signing identifiers are useless without
# the matching secret, so they stay readable here.
VARIABLES=(
  JIBBLE_ENV CLOCKIFY_WORKSPACE_ID KIMAI_URL SOLIDTIME_URL TOGGL_WORKSPACE_ID
  APPLE_TEAM_ID APPLE_API_KEY_ID APPLE_API_ISSUER AZURE_TENANT_ID AZURE_CLIENT_ID
  AZURE_TRUSTED_SIGNING_ENDPOINT AZURE_TRUSTED_SIGNING_ACCOUNT AZURE_CERTIFICATE_PROFILE
  APPLE_TESTFLIGHT ANDROID_KEY_ALIAS
)

DRY_RUN=0
ENV_FILE=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run) DRY_RUN=1; shift ;;
    --env) ENV_FILE="$2"; shift 2 ;;
    -h|--help) sed -n '2,8p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

# shellcheck source-path=SCRIPTDIR source=lib/dotenv.sh
. "$(dirname "$0")/lib/dotenv.sh"
[[ -n "$ENV_FILE" ]] || ENV_FILE="$(dotenv_main_file "$(dirname "$0")")"
[[ -f "$ENV_FILE" ]] || { echo "No .env at $ENV_FILE (cp dot.env .env and fill it in)" >&2; exit 1; }
[[ $DRY_RUN -eq 1 ]] || command -v gh >/dev/null || { echo "gh not found" >&2; exit 1; }

# Secrets that exist now, so a name moved to VARIABLES loses its old secret.
EXISTING_SECRETS=""
[[ $DRY_RUN -eq 1 ]] || EXISTING_SECRETS=" $(gh secret list --repo "$REPO" --json name --jq '.[].name' | tr '\n' ' ')"

# push KIND NAME...: sets each non-empty NAME as a `gh KIND` (secret or variable).
push() {
  local kind="$1" count=0 name val
  shift
  for name in "$@"; do
    val="$(dotenv_value "$ENV_FILE" "$name")"
    if [[ -z "$val" ]]; then
      if [[ $kind == secret && " ${EMPTY_OK[*]} " == *" $name "* ]]; then
        if [[ $DRY_RUN -eq 1 ]]; then
          echo "would delete secret $name if set (empty)"
        elif [[ $EXISTING_SECRETS == *" $name "* ]]; then
          gh secret delete "$name" --repo "$REPO"
          echo "deleted secret $name (empty)"
        fi
      fi
      continue
    fi
    if [[ $DRY_RUN -eq 1 ]]; then
      echo "would set $kind $name"
    else
      printf '%s' "$val" | gh "$kind" set "$name" --repo "$REPO"
      echo "set $kind $name"
      if [[ $kind == variable && $EXISTING_SECRETS == *" $name "* ]]; then
        gh secret delete "$name" --repo "$REPO"
        echo "deleted secret $name (now a variable)"
      fi
    fi
    count=$((count + 1))
  done
  echo "$count ${kind}(s) $([[ $DRY_RUN -eq 1 ]] && echo 'would be ' )set for $REPO."
}

# ${A[@]+...}: an empty array is "unbound" under set -u in macOS bash 3.2.
push secret ${SECRETS[@]+"${SECRETS[@]}"}
push variable ${VARIABLES[@]+"${VARIABLES[@]}"}
