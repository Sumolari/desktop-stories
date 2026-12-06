#!/bin/sh
# da-qemu hmp COMMAND...   run a QEMU monitor command
# da-qemu shot NAME        save the screen as qemu/shots/NAME.png
# da-qemu type TEXT        type TEXT (letters, digits, space and US keyboard marks)
# da-qemu key KEY...       press keys (QEMU names: ret, esc, f3, alt-f4, ...)
# da-qemu move X Y         put the mouse pointer at screen pixel (X, Y)
# da-qemu click X Y [B]    click mouse button B (1 left, 2 right; default 1) at (X, Y)
# The mouse moves are exact only with MouseSpeed=0 in WIN.INI (no acceleration).
# The machine files are in QEMU_DIR (default: qemu/ in the project); see run.sh.
dir=${QEMU_DIR:-$(cd "$(dirname "$0")/../.." && pwd)/qemu}

qmp() {
  printf '{"execute":"qmp_capabilities"}\n%s\n' "$1" |
    socat -t 2 - "UNIX-CONNECT:$dir/qmp.sock" | sed -n '3,$p' |
    grep -v '"return": ""' | grep -v '"return": {}' || true
}

json() {
  printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g'
}

hmp() {
  qmp "{\"execute\":\"human-monitor-command\",\"arguments\":{\"command-line\":\"$(json "$*")\"}}"
}

# Moves of at most 100 units, so that one step stays small.
move_by() {
  dx=$1
  dy=$2
  while [ "$dx" -ne 0 ] || [ "$dy" -ne 0 ]; do
    sx=$dx; [ "$sx" -gt 100 ] && sx=100; [ "$sx" -lt -100 ] && sx=-100
    sy=$dy; [ "$sy" -gt 100 ] && sy=100; [ "$sy" -lt -100 ] && sy=-100
    hmp "mouse_move $sx $sy"
    dx=$((dx - sx))
    dy=$((dy - sy))
  done
}

move_to() {
  move_by -2000 -2000
  move_by "$1" "$2"
}

case "$1" in
  hmp) shift; hmp "$@" ;;
  shot) qmp "{\"execute\":\"screendump\",\"arguments\":{\"filename\":\"$(json "$dir/shots/$2.png")\",\"format\":\"png\"}}" ;;
  key) shift; for k in "$@"; do hmp "sendkey $k"; sleep 0.1; done ;;
  move) move_to "$2" "$3" ;;
  click)
    move_to "$2" "$3"
    case "${4:-1}" in 1) b=1 ;; 2) b=2 ;; *) echo "da-qemu: button 1 or 2" >&2; exit 1 ;; esac
    hmp "mouse_button $b"
    sleep 0.1
    hmp "mouse_button 0" ;;
  type)
    { printf '%s' "$2" | fold -w1; echo; } | while IFS= read -r c; do
      case "$c" in
        [a-z0-9]) k=$c ;;
        [A-Z]) k="shift-$(printf '%s' "$c" | tr A-Z a-z)" ;;
        '') continue ;;
        ' ') k=spc ;;
        .) k=dot ;; ,) k=comma ;; -) k=minus ;; =) k=equal ;; /) k=slash ;;
        \\) k=backslash ;; :) k=shift-semicolon ;; \;) k=semicolon ;;
        _) k=shift-minus ;; '*') k=shift-8 ;; '"') k=shift-apostrophe ;;
        @) k=shift-2 ;; '$') k=shift-4 ;; '>') k=shift-dot ;; '<') k=shift-comma ;; '!') k=shift-1 ;;
        %) k=shift-5 ;; '(') k=shift-9 ;; ')') k=shift-0 ;; '+') k=shift-equal ;; '?') k=shift-slash ;;
        '|') k=shift-backslash ;; '#') k=shift-3 ;; '&') k=shift-7 ;; "'") k=apostrophe ;;
        '[') k=bracket_left ;; ']') k=bracket_right ;;
        *) echo "da-qemu: no key for '$c'" >&2; exit 1 ;;
      esac
      hmp "sendkey $k"
      sleep 0.1
    done ;;
  *) sed -n '2,9p' "$0"; exit 1 ;;
esac
