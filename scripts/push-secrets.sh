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

if [[ -z "$ENV_FILE" ]]; then
  common="$(git -C "$(dirname "$0")" rev-parse --path-format=absolute --git-common-dir)"
  ENV_FILE="$(dirname "$common")/.env"
fi
[[ -f "$ENV_FILE" ]] || { echo "No .env at $ENV_FILE (cp dot.env .env and fill it in)" >&2; exit 1; }
[[ $DRY_RUN -eq 1 ]] || command -v gh >/dev/null || { echo "gh not found" >&2; exit 1; }

# Parse KEY=VALUE lines without executing the file.
value_of() {
  local name="$1" line val=""
  while IFS= read -r line || [[ -n "$line" ]]; do
    [[ "$line" =~ ^[[:space:]]*# ]] && continue
    if [[ "$line" =~ ^[[:space:]]*${name}=(.*)$ ]]; then
      val="${BASH_REMATCH[1]}"
      val="${val%$'\r'}"
      if [[ "$val" =~ ^\"(.*)\"$ || "$val" =~ ^\'(.*)\'$ ]]; then val="${BASH_REMATCH[1]}"; fi
    fi
  done < "$ENV_FILE"
  printf '%s' "$val"
}

count=0
for name in "${NAMES[@]}"; do
  val="$(value_of "$name")"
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
