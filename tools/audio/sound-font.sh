#!/usr/bin/env bash
# Makes the bundled SoundFont, crates/da-audio/banks/fluidr3mono-gm-22050-game.sf2pack, from the
# FluidR3Mono GM source of Debian. crates/da-audio/banks/README.md tells what the steps do.
# The result is always the same file, so git shows a change only when the steps change:
#
#   nix develop --command tools/audio/sound-font.sh
#
# With the MIDI files of the original game as arguments, it also checks that $programs and
# $drum_keys are what they play, and that they sound the same as with the whole SoundFont.
set -euo pipefail

url=https://deb.debian.org/debian/pool/main/f/fluidr3mono-gm-soundfont/fluidr3mono-gm-soundfont_2.315.orig.tar.xz
# The SHA-256 of the archive in the Debian file fluidr3mono-gm-soundfont_2.315-7.dsc.
sha256=de9cb6cb158803c7ba41c0bf8d1da16ef03ec9bccbf205d2ccc0ec4bc9a10655
# The General MIDI programs (from 0) and the drum keys that the music of the game plays.
programs=8,43,46,47,48,52,56,57,60,73,89
drum_keys=40,49

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
bank="$root/crates/da-audio/banks/fluidr3mono-gm-22050-game.sf2pack"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

echo "sound-font.sh: getting $url"
curl --proto '=https' --fail --location --silent --show-error --output "$work/source.tar.xz" "$url"
echo "$sha256  $work/source.tar.xz" | sha256sum --check --quiet
tar -xf "$work/source.tar.xz" -C "$work"
source="$(find "$work" -name 'FluidR3Mono_GM2-315.SF2')"

# --no-default-features: the build must not need the file that this script makes.
cargo run --release --manifest-path "$root/Cargo.toml" --package da-audio --no-default-features \
  --example game_soundfont -- \
  --source "$source" --output "$bank" --programs "$programs" --drum-keys "$drum_keys" "$@"
