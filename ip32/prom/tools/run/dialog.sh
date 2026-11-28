#!/bin/bash
# Needs M5_RUN (unpack/, stock-d.bin, stock-g.bin and the cap-stock-* captures), M5_BUILD (the tools/build -w directory), M5_ORIGAMI, M5_QEMU[_R5K].
# usage: dialog.sh IMAGE OUTDIR [CPU] [-- STEP...]  boots the O2 image on QEMU, drives the serial console
# with steps "send:TEXT" / "expect:TEXT" (ordered), saves the console log to OUTDIR/console.log
# (CLEAR_INPUT=1 leaves the password bypass jumper off; the default 0 reads it as on)
set -u
S=${M5_RUN:?directory holding unpack/ and the stock captures}
img=$1; out=$2; shift 2
cpu=
[ "${1:-}" = "--cpu" ] && { cpu=$2; shift 2; }
QSRC=${QSRC:-${M5_QEMU:?a QEMU build tree}}
mkdir -p "$out/assets-root/assets/firmware"
cp "$img" "$out/assets-root/assets/firmware/image.bin"
O=${M5_ORIGAMI:?an Launcher checkout}/tools/launcher
extra=()
[ -n "$cpu" ] && extra=(--cpu "$cpu")
res=$($O run prom --machine o2 --src "$QSRC" --no-build --assets-root "$out/assets-root" --firmware assets/firmware/image.bin \
  --emu-id 42 --icount 3 --rtc "vm,base=2026-01-01T00:00:00" --background \
  --set password-clear-input=${CLEAR_INPUT:-0} --set rom-at29c040a-protection=disabled --set rom-at29c040a-lower-lock=unlocked --set rom-at29c040a-upper-lock=unlocked "${extra[@]}" ${OARGS:-} 2>&1)
run=$(echo "$res" | grep -E '^prom-[0-9]+T[0-9]+-[0-9a-f]+$' | head -1)
[ -n "$run" ] || { echo "$res"; exit 1; }
echo "run $run"
args=()
for st in "$@"; do
  case $st in
    send:*) t=${st#send:}; args+=(--send-hex "$(printf '%s' "$t" | od -v -An -tx1 | tr -d ' \n')") ;;
    sendcr:*) t=${st#sendcr:}; args+=(--send-hex "$(printf '%s\r' "$t" | od -v -An -tx1 | tr -d ' \n')") ;;
    expect:*) t=${st#expect:}; args+=(--expect-hex "$(printf '%s' "$t" | od -v -An -tx1 | tr -d ' \n')") ;;
  esac
done
$O console "$run" mace-a "${args[@]}" --timeout ${TIMEOUT:-300} > "$out/dialog.out" 2>&1
echo "console rc $?"
sleep 2
rd=${LAUNCHER_RUNS:-/path/to/origami/runs}/$run
cp $rd/console/*.log "$out/" 2>/dev/null
$O qmp "$run" quit >/dev/null 2>&1
sleep 3
ls "$out"
