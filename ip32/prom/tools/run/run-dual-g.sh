#!/bin/bash
# Needs WORK (scratch), PROM_UNPACK (promkit's unpack of PROM 4.18), M5_ORIGAMI (an Launcher checkout) and M5_QEMU (a QEMU O2 build tree).
# usage: run-dual-g.sh SHOJI_DIR menu               the dual-order ship image, console=g, AutoLoad=No: each CPU order to the idle menu, a screendump of each
#        run-dual-g.sh SHOJI_DIR startup SECOND...  AutoLoad=Yes: each order, a screendump at each virtual second of the start-up wait
# Writes $WORK/dual-g/MODE/shot-{be,le}[-SECOND].{ppm,png} and hashes.txt (the image and firmware that made them); test them with `render.py --check`.
# The image is `PROM_DUAL=1 tools/bootcheck/boot o2-prom-desktop`'s (o2prom_image) with console=g, which `boot` never uses, so it never shows the badge.
# MONITOR is the PROM's monitor variable: h (default, 1280 x 1024, the size of stock's menu and the mockups) or l (1024 x 768, what `boot` seeds).
# The little-endian run is QEMU's big-endian=off. The clock is --icount 3, 8 ns an instruction: SECOND is instruction count SECOND * 125000000, and
# the menu mode stops at MENU_IC (default 2000000000), which draws the menu (measured: not drawn at 1.2 billion).
set -eu
repo=$(cd "$1" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
mode=$2
shift 2
: "${WORK:?}" "${PROM_UNPACK:?}" "${M5_ORIGAMI:?an Launcher checkout}" "${M5_QEMU:?a QEMU build tree}"
case $mode in
  menu) PROM_AUTOLOAD=No stops=${MENU_IC:-2000000000} ;;
  startup) [ $# -gt 0 ] || { echo "run-dual-g.sh: startup needs one or more virtual seconds" >&2; exit 2; }
    PROM_AUTOLOAD=Yes stops=$(for s in "$@"; do awk -v s="$s" 'BEGIN { printf "%d ", s * 125000000 }'; done) ;;
  *) echo "run-dual-g.sh: the mode is menu or startup" >&2; exit 2 ;;
esac
out=$WORK/dual-g/$mode
mkdir -p "$out" "$WORK/dual-g/ctr/home"
export TOOLCHAIN_IMAGE=${TOOLCHAIN_IMAGE:-localhost/shoji-kits}
export CTR_MOUNTS="-v $out:/o"
ctr() { env -u TMPDIR "$repo/tools/toolchain/ctr" "$WORK/dual-g/ctr" "$@"; }
. "$repo/tools/bootcheck/o2prom-image.sh"
PROM_DUAL=1 PROM_CONSOLE=g PROM_AUTOLOAD=$PROM_AUTOLOAD PROM_MONITOR=${MONITOR:-h} o2prom_image
{ sha256sum "$out/prom.bin" "$out/prom/firmware/firmware.bin" "$out/prom/firmware-be/firmware.bin"; echo "shoji $(git -C "$repo" rev-parse HEAD)"; } >"$out/hashes.txt"
cat "$out/hashes.txt"
for ic in $stops; do
  secs=${1:-}; [ $# -eq 0 ] || shift
  suffix=""; [ $mode = menu ] || suffix=-$secs
  for cpu in be le; do
    le=""; [ $cpu = be ] || le="--set big-endian=off"
    rm -rf "$out/cap-$cpu$suffix"
    # scenario.py polls the trace every 5 s and the VM runs on; the stop keeps the screen of the instruction count asked for
    [ $mode = menu ] || { python3 "$here/stop_at_end.py" "$out/cap-$cpu$suffix/" & watcher=$!; }
    python3 "$repo/tools/compare/scenario.py" --origami "$M5_ORIGAMI" --qemu "$M5_QEMU" --firmware "$out/prom.bin" --out "$out/cap-$cpu$suffix" \
      --stop-ic "$ic" --limit "${LIMIT:-4000000}" --screendump "shot-$cpu$suffix.ppm" $le 2>&1 | tail -2
    [ $mode = menu ] || wait $watcher
    cp "$out/cap-$cpu$suffix/shot-$cpu$suffix.ppm" "$out/shot-$cpu$suffix.ppm"
    "$repo/tools/bootcheck/bootcheck" png "$out/shot-$cpu$suffix.ppm" "$out/shot-$cpu$suffix.png"
    rm -f "$out/cap-$cpu$suffix/trace.jsonl"
  done
done
