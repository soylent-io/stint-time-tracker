#!/usr/bin/env bash
# Fail unless TAG is v<version of tt-app in Cargo.toml>.
#
#   scripts/check-version-tag.sh TAG
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TAG="${1:?usage: check-version-tag.sh TAG}"
# shellcheck source-path=SCRIPTDIR source=lib/package.sh
. "$(dirname "$0")/lib/package.sh"
if [[ "$TAG" != "v$APP_VERSION" ]]; then
  echo "::error::tag $TAG does not match the app version $APP_VERSION (expected v$APP_VERSION)" >&2
  exit 1
fi
echo "tag $TAG matches the app version"
