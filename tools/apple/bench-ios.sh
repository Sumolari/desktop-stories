#!/usr/bin/env bash
# The benchmark of the iOS app on a device (apple/README.md). It runs the debug build of
# the device (build it first) with `--bench` at 120 and 60 Hz, with Game Mode on and off,
# while Instruments records Power Profiler and Activity Monitor. For Game Mode off it makes
# a copy of the app with the Game Mode keys false, signed again with the same identity and
# entitlements. Writes the reports (bench-<label>.json) and the recordings (<label>.trace)
# to OUT; tools/apple/bench-report.mjs makes the summary.
#
# Usage: tools/apple/bench-ios.sh DEVICE-UDID OUT [SECONDS-OF-EACH-SEED]
# Run it outside the development shell: xcrun must use Xcode, not the SDK of the shell.
set -euo pipefail

device="${1:?the UDID of the device (xcrun devicectl list devices)}"
out="${2:?the folder of the results}"
seconds="${3:-60}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
app="$root/apple/build/DerivedData/Build/Products/Debug-iphoneos/Desktop Stories.app"
bundle=is.llu.desktop-stories
seeds=3
cool_down=60
unset DEVELOPER_DIR SDKROOT

[ -d "$app" ] || { echo "bench-ios: build the device app first" >&2; exit 1; }
mkdir -p "$out"

# Game Mode off: the same app, with the keys of Game Mode false.
off="$out/game-mode-off/Desktop Stories.app"
rm -rf "$out/game-mode-off"
mkdir -p "$out/game-mode-off"
cp -R "$app" "$off"
/usr/bin/codesign -d --entitlements :- "$app" > "$out/game-mode-off/entitlements.plist" 2>/dev/null
identity="$(/usr/bin/codesign -dvv "$app" 2>&1 | sed -n 's/^Authority=\(Apple Development: .*\)$/\1/p' | head -1)"
/usr/bin/plutil -replace LSSupportsGameMode -bool NO "$off/Info.plist"
/usr/bin/plutil -replace GCSupportsGameMode -bool NO "$off/Info.plist"
/usr/bin/codesign -f -s "$identity" --entitlements "$out/game-mode-off/entitlements.plist" \
  --generate-entitlement-der "$off" 2>/dev/null

# run LABEL APP FPS: one benchmark run.
run() {
  local label="$1" bundle_path="$2" fps="$3"
  echo "bench-ios: $label"
  /usr/bin/xcrun devicectl device install app --device "$device" "$bundle_path" >/dev/null
  rm -rf "$out/$label.trace"
  /usr/bin/xcrun xctrace record --template "Power Profiler" --instrument "Activity Monitor" \
    --device "$device" --output "$out/$label.trace" \
    --time-limit "$((seconds * seeds + 20))s" \
    --launch -- "$bundle" --muted --bench --bench-seconds "$seconds" --fps "$fps" \
    --bench-label "$label" 2>&1 | tail -3
  /usr/bin/xcrun devicectl device copy from --device "$device" --domain-type appDataContainer \
    --domain-identifier "$bundle" --source "Documents/bench-$label.json" \
    --destination "$out/bench-$label.json" >/dev/null
}

# The order on, off, off, on spreads the warming of the device over both Game Mode states.
run game-mode-on-120 "$app" 120
sleep "$cool_down"
run game-mode-off-120 "$off" 120
sleep "$cool_down"
run game-mode-off-60 "$off" 60
sleep "$cool_down"
run game-mode-on-60 "$app" 60
# The device keeps the normal app.
/usr/bin/xcrun devicectl device install app --device "$device" "$app" >/dev/null
echo "bench-ios: done, $out"
