#!/usr/bin/env bash
# Builds the Windows program (crate da-viewer) and puts it, with the SDL3 library and the
# license notices, in target/windows/package, and in a zip file next to it. Run it from the
# project root in the Windows shell:
#
#   nix develop .#windows --command tools/windows/build.sh
#
# PROFILE=debug builds the program with the debug mode of the game and a console window.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
target="${CARGO_BUILD_TARGET:?run this script in the Windows shell}"
profile="${PROFILE:-release}"
arguments=(--quiet --manifest-path "$root/Cargo.toml" --package da-viewer --target-dir "$root/target/windows")
if [ "$profile" = release ]; then
  arguments+=(--release)
fi
cargo build "${arguments[@]}"

name="Aventuras de Despacho"
package="$root/target/windows/package/$profile"
rm -rf "$package"
mkdir -p "$package/$name"
tools="${CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER%cc}"
"${tools}strip" -o "$package/$name/$name.exe" "$root/target/windows/$target/$profile/da-viewer.exe"
install -m 644 "${SDL3_DLL_DIR:?}/SDL3.dll" "$package/$name/SDL3.dll"
install -m 644 "$root/LICENSE" "$package/$name/LICENSE.txt"
install -m 644 "$root/COPYING" "$package/$name/COPYING.txt"
(cd "$package" && zip --quiet --recurse-paths "DeskAdv-windows-x86_64.zip" "$name")
echo "wrote $package"
ls -l "$package" "$package/$name"
