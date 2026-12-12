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
#   DEVARC_LE_FLASH  optional: the little-endian PROM's flash image (ip22/prom/tools/mkflash.py) in place of the stock PROM and the volume header
#   DEVARC_CDROM  optional: an ISO the Indy sees as a CD-ROM at SCSI id 4 (NT Setup's CD)
#   EXPRESS_FILES  optional: a directory with the Express board's console microcode and timing files (gr2hq2, gr2ge7, gr2t60, gr2t72, as
#               `tools/ntsetup/irixfw MEDIA OUT VH` cuts them); each one present goes into the volume header for the stub to stage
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
# with a screen (DEVARC_SHOT) the PROM's own menu is graphical, so it autoboots the stub as `sash`
if [ "${DEVARC_RAM:-0}" != 1 ]; then
  extra="ntenv=$here/../devarc/ntenv"
else
  extra="ramdisk=$w/ramdisk.img"
fi
for f in gr2hq2 gr2ge7 gr2t60 gr2t72; do
  [ -z "${EXPRESS_FILES:-}" ] || [ ! -f "$EXPRESS_FILES/$f" ] || extra="$extra $f=$EXPRESS_FILES/$f"
done
# DEVARC_LE_FLASH (a little-endian PROM image) needs no volume header: the chip's own image holds the layer
[ -n "${DEVARC_LE_FLASH:-}" ] || "$IRIS/mkvh" build "$w/vh.img" stub="$DEVARC_OUT/stub.elf" ${DEVARC_SHOT:+sash="$DEVARC_OUT/stub.elf"} layer="$DEVARC_OUT/layer-ip22.bin" $extra >/dev/null
uv run --script "$here/../devarc/run-iris.py" "$IRIS/iris" "$DEVARC_OUT" "$w/vh.img" "$log" "$secs"
