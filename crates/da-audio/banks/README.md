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
