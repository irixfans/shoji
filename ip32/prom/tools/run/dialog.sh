#!/bin/bash
# Needs M5_RUN (unpack/, stock-d.bin, stock-g.bin and the cap-stock-* captures) and a QEMU: QEMU_O2 (or QEMU) names the bench's qemu-system-mips64,
# QSRC (or M5_QEMU) a QEMU tree whose build-fast/ holds one. No run tool.
# usage: dialog.sh IMAGE OUTDIR [--cpu NAME] [-- STEP...]  boots the O2 image on QEMU, drives the serial console
# with steps "send:TEXT" / "sendcr:TEXT" / "expect:TEXT" (ordered), saves the console log to OUTDIR/mace-a.log
# (CLEAR_INPUT=1 leaves the password bypass jumper off; the default 0 reads it as on; QEMU_ARGS adds QEMU arguments)
set -u
: "${M5_RUN:?directory holding unpack/ and the stock captures}"
img=$1; out=$2; shift 2
cpu=()
[ "${1:-}" = "--cpu" ] && { cpu=(--cpu "$2"); shift 2; }
[ "${1:-}" = "--" ] && shift
if [ -n "${QSRC:-}" ]; then qemu=$QSRC/build-fast/qemu-system-mips64
elif [ -n "${QEMU_O2:-${QEMU:-}}" ]; then qemu=${QEMU_O2:-$QEMU}
else qemu=${M5_QEMU:?QEMU_O2, QEMU or a QEMU tree in QSRC}/build-fast/qemu-system-mips64; fi
[ -x "$qemu" ] || { echo "dialog.sh: no QEMU at $qemu" >&2; exit 1; }
extra=()
for a in ${QEMU_ARGS:-}; do extra+=(--qemu-arg "$a"); done
[ "${CLEAR_INPUT:-0}" = 1 ] && extra+=(--clear-input)
mkdir -p "$out"
python3 -I "$(dirname "$0")/o2dialog.py" --qemu "$qemu" --timeout "${TIMEOUT:-300}" "${cpu[@]}" "${extra[@]}" "$img" "$out" -- "$@" > "$out/dialog.out" 2>&1
rc=$?
echo "console rc $rc"
ls "$out"
exit $rc
