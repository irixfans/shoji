#!/bin/sh
# usage: run-iris.sh HAL.DLL LOG [SECONDS]   Boots NT's loader and kernel on iris's Indy with HAL.DLL
# as \os\winnt40\hal.dll in the RAM disk, and saves the serial console in LOG. Environment:
#   IRIS        directory holding the iris and mkvh binaries (iris branch spike/indy-devarc, or
#               spike/indy-ioc-raise for `ioc raise`)
#   DEVARC_OUT  devarc/build.sh ip22 output (stub.elf, layer-ip22.bin, prom-patch.txt)
#   RAMDISK     devarc/mkdisk.sh output directory (ramdisk.img)
#   DISK        optional: origint/guest/bigdisk.sh output directory; its ramdisk.img and big.img
#               replace RAMDISK, big.img is the SCSI disk at id 2, and HAL.DLL is not copied in
#   NTARC_OUT   ntarc/build.sh ip22 output, for the NT ARC stage instead of devarc: the volume header
#               holds stub, layer and the environment seed ntenv, with no RAM disk, and the stage reads
#               DISK's big.img through the Indy's SCSI controller. DEVARC_OUT is then NTARC_OUT.
#   DEVARC_CDROM  optional: an ISO the Indy sees as a CD-ROM at SCSI id 4 (NT Setup's CD)
# TMPDIR names a scratch directory. Run from a checkout with the toolchain image built; mcopy runs in it through tools/toolchain/ctr.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
hal=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
log=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
secs=${3:-120}
w=$(mktemp -d "${TMPDIR:?set TMPDIR to a scratch directory}/windy-run.XXXXXX")
trap 'rm -rf "$w"' EXIT
if [ -n "${NTARC_OUT:-}" ]; then
  DEVARC_OUT=$NTARC_OUT
  export DEVARC_DISK=${DISK:?NTARC_OUT needs DISK}/big.img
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
if [ -n "${NTARC_OUT:-}" ]; then
  extra="ntenv=$here/../ntarc/ntenv"
else
  extra="ramdisk=$w/ramdisk.img"
fi
"$IRIS/mkvh" build "$w/vh.img" stub="$DEVARC_OUT/stub.elf" ${DEVARC_SHOT:+sash="$DEVARC_OUT/stub.elf"} layer="$DEVARC_OUT/layer-ip22.bin" $extra >/dev/null
uv run --script "$here/../devarc/run-iris.py" "$IRIS/iris" "$DEVARC_OUT" "$w/vh.img" "$log" "$secs"
