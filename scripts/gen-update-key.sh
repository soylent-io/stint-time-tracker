#!/usr/bin/env bash
# Generate the minisign key pair that signs Stint updates (see openspec/changes/add-auto-update).
#
#   scripts/gen-update-key.sh [--no-upload] [--key-dir DIR]
#
# - Secret key stays outside the repo (default ~/.config/stint-dev/update-key); back it up in a
#   password manager. Without it, published apps can never be updated again (docs/release.md).
# - Public key is written to packaging/update-signing.pub (committed; embedded in the app).
# - Unless --no-upload: uploads the secret key and its password, if not empty, as GitHub Actions
#   secrets UPDATE_SIGNING_KEY and UPDATE_SIGNING_KEY_PASSWORD (asks for the password; nothing is printed).
# - The key is Ed25519; minisign 2 makes SLH-DSA keys by default.
# Requires: minisign 2 (brew install minisign, or https://github.com/jedisct1/minisign/releases),
# gh (authenticated).
set -euo pipefail

REPO="soylent-io/stint-time-tracker"
KEY_DIR="${HOME}/.config/stint-dev/update-key"
UPLOAD=1
while [[ $# -gt 0 ]]; do
  case "$1" in
    --no-upload) UPLOAD=0; shift ;;
    --key-dir) KEY_DIR="$2"; shift 2 ;;
    -h|--help) sed -n '2,13p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
SECRET="${KEY_DIR}/stint-update.key"
PUBLIC="${KEY_DIR}/stint-update.pub"
REPO_PUBLIC="${ROOT}/packaging/update-signing.pub"

command -v minisign >/dev/null || { echo "minisign not found (brew install minisign)" >&2; exit 1; }
MINISIGN_VERSION="$(minisign -v | awk '{print $2}')"
[[ "${MINISIGN_VERSION%%.*}" -ge 2 ]] || { echo "minisign 2 or later needed, found $MINISIGN_VERSION" >&2; exit 1; }
[[ $UPLOAD -eq 0 ]] || command -v gh >/dev/null || { echo "gh not found; install it or pass --no-upload" >&2; exit 1; }

if [[ -e "$SECRET" ]]; then
  echo "A key already exists at $SECRET; refusing to overwrite. Rotating keys needs a release signed with the old key first." >&2
  exit 1
fi

if [[ -e "$REPO_PUBLIC" ]]; then
  echo "packaging/update-signing.pub exists; installed apps trust that key. To change it, see docs/release.md." >&2
  exit 1
fi

mkdir -p "$KEY_DIR"
chmod 700 "$KEY_DIR"
echo "Generating key pair in $KEY_DIR (minisign asks for a password twice)."
minisign -G -E -p "$PUBLIC" -s "$SECRET"
chmod 600 "$SECRET"

mkdir -p "$(dirname "$REPO_PUBLIC")"
cp "$PUBLIC" "$REPO_PUBLIC"
echo "Public key written to ${REPO_PUBLIC#"$ROOT"/} (commit it)."

if [[ $UPLOAD -eq 1 ]]; then
  gh secret set UPDATE_SIGNING_KEY --repo "$REPO" < "$SECRET"
  IFS= read -rsp "Same key password, for UPDATE_SIGNING_KEY_PASSWORD (Enter if empty): " PASSWORD
  echo
  # A missing secret reads as empty in workflows.
  if [[ -n "$PASSWORD" ]]; then
    printf '%s' "$PASSWORD" | gh secret set UPDATE_SIGNING_KEY_PASSWORD --repo "$REPO"
  fi
  echo "Uploaded to $REPO."
fi

echo "Back up $SECRET and its password in your password manager."
