#!/bin/sh
# usage: run-iris.sh LOG [SECONDS]   Boots NT's loader and kernel on iris's Indy or Indigo2 and saves the serial console
# in LOG. devarc reads its disk (DISK's big.img, the SCSI disk at id 2) through the SCSI controller. Environment:
#   IRIS        directory holding the iris and mkvh binaries (iris branch spike/indy-devarc, or
#               spike/indy-ioc-raise for `ioc raise`)
#   DEVARC_OUT  devarc/build.sh ip22chain output
#   DISK        a disk directory holding big.img
#   DEVARC_LE_FLASH  the one-image flash (tools/pack/ip22dual.py): our little-endian PROM, devarc's layer and the user's SGI PROM behind them
#   DEVARC_CDROM  optional: an ISO the Indy sees as a CD-ROM at SCSI id 4 (NT Setup's CD)
# TMPDIR names a scratch directory.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
log=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
secs=${2:-120}
: "${TMPDIR:?set TMPDIR to a scratch directory}"
export DEVARC_DISK=${DISK:?devarc needs DISK}/big.img
# run-iris.py needs the one-image flash
: "${DEVARC_LE_FLASH:?DEVARC_LE_FLASH, the one-image flash (tools/pack/ip22dual.py), is needed}"
uv run --script "$here/../devarc/run-iris.py" "$IRIS/iris" "$DEVARC_OUT" "/dev/null" "$log" "$secs"
