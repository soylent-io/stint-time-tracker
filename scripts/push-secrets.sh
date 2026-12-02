#!/usr/bin/env bash
# Copy filled-in values from the main clone's .env to GitHub Actions secrets.
#
#   scripts/push-secrets.sh [--dry-run] [--env FILE]
#
# Only known variable names (see dot.env) are pushed, and only when non-empty.
# Values are never printed; --dry-run lists the names that would be set.
# Requires: gh (authenticated) unless --dry-run.
set -euo pipefail

REPO="soylent-io/stint-time-tracker"
NAMES=(
  JIBBLE_CLIENT_ID JIBBLE_CLIENT_SECRET JIBBLE_ENV CLOCKIFY_API_KEY CLOCKIFY_WORKSPACE_ID
  SOLIDTIME_URL SOLIDTIME_API_TOKEN SOLIDTIME_EMPLOYEE_API_TOKEN KIMAI_URL KIMAI_API_TOKEN
  TOGGL_API_TOKEN TOGGL_WORKSPACE_ID
  APPLE_CERTIFICATE_P12 APPLE_CERTIFICATE_PASSWORD APPLE_TEAM_ID
  APPLE_API_KEY_ID APPLE_API_ISSUER APPLE_API_KEY_P8
  AZURE_TENANT_ID AZURE_CLIENT_ID AZURE_CLIENT_SECRET
  AZURE_TRUSTED_SIGNING_ENDPOINT AZURE_TRUSTED_SIGNING_ACCOUNT AZURE_CERTIFICATE_PROFILE
  WINDOWS_PFX_BASE64 WINDOWS_PFX_PASSWORD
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

count=0
for name in "${NAMES[@]}"; do
  val="$(dotenv_value "$ENV_FILE" "$name")"
  [[ -n "$val" ]] || continue
  if [[ $DRY_RUN -eq 1 ]]; then
    echo "would set $name"
  else
    printf '%s' "$val" | gh secret set "$name" --repo "$REPO"
    echo "set $name"
  fi
  count=$((count + 1))
done
echo "$count secret(s) $([[ $DRY_RUN -eq 1 ]] && echo 'would be ' )set for $REPO."
