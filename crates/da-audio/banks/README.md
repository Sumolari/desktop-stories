# Instrument banks

`freedoom-genmidi.op2` is the `GENMIDI` lump of the Freedoom project, version 0.13.0. It
comes from `freedm.wad` in `freedm-0.13.0.zip` of the release
<https://github.com/freedoom/freedoom/releases/tag/v0.13.0>. The SHA-256 of the zip file
matches the checksum file of the release. The SHA-256 of the lump is
`0bea035cca1ef715c8bbbc00a7eb207084f0f8c47f8900dc053e9b1923a7d770`.

The lump has the DMX format: the text `#OPL_II#`, 175 instruments of 36 bytes (128 General
MIDI programs, then the drum keys 35 to 81), and 175 names of 32 bytes.

The Freedoom license (BSD 3-Clause) is in `FREEDOOM-COPYING.txt`. A program that contains
the bank must show that license.

## SoundFont

`fluidr3mono-gm-22050.sf2` is the SoundFont of the modern synthesizer
(`da_audio::soundfont`). It comes from FluidR3Mono GM version 2.315 (the mono version of
Fluid R3 GM by Michael Cowgill), file `FluidR3Mono_GM2-315.SF2` in the Debian source
`fluidr3mono-gm-soundfont_2.315.orig.tar.xz`
(<http://deb.debian.org/debian/pool/main/f/fluidr3mono-gm-soundfont/>). The SHA-256 of
that archive matches the Debian file `fluidr3mono-gm-soundfont_2.315-7.dsc`:
`de9cb6cb158803c7ba41c0bf8d1da16ef03ec9bccbf205d2ccc0ec4bc9a10655`.

The original SoundFont has 124 MB of samples, which is too large for the repository. The
example `shrink_soundfont` resamples each sample above 22050 Hz (the audio rate of the
game) to 22050 Hz, with a windowed-sinc low-pass filter, and drops nothing else:

```sh
cargo run --release -p da-audio --example shrink_soundfont -- \
  FluidR3Mono_GM2-315.SF2 crates/da-audio/banks/fluidr3mono-gm-22050.sf2
```

The loop of a looped sample keeps a whole number of samples, so the new rate of that
sample is near 22050 Hz but not always 22050 Hz. A render of the theme at 22050 Hz with
the result and with the original SoundFont has a correlation of 0.9992.

SHA-256 of the original SoundFont:
`c870bc97cb06a4f5568f9c0fd1c31888193b92e3626cc1d904fa50199b8ca226`. SHA-256 of the result: `8e3d4feeefb55cbb1b16d8fdb41047389fa5b20d9b84d4a52fc2234dae2e8993`.

The license (MIT) and the copyright notices are in `FLUIDR3MONO-LICENSE.md` (changed from
Windows-1252 to UTF-8 text). Programs that contain the SoundFont must show them; the
front ends show them with the other notices (`da_frontend::notices`).
