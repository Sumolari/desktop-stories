# The original game in QEMU

These scripts run the original game in Windows for Workgroups 3.11 in QEMU, with no
window. They send keys and mouse clicks, and they save screen captures. Use them to
compare the engine with the original.

The repository does not contain MS-DOS, Windows or the game. The machine files are in
the folder `qemu/` of the project, which git ignores.

## Commands

Enter the development shell (`nix develop`) first. Then:

| Command | What it does |
| --- | --- |
| `da-qemu start` | Starts the machine (run it in the background). |
| `da-qemu shot NAME` | Saves the screen as `qemu/shots/NAME.png`. |
| `da-qemu type TEXT` | Types the text on a US keyboard. |
| `da-qemu key KEY...` | Presses keys with their QEMU names (`ret`, `esc`, `alt-f4`, `ctrl-n`). |
| `da-qemu move X Y` | Puts the mouse pointer at the screen pixel (X, Y). |
| `da-qemu click X Y [B]` | Clicks the mouse button B (1 left, 2 right) at (X, Y). |
| `da-qemu hmp COMMAND` | Runs a QEMU monitor command, for example `loadvm game-start`. |

`da-qemu start` uses these variables:

- `CLOCK`: the time of the clock at the start (default `1996-06-01T12:00:00`). The
  clock then runs with the machine.
- `SHARE=1`: adds drive D:, the folder `qemu/share`. QEMU snapshots do not work with
  this drive.
- `QEMU_DIR`: the folder with the machine files (default `qemu/`).

To hold a key, give the time in milliseconds: `da-qemu hmp "sendkey right 600"`.

## Before you stop the machine

`SMARTDRV.EXE` keeps disk writes in memory. Close Windows, or type `smartdrv /c` at the
DOS prompt, before `da-qemu hmp quit`.

## Set up the machine

You need `iso/MS-Dos 6.22.iso`, `iso/Windows 3.11.iso` (Windows for Workgroups 3.11),
the game files in `binary/`, and the vbesvga.drv release
(<https://github.com/PluMGMK/vbesvga.drv>, v1.0-beta4).

1. Make the disk: `qemu-img create -f qcow2 qemu/dos.qcow2 500M`.
2. Start QEMU from the MS-DOS image, with `-drive "file=iso/MS-Dos 6.22.iso,media=cdrom"`
   and `-boot d`. MS-DOS Setup makes a partition, but then it does not find "Setup
   Disk #1". Leave Setup with F3, then:
   1. Use `FDISK` to set the partition active, and restart from the image.
   2. Type `FORMAT C: /S`.
   3. Copy the programs: `MD C:\DOS`, `COPY E:\*.EXE C:\DOS`, `COPY E:\*.COM C:\DOS`.
   4. Type `EXPAND E:\HIMEM.SY_ C:\DOS\HIMEM.SYS`.
   5. Write `C:\CONFIG.SYS` (`DEVICE=C:\DOS\HIMEM.SYS`, `FILES=40`, `BUFFERS=30`) and
      `C:\AUTOEXEC.BAT` (`PATH C:\DOS`).
3. Fill `qemu/share`: the files of the Windows image in `WFW`, the files of `binary/` in
   `GAME`, the vbesvga.drv release in `VBE`, and `tools/qemu/wfw.shh` as `WFW.SHH`.
   Then start with `SHARE=1`.
4. Install Windows: `D:`, `CD \WFW`, `SETUP /H:D:\WFW.SHH`. The batch setup installs
   Windows with no network and the VGA driver.
5. Install vbesvga.drv: `D:\VBE\SETUP.EXE`. Select the video mode `800x600x8` and set
   Garish System Palette to on.
6. Restart the machine. Then type `WIN D:\GAME\SETUP.EXE` and accept `C:\INDYDESK`.
7. Edit `C:\WINDOWS\WIN.INI`: add `MouseSpeed=0` in `[windows]`. Without this line,
   Windows makes the large mouse moves longer, and `move` and `click` are not exact.
8. Edit `C:\WINDOWS\SYSTEM.INI`: add `dacdepth=6` in `[VBESVGA.DRV]`. With an 8-bit
   DAC, the colors are wrong after a snapshot load.
9. Stop the machine and start it again without `SHARE=1`. Type
   `WIN C:\INDYDESK\DESKADV.EXE`, wait for the start zone, and save a snapshot:
   `da-qemu hmp "savevm game-start"`.

## Windows 95

A second machine runs the game in Windows 95. On Windows 95, the game does not use
the same sounds as on Windows 3.x. Its files are in `qemu/win95`. Give
`QEMU_DIR="$PWD/qemu/win95"` to all the `da-qemu` commands, and start the machine with
these options:

```sh
QEMU_DIR="$PWD/qemu/win95" da-qemu start -icount shift=3 -vga cirrus \
  -audiodev none,id=snd -device sb16,audiodev=snd -device adlib,audiodev=snd
```

Use the same options when you load the snapshot `game-start`. Without
`-icount shift=3`, Windows 95 stops at the start with "While initializing device IOS:
Windows protection error": the CPU is too fast for Windows 95.

### Set up the Windows 95 machine

You need `iso/Windows 95 OSR2.iso` and the game files in `binary/`.

1. Make the disk: `qemu-img create -f qcow2 qemu/win95/dos.qcow2 1G`.
2. Start QEMU from the image, with
   `-drive "file=$PWD/iso/Windows 95 OSR2.iso,media=cdrom,if=ide,index=2"` and `-boot d`.
   Setup starts from the image. Let Setup make the partition (no large disk support),
   and do a Typical install. At "Analyzing Your Computer", set the network and sound
   boxes to off. Do not make a startup disk.
3. When Setup restarts the machine, stop QEMU. Start it again with `-icount shift=3`
   and the image, but without `-boot d`. Close the time zone box and cancel the
   printer wizard.
4. Copy the files of `binary/` to `qemu/win95/share/GAME`. Start with `SHARE=1`, the
   image and the options of the Windows 95 machine (above). The image is drive E:.
5. In Display Properties, change the adapter to "Cirrus Logic 5446 PCI" (show all
   devices). Windows asks for the files: type `E:\WIN95`. Set 256 colors and
   800 by 600 pixels, and restart.
6. Use Add New Hardware to find the Sound Blaster 16. Give `E:\WIN95` for the files.
7. Type `D:\GAME\SETUP.EXE` in Start > Run and accept `C:\INDYDESK`.
8. Add the value `"MouseSpeed"="0"` to `HKEY_CURRENT_USER\Control Panel\Mouse` with
   `regedit`. Without this value, Windows makes the large mouse moves longer.
   QEMU reads `qemu/win95/share` only at the start, so make the `.reg` file on drive C:.
9. Close Windows. Start the machine again without `SHARE=1` and without the image.
   Move the mouse one time: the first move after the start is not exact. Type
   `C:\INDYDESK\DESKADV.EXE` in Start > Run, wait for the start zone, and save a
   snapshot: `da-qemu hmp "savevm game-start"`.

## Windows 3.11 with sound

The machine of `qemu/` has no sound driver, so WaveMix does not start and the game
writes `PlaySound=0`. A copy of it in `qemu/win31-sound` has a Sound Blaster. Give
`QEMU_DIR="$PWD/qemu/win31-sound"` to all the `da-qemu` commands, and start the machine
with these options:

```sh
QEMU_DIR="$PWD/qemu/win31-sound" da-qemu start \
  -audiodev wav,id=snd,path=FILE.wav -device sb16,audiodev=snd -device adlib,audiodev=snd
```

Add `-loadvm game-start` to start from the snapshot. To record a part only, use
`-audiodev none,id=snd` and `da-qemu hmp "wavcapture FILE.wav snd"`, then
`da-qemu hmp "stopcapture 0"`. The music plays through the Ad Lib (OPL2), and the
waves through the Sound Blaster.

### Set up the Windows 3.11 sound machine

1. Copy the disk: `qemu/dos.qcow2` to `qemu/win31-sound/dos.qcow2`. Copy the folders
   `WFW` and `GAME` of `qemu/share` to `qemu/win31-sound/share`. Delete the snapshot
   of the copy: `qemu-img snapshot -d game-start qemu/win31-sound/dos.qcow2`. That
   snapshot has no Sound Blaster, so it does not load with the options above.
2. Start the copy with `SHARE=1` and the options above. Type `WIN`.
3. In Control Panel > Drivers > Add, select "Creative Labs Sound Blaster 1.5". Give
   `D:\WFW` for the files. Set port 220 and interrupt 5 (the QEMU defaults), and
   restart Windows.
4. Start the game. If it shows the music message, turn on "Sonido Activado" and
   "Música Activada" in the menu Opciones, and quit with Archivo > Salir. Start the
   game again. At the first music, Windows shows "This file may not play correctly
   with the default MIDI setup": select "Don't display this warning in future".
5. Quit the game with Archivo > Salir, so that it writes `MIDILoad=1`. Close Windows,
   type `smartdrv /c`, and stop the machine.
6. Start the machine without `SHARE=1`. Type `WIN C:\INDYDESK\DESKADV.EXE`, wait for
   the start zone, and save a snapshot: `da-qemu hmp "savevm game-start"`.

## Worlds

The original takes the seed of a new world from the clock, to the millisecond. A world
repeats only when the same keys come at the same times after a snapshot load. After
each new world, the game writes the seed to `C:\WINDOWS\DESKADV.INI`: it is the first
number of the `Hawaii0` value. Give that seed to the engine to compare one world.

To start the original at a given place, write a world file with the engine
(`da_engine::world_file::save`), for example after `World::enter` into the zone. Put
the file in `share`, start with `SHARE=1`, and open it in the game with Archivo >
Abrir Mundo (Ctrl+A) and the name `d:\FILE.WLD`. The original reads the files of the
engine.
