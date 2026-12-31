#!/usr/bin/env bash
# Builds the Linux program (crate da-viewer) and installs it for the user, with its entry for
# the menus and the taskbars and its icons. Run it from the project root in the development
# shell:
#
#   nix develop --command tools/linux/install.sh
#
# PREFIX is the folder to install into (default ~/.local). PROFILE=debug installs the program
# with the debug mode of the game. Other arguments go to `cargo build`.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
prefix="${PREFIX:-$HOME/.local}"
profile="${PROFILE:-release}"
id=is.llu.desktop-stories
program="$prefix/bin/desktop-stories"

arguments=(--manifest-path "$root/Cargo.toml" --package da-viewer --target-dir "$root/target" "$@")
if [ "$profile" = release ]; then
  arguments+=(--release)
fi
cargo build "${arguments[@]}"

install -D -m 755 "$root/target/$profile/da-viewer" "$program"
for picture in "$root"/crates/da-viewer/icon/*.png; do
  side="$(basename "$picture" .png)"
  install -D -m 644 "$picture" "$prefix/share/icons/hicolor/${side}x$side/apps/$id.png"
done
entry="$prefix/share/applications/$id.desktop"
install -D -m 644 "$root/crates/da-viewer/linux/$id.desktop" "$entry"
# The bin folder of the prefix can be out of the PATH of the desktop.
sed -i "s|^Exec=.*|Exec=\"$program\"|" "$entry"
echo "installed $program and $entry"
