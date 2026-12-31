#!/usr/bin/env bash
# Builds the Windows program (crate da-viewer), one file with SDL3 in it, and puts it, with
# the license notices, in target/windows/package, and in a zip file next to it. Run it from
# the project root in the Windows shell:
#
#   nix develop .#windows --profile target/windows-shell --command tools/windows/build.sh
#
# The profile keeps the Windows tools when Nix deletes the packages that nothing uses.
# PROFILE=debug builds the program with the debug mode of the game and a console window.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
target="${CARGO_BUILD_TARGET:?run this script in the Windows shell}"
profile="${PROFILE:-release}"

# The build script of sdl3-sys does not find its library in a path with spaces, so Cargo gets
# the target folder through a link without spaces.
link="${XDG_CACHE_HOME:-$HOME/.cache}/desktop-stories/windows-target"
mkdir -p "$root/target/windows" "$(dirname "$link")"
ln -sfn "$root/target/windows" "$link"

arguments=(--quiet --manifest-path "$root/Cargo.toml" --package da-viewer --target-dir "$link")
if [ "$profile" = release ]; then
  arguments+=(--release)
fi
cargo build "${arguments[@]}"

name="Desktop Stories"
package="$root/target/windows/package/$profile"
rm -rf "$package"
mkdir -p "$package/$name"
tools="${CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER%cc}"
"${tools}strip" -o "$package/$name/$name.exe" "$root/target/windows/$target/$profile/da-viewer.exe"
if "${tools}objdump" -p "$package/$name/$name.exe" | grep -i 'DLL Name: \(sdl\|lib\)' >&2; then
  echo "build.sh: the program needs a library that is not part of Windows" >&2
  exit 1
fi
install -m 644 "$root/LICENSE" "$package/$name/LICENSE.txt"
install -m 644 "$root/COPYING" "$package/$name/COPYING.txt"
(cd "$package" && zip --quiet --recurse-paths "Desktop-Stories-windows-x86_64.zip" "$name")
echo "wrote $package"
ls -l "$package" "$package/$name"
