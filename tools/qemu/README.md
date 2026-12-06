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

## Worlds

The original takes the seed of a new world from the clock, to the millisecond. A world
repeats only when the same keys come at the same times after a snapshot load. After
each new world, the game writes the seed to `C:\WINDOWS\DESKADV.INI`: it is the first
number of the `Hawaii0` value. Give that seed to the engine to compare one world.
