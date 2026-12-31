#!/usr/bin/env bash
# The Apple app (apple/README.md). Subcommands:
#   core               build the Rust core and the Swift bindings (build-core.sh)
#   project            make apple/DesktopStories.xcodeproj from apple/project.yml (XcodeGen)
#   build [PLATFORM]   build the app without signing (so without iCloud); PLATFORM is ios, tvos, macos or all
#   release            build the release apps of macOS: universal, arm64 and x86_64
#   playtest           build the macOS app for the play test (crates/da-playtest)
#   open               open the project in Xcode
set -euo pipefail

root="${PROJECT_ROOT:?enter the development shell from the project root}"
apple="$root/apple"

# Xcode takes environment variables as build settings: the CC, SDKROOT and
# DEVELOPER_DIR of the development shell must not reach it.
xcode() {
  env -i HOME="$HOME" PATH="/usr/bin:/bin:/usr/sbin:/sbin" TMPDIR="${TMPDIR:-/tmp}" \
    USER="${USER:-}" LANG="${LANG:-en_US.UTF-8}" "$@"
}

project() {
  xcodegen generate --quiet --spec "$apple/project.yml" --project "$apple"
}

build() {
  local scheme="$1" destination="$2"
  xcode /usr/bin/xcodebuild -quiet -project "$apple/DesktopStories.xcodeproj" -scheme "$scheme" \
    -configuration Debug -destination "$destination" \
    -derivedDataPath "${3:-$apple/build/DerivedData}" \
    CODE_SIGNING_ALLOWED=NO CODE_SIGNING_REQUIRED=NO DA_ICLOUD=NO build
  echo "da-apple: built $scheme"
}

# The app has its own build folder. The other builds then get the release core back.
playtest() {
  local core="$root/tools/apple/build-core.sh"
  export TARGETS=aarch64-apple-darwin
  [ "$(uname -m)" = arm64 ] || TARGETS=x86_64-apple-darwin
  trap 'PROFILE=release "$root/tools/apple/build-core.sh"' EXIT
  PROFILE=playtest "$core"
  build DesktopStories-macOS "platform=macOS,arch=$(uname -m)" "$apple/build/playtest"
  ls -d "$apple"/build/playtest/Build/Products/Debug/*.app/Contents/MacOS/*
}

# The universal app is for the Mac App Store. The apps of one architecture are for the
# tools that choose the download by the Mac (for example Homebrew). `ditto --arch` keeps the signature of each architecture valid.
release_macos() {
  local out="$apple/build/release" archive="$apple/build/release/macOS.xcarchive"
  rm -rf "$out"
  mkdir -p "$out"
  xcode /usr/bin/xcodebuild -quiet -project "$apple/DesktopStories.xcodeproj" -scheme DesktopStories-macOS \
    -configuration Release -destination "generic/platform=macOS" \
    -derivedDataPath "$apple/build/DerivedData" -archivePath "$archive" archive
  local app name
  app="$(echo "$archive"/Products/Applications/*.app)"
  name="$(basename "$app")"
  mkdir "$out/universal"
  /usr/bin/ditto "$app" "$out/universal/$name"
  for arch in arm64 x86_64; do
    mkdir "$out/$arch"
    /usr/bin/ditto --arch "$arch" "$app" "$out/$arch/$name"
  done
  for variant in universal arm64 x86_64; do
    /usr/bin/codesign --verify --strict --deep "$out/$variant/$name"
    /usr/bin/ditto -c -k --keepParent "$out/$variant/$name" "$out/Desktop-Stories-macos-$variant.zip"
  done
  echo "da-apple: wrote the macOS apps and their zip files to apple/build/release"
}

case "${1:-}" in
  core) "$root/tools/apple/build-core.sh" ;;
  project) project ;;
  build)
    [ -d "$apple/build/DaFFI.xcframework" ] || "$root/tools/apple/build-core.sh"
    [ -d "$apple/DesktopStories.xcodeproj" ] || project
    case "${2:-all}" in
      ios) build DesktopStories-iOS "generic/platform=iOS Simulator" ;;
      tvos) build DesktopStories-tvOS "generic/platform=tvOS Simulator" ;;
      macos) build DesktopStories-macOS "generic/platform=macOS" ;;
      all)
        build DesktopStories-iOS "generic/platform=iOS Simulator"
        build DesktopStories-tvOS "generic/platform=tvOS Simulator"
        build DesktopStories-macOS "generic/platform=macOS"
        ;;
      *) echo "da-apple: unknown platform ${2}" >&2; exit 2 ;;
    esac
    ;;
  release)
    PROFILE=release "$root/tools/apple/build-core.sh"
    project
    release_macos
    ;;
  playtest)
    project
    playtest
    ;;
  open)
    [ -d "$apple/DesktopStories.xcodeproj" ] || project
    open "$apple/DesktopStories.xcodeproj"
    ;;
  *)
    sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'
    exit 2
    ;;
esac
