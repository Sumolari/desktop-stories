#!/usr/bin/env bash
# The Apple app (apple/README.md). Subcommands:
#   core               build the Rust core and the Swift bindings (build-core.sh)
#   project            make apple/DeskAdv.xcodeproj from apple/project.yml (XcodeGen)
#   build [PLATFORM]   build the app without signing; PLATFORM is ios, tvos, macos or all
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
  xcode /usr/bin/xcodebuild -quiet -project "$apple/DeskAdv.xcodeproj" -scheme "$scheme" \
    -configuration Debug -destination "$destination" \
    -derivedDataPath "$apple/build/DerivedData" \
    CODE_SIGNING_ALLOWED=NO CODE_SIGNING_REQUIRED=NO build
  echo "da-apple: built $scheme"
}

case "${1:-}" in
  core) "$root/tools/apple/build-core.sh" ;;
  project) project ;;
  build)
    [ -d "$apple/build/DaFFI.xcframework" ] || "$root/tools/apple/build-core.sh"
    [ -d "$apple/DeskAdv.xcodeproj" ] || project
    case "${2:-all}" in
      ios) build DeskAdv-iOS "generic/platform=iOS Simulator" ;;
      tvos) build DeskAdv-tvOS "generic/platform=tvOS Simulator" ;;
      macos) build DeskAdv-macOS "generic/platform=macOS" ;;
      all)
        build DeskAdv-iOS "generic/platform=iOS Simulator"
        build DeskAdv-tvOS "generic/platform=tvOS Simulator"
        build DeskAdv-macOS "generic/platform=macOS"
        ;;
      *) echo "da-apple: unknown platform ${2}" >&2; exit 2 ;;
    esac
    ;;
  open)
    [ -d "$apple/DeskAdv.xcodeproj" ] || project
    open "$apple/DeskAdv.xcodeproj"
    ;;
  *)
    sed -n '2,7p' "$0" | sed 's/^# \{0,1\}//'
    exit 2
    ;;
esac
