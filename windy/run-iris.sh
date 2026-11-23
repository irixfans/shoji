#!/bin/sh
# usage: run-iris.sh HAL.DLL LOG [SECONDS]   Boots NT's loader and kernel on iris's Indy with HAL.DLL
# as \os\winnt40\hal.dll in the RAM disk, and saves the serial console in LOG. Environment:
#   IRIS        directory holding the iris and mkvh binaries (iris branch spike/indy-devarc)
#   DEVARC_OUT  devarc/build.sh ip22 output (stub.elf, layer-ip22.bin, prom-patch.txt)
#   RAMDISK     devarc/mkdisk.sh output directory (ramdisk.img)
# TMPDIR names a scratch directory. Run from a checkout with the toolchain image built; mcopy runs in it through tools/toolchain/ctr.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
hal=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
log=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
secs=${3:-120}
w=$(mktemp -d "${TMPDIR:?set TMPDIR to a scratch directory}/windy-run.XXXXXX")
trap 'rm -rf "$w"' EXIT
cp "$RAMDISK/ramdisk.img" "$w/ramdisk.img"
cp "$hal" "$w/hal.dll"
# partition 1 of the RAM disk starts at sector 32
"$here/../tools/toolchain/ctr" "$w" sh -c 'MTOOLS_SKIP_CHECK=1 mcopy -o -i /w/ramdisk.img@@16384 /w/hal.dll ::os/winnt40/hal.dll'
"$IRIS/mkvh" build "$w/vh.img" stub="$DEVARC_OUT/stub.elf" layer="$DEVARC_OUT/layer-ip22.bin" ramdisk="$w/ramdisk.img" >/dev/null
uv run --script "$here/../devarc/run-iris.py" "$IRIS/iris" "$DEVARC_OUT" "$w/vh.img" "$log" "$secs"
