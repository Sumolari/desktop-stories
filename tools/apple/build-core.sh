#!/usr/bin/env bash
# Builds the Rust core of the Apple app (crate da-ffi) for all Apple platforms of the
# app, and writes:
# - apple/build/DaFFI.xcframework: the static libraries, with the C header and module map
#   of the bindings;
# - apple/Generated/da_ffi.swift: the Swift side of the bindings;
# - apple/Generated/Localizable.xcstrings: the texts of the Swift code, from the `apple-`
#   messages of crates/da-i18n/locales/*.ftl.
#
# Run it in the development shell (`da-apple core`). PROFILE=debug builds without
# optimization, and PROFILE=playtest builds the play test (crates/da-playtest). TARGETS (for example "aarch64-apple-darwin x86_64-apple-darwin") builds only
# those Rust targets, for a quick change on one platform: the other slices keep the
# libraries of the last full build, which can be older, or are not there.
set -euo pipefail

root="${PROJECT_ROOT:?enter the development shell from the project root}"
"$root/tools/vendor/wgpu.sh"
profile="${PROFILE:-release}"
cargo_profile=()
if [ "$profile" = release ]; then
  cargo_profile=(--release)
elif [ "$profile" = playtest ]; then
  cargo_profile=(--profile playtest --features playtest)
fi

# The oldest systems that Xcode 27 builds for (SDKSettings.plist, MinimumDeploymentTarget).
export IPHONEOS_DEPLOYMENT_TARGET=15.0
export TVOS_DEPLOYMENT_TARGET=15.0
export MACOSX_DEPLOYMENT_TARGET=12.0

targets=(
  aarch64-apple-ios
  aarch64-apple-ios-sim
  x86_64-apple-ios
  aarch64-apple-tvos
  aarch64-apple-tvos-sim
  aarch64-apple-darwin
  x86_64-apple-darwin
)
for target in ${TARGETS:-${targets[@]}}; do
  cargo build --quiet --manifest-path "$root/Cargo.toml" --package da-ffi \
    --target "$target" "${cargo_profile[@]}"
done

# A target without a library of this profile keeps its release library.
library() {
  local library="$root/target/$1/$profile/libda_ffi.a"
  [ -f "$library" ] || library="$root/target/$1/release/libda_ffi.a"
  echo "$library"
}

build="$root/apple/build"
headers="$build/headers"
rm -rf "$build/headers" "$build/DaFFI.xcframework"
mkdir -p "$headers"

# The bindings are the same for all targets: they come from the metadata in the library.
# The Swift side imports the C side as module da_ffiFFI.
bindgen=(cargo run --quiet --manifest-path "$root/Cargo.toml" --package da-ffi
  --features bindgen --bin uniffi-bindgen-swift --)
"${bindgen[@]}" "$(library aarch64-apple-darwin)" "$headers" --headers --modulemap \
  --module-name da_ffiFFI --modulemap-filename module.modulemap
mkdir -p "$root/apple/Generated"
"${bindgen[@]}" "$(library aarch64-apple-darwin)" "$root/apple/Generated" --swift-sources
cargo run --quiet --manifest-path "$root/Cargo.toml" --package da-i18n --bin apple-strings -- \
  "$root/apple/Generated/Localizable.xcstrings"

# The XCFramework, with the layout and Info.plist of `xcodebuild -create-xcframework`.
# That command of Xcode 27.2 writes the XCFramework but does not stop.
framework="$build/DaFFI.xcframework"
entries=""
# slice IDENTIFIER PLATFORM VARIANT TARGET...: one library of the XCFramework, from the
# libraries of the Rust targets (lipo joins them).
slice() {
  local identifier="$1" platform="$2" variant="$3"
  shift 3
  local folder="$framework/$identifier" inputs=() architectures=""
  for target in "$@"; do
    if [ ! -f "$(library "$target")" ]; then
      echo "da-apple: no library for $target, so none for $identifier"
      return
    fi
  done
  mkdir -p "$folder"
  cp -R "$headers" "$folder/Headers"
  for target in "$@"; do
    inputs+=("$(library "$target")")
    architectures+="<string>${target%%-*}</string>"
  done
  lipo -create "${inputs[@]}" -output "$folder/libda_ffi.a"
  architectures="${architectures//aarch64/arm64}"
  entries+="<dict><key>BinaryPath</key><string>libda_ffi.a</string>"
  entries+="<key>HeadersPath</key><string>Headers</string>"
  entries+="<key>LibraryIdentifier</key><string>$identifier</string>"
  entries+="<key>LibraryPath</key><string>libda_ffi.a</string>"
  entries+="<key>SupportedArchitectures</key><array>$architectures</array>"
  entries+="<key>SupportedPlatform</key><string>$platform</string>"
  if [ -n "$variant" ]; then
    entries+="<key>SupportedPlatformVariant</key><string>$variant</string>"
  fi
  entries+="</dict>"
}
slice ios-arm64 ios "" aarch64-apple-ios
slice ios-arm64_x86_64-simulator ios simulator aarch64-apple-ios-sim x86_64-apple-ios
slice tvos-arm64 tvos "" aarch64-apple-tvos
slice tvos-arm64-simulator tvos simulator aarch64-apple-tvos-sim
slice macos-arm64_x86_64 macos "" aarch64-apple-darwin x86_64-apple-darwin
cat > "$framework/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>AvailableLibraries</key><array>$entries</array>
<key>CFBundlePackageType</key><string>XFWK</string>
<key>XCFrameworkFormatVersion</key><string>1.0</string>
</dict></plist>
PLIST
plutil -lint "$framework/Info.plist" >/dev/null
echo "da-apple: wrote apple/build/DaFFI.xcframework, apple/Generated/da_ffi.swift and apple/Generated/Localizable.xcstrings"
