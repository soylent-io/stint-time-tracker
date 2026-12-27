#!/usr/bin/env bash
# Builds Stint and starts it on the connected Android device or emulator.
# Without one, boots a headless emulator (its data is in target/android/avd).
#
#   scripts/run-android.sh [--no-build]
#
# Several devices: choose with ANDROID_SERIAL, else the emulator is used. Screen: `adb exec-out screencap -p`.
# Stop the emulator with `adb emu kill`. See docs/mobile.md.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source-path=SCRIPTDIR source=lib/package.sh
. "$ROOT/scripts/lib/package.sh"

BUILD=1
while [[ $# -gt 0 ]]; do
  case "$1" in
    --no-build) BUILD=; shift ;;
    -h|--help) sed -n '2,/^set /{/^#/p;}' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
export PATH="$PATH:$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$ANDROID_HOME/cmdline-tools/latest/bin"

[[ -z "$BUILD" ]] || mobile/android/build.sh

if ! adb get-state >/dev/null 2>&1; then
  export ANDROID_AVD_HOME="$PWD/target/android/avd"
  mkdir -p "$ANDROID_AVD_HOME"
  [[ -e "$ANDROID_AVD_HOME/stint.ini" ]] ||
    avdmanager create avd --name stint --device pixel_6 \
      --package "system-images;android-35;google_apis;x86_64" </dev/null
  # Other devices may be connected but not usable.
  export ANDROID_SERIAL=emulator-5554
  nohup emulator -avd stint -port 5554 -no-window -no-audio -no-boot-anim -no-snapshot \
    -gpu swiftshader_indirect >target/android/emulator.log 2>&1 &
  until [[ "$(adb shell getprop sys.boot_completed 2>/dev/null)" == 1* ]]; do
    kill -0 $! 2>/dev/null ||
      { echo "the emulator stopped; see target/android/emulator.log" >&2; exit 1; }
    sleep 1
  done
  # Late overlay changes would recreate the activity, which hangs the app
  # (docs/mobile.md, known problems).
  adb shell am wait-for-broadcast-idle >/dev/null
fi

adb install -r target/android/app/outputs/apk/debug/app-debug.apk
adb shell am start -n "$APP_ID/android.app.NativeActivity"
