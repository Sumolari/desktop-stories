#!/bin/sh
# da-qemu start [QEMU OPTION...]: start the DOS and Windows machine without a window.
# The other da-qemu commands (ctl.sh) control it. The machine files are in QEMU_DIR
# (default: qemu/ in the project).
# Drive C: is QEMU_DIR/dos.qcow2. With SHARE=1, drive D: is the folder QEMU_DIR/share
# (a writable FAT drive; put only copies there). QEMU snapshots do not work with it.
# The clock starts at CLOCK (default 1996-06-01T12:00:00) and runs with the machine.
dir=${QEMU_DIR:-$(cd "$(dirname "$0")/../.." && pwd)/qemu}
cd "$dir" || exit 1
rm -f qmp.sock
set -- -drive file=dos.qcow2,format=qcow2,if=ide,index=0 "$@"
if [ "${SHARE:-0}" = 1 ]; then
  set -- -drive file=fat:16:rw:share,format=raw,if=ide,index=1 "$@"
fi
exec qemu-system-i386 -M pc -cpu pentium -m 32 -vga std -display none -nic none \
  -rtc "base=${CLOCK:-1996-06-01T12:00:00},clock=vm" \
  -qmp unix:qmp.sock,server=on,wait=off -boot c "$@"
