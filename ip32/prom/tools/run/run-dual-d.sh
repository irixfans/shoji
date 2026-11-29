#!/bin/bash
# Needs WORK (scratch), M5_RUN (unpack/ and the cap-stock-{d,g} captures), M5_ORIGAMI (an Launcher checkout) and M5_QEMU (a QEMU O2 build tree).
# usage: run-dual-d.sh SHOJI_DIR [d]   dual proof image (no art), console=d AutoLoad=No: capture the big-endian half to `Option? `, diff vs stock
#        run-dual-d.sh SHOJI_DIR g     console=g: capture to instruction 2000000000, diff vs stock to the idle menu, cmp the screendumps
# The image is run-dual-g.sh's with PROM_VARIANT=proof, so the stock comparison has no boot art. PROM_UNPACK defaults to $M5_RUN/unpack.
# Both modes add divergences-dual.txt (the unpack step) to the list run-d.sh and run-g.sh use. LIMIT is the record cap, MONITOR as in run-dual-g.sh.
set -eu
repo=$(cd "$1" && pwd)
mode=${2:-d}
: "${WORK:?}" "${M5_RUN:?}" "${M5_ORIGAMI:?an Launcher checkout}" "${M5_QEMU:?a QEMU build tree}"
PROM_UNPACK=${PROM_UNPACK:-$M5_RUN/unpack}
export PROM_UNPACK
case $mode in
  d) cons=d stock=$M5_RUN/cap-stock-d ;;
  g) cons=g stock=$M5_RUN/cap-stock-g ;;
  *) echo "run-dual-d.sh: the mode is d or g" >&2; exit 2 ;;
esac
out=$WORK/dual-proof/$mode
mkdir -p "$out" "$WORK/dual-proof/ctr/home"
export TOOLCHAIN_IMAGE=${TOOLCHAIN_IMAGE:-localhost/shoji-kits}
export CTR_MOUNTS="-v $out:/o"
ctr() { env -u TMPDIR "$repo/tools/toolchain/ctr" "$WORK/dual-proof/ctr" "$@"; }
. "$repo/tools/bootcheck/o2prom-image.sh"
PROM_DUAL=1 PROM_VARIANT=proof PROM_CONSOLE=$cons PROM_AUTOLOAD=No PROM_MONITOR=${MONITOR:-h} o2prom_image
{ sha256sum "$out/prom.bin" "$out/prom/firmware/firmware.bin" "$out/prom/firmware-be/firmware.bin"; echo "shoji $(git -C "$repo" rev-parse HEAD)"; } >"$out/hashes.txt"
cat "$out/hashes.txt"
cap=$out/cap
rm -rf "$cap"
if [ "$mode" = d ]; then
  python3 "$repo/tools/compare/scenario.py" --origami "$M5_ORIGAMI" --qemu "$M5_QEMU" --firmware "$out/prom.bin" --out "$cap" \
    --ram --tb --stop-text 'Option? ' --limit "${LIMIT:-40000000}" 2>&1 | tail -2
else
  python3 "$repo/tools/compare/scenario.py" --origami "$M5_ORIGAMI" --qemu "$M5_QEMU" --firmware "$out/prom.bin" --out "$cap" \
    --tb --stop-ic "${STOP_IC:-2000000000}" --limit "${LIMIT:-4000000}" --screendump shot.ppm 2>&1 | tail -2
fi
status=0
if [ "$mode" = d ]; then
  python3 "$repo/tools/compare/promtrace.py" diff "$stock/trace.jsonl" "$cap/trace.jsonl" --ram --whole-run \
    --allow "$repo/ip32/prom/divergences.txt" --allow "$repo/ip32/prom/divergences-dual.txt" >"$out/diff.txt" 2>&1 || status=$?
else
  python3 "$repo/tools/compare/promtrace.py" diff "$stock/trace.jsonl" "$cap/trace.jsonl" --until-idle \
    --allow "$repo/ip32/prom/divergences-g.txt" --allow "$repo/ip32/prom/divergences-dual.txt" >"$out/diff.txt" 2>&1 || status=$?
fi
tail -12 "$out/diff.txt"
if [ "$mode" = g ]; then
  if cmp "$stock/shot.ppm" "$cap/shot.ppm"; then echo "screendump identical"; else status=1; fi
fi
exit $status
