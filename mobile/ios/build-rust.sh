#!/bin/bash
# Builds the `stint` binary with cargo and installs it as the app's
# executable. Run by the Xcode build phase from `project.yml`.
set -euo pipefail

ROOT="$(cd "$SRCROOT/../.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
# Xcode points SDKROOT at the iOS SDK, which breaks host build scripts.
unset SDKROOT

case "$CONFIGURATION" in
  Release) PROFILE=release; DIR=release ;;
  *) PROFILE=dev; DIR=debug ;;
esac

# The simulator reads entitlements from the binary, not from the signature.
LINK=()
if [[ "$PLATFORM_NAME" == iphonesimulator ]]; then
  XCENT="$TARGET_TEMP_DIR/$FULL_PRODUCT_NAME-Simulated.xcent"
  LINK=(-C "link-arg=-Wl,-sectcreate,__TEXT,__entitlements,$XCENT"
    -C "link-arg=-Wl,-sectcreate,__TEXT,__ents_der,$XCENT.der")
fi

BINARIES=()
for arch in $ARCHS; do
  case "$PLATFORM_NAME-$arch" in
    iphoneos-arm64) triple=aarch64-apple-ios ;;
    iphonesimulator-arm64) triple=aarch64-apple-ios-sim ;;
    iphonesimulator-x86_64) triple=x86_64-apple-ios ;;
    *) echo "error: unsupported target $PLATFORM_NAME-$arch" >&2; exit 1 ;;
  esac
  cargo rustc -p tt-app --bin stint --locked --target "$triple" --profile "$PROFILE" -- ${LINK[@]+"${LINK[@]}"}
  BINARIES+=("$CARGO_TARGET_DIR/$triple/$DIR/stint")
done

OUTPUT="$TARGET_BUILD_DIR/$EXECUTABLE_PATH"
mkdir -p "$(dirname "$OUTPUT")"
lipo -create "${BINARIES[@]}" -output "$OUTPUT"
