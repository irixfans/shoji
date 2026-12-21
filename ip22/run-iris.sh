#!/bin/sh
# usage: run-iris.sh HAL.DLL LOG [SECONDS]   Boots NT's loader and kernel on iris's Indy and saves the serial console
# in LOG. devarc reads its disk (DISK's big.img, the SCSI disk at id 2) through the Indy's SCSI controller, from a volume header
# that holds stub, layer and the environment seed ntenv. With DEVARC_RAM=1 (devarc built with feature ramdisk) the header holds a RAM
# disk instead, with HAL.DLL as \os\winnt40\hal.dll in it. Environment:
#   IRIS        directory holding the iris and mkvh binaries (iris branch spike/indy-devarc, or
#               spike/indy-ioc-raise for `ioc raise`)
#   DEVARC_OUT  devarc/build.sh ip22 output (stub.elf, layer-ip22.bin, prom-patch.txt)
#   DEVARC_RAM  1 for the RAM-disk mode
#   RAMDISK     RAM-disk mode without DISK: devarc/mkdisk.sh output directory (ramdisk.img)
#   DISK        a disk directory in the layout of the removed ip27/guest/bigdisk.sh output; in RAM-disk mode its ramdisk.img replaces RAMDISK's and HAL.DLL is not copied in
#   DEVARC_LE_FLASH  the one-image flash (tools/pack/ip22dual.py): our little-endian PROM, devarc's layer and the user's SGI PROM behind them
#   DEVARC_CDROM  optional: an ISO the Indy sees as a CD-ROM at SCSI id 4 (NT Setup's CD)
# TMPDIR names a scratch directory. Run from a checkout with the toolchain image built; mcopy runs in it through tools/toolchain/ctr.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
hal=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
log=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
secs=${3:-120}
w=$(mktemp -d "${TMPDIR:?set TMPDIR to a scratch directory}/windy-run.XXXXXX")
trap 'rm -rf "$w"' EXIT
if [ "${DEVARC_RAM:-0}" != 1 ]; then
  export DEVARC_DISK=${DISK:?devarc needs DISK}/big.img
elif [ -n "${DISK:-}" ]; then
  cp "$DISK/ramdisk.img" "$w/ramdisk.img"
  export DEVARC_DISK=$DISK/big.img
else
  cp "$RAMDISK/ramdisk.img" "$w/ramdisk.img"
  cp "$hal" "$w/hal.dll"
  # partition 1 of the RAM disk starts at sector 32
  "$here/../tools/toolchain/ctr" "$w" sh -c 'MTOOLS_SKIP_CHECK=1 mcopy -o -i /w/ramdisk.img@@16384 /w/hal.dll ::os/winnt40/hal.dll'
fi
# the stub route is gone (SGI's PROM flips a little-endian start back): run-iris.py needs the one-image flash
: "${DEVARC_LE_FLASH:?DEVARC_LE_FLASH, the one-image flash (tools/pack/ip22dual.py), is needed}"
uv run --script "$here/../devarc/run-iris.py" "$IRIS/iris" "$DEVARC_OUT" "/dev/null" "$log" "$secs"
