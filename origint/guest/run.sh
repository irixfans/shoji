#!/bin/sh
# usage: run.sh QEMU-SYSTEM-MIPS64 FLASH.BIN DISKDIR LOG [SECONDS]   Starts devarc on the Origin 200 with
# DISKDIR/ramdisk.img as its RAM disk and DISKDIR/big.img as the ISP1040 disk at scsi.0 id 1 (snapshot).
# devarc's run-qemu.py does the rest; FLASH is devarc built for ip27 (with feature bridge-le for QEMU's
# little-endian Bridge). run-qemu.py holds the machine stopped and sets x-cpu-byte-order little. QEMU_EXTRA adds machine arguments,
# e.g. -device VGA,romfile=,addr=5 with devarc feature display5. DEVARC_MACHINE=origin2000,topology=origin2000-deskside,nodes=1
# runs the one-node Origin 2000 (devarc feature origin2000). DEVARC_RAMDISK=- starts a stage that reads its disk from the ISP1040 (the
# NT ARC stage, ntarc/), with no RAM disk.
set -eu
q=$1 flash=$2 dir=$3 log=$4 secs=${5:-120}
here=$(cd "$(dirname "$0")" && pwd)
DEVARC_QEMU_ARGS="-drive if=none,id=d0,file=$dir/big.img,format=raw,snapshot=on -device scsi-hd,bus=scsi.0,scsi-id=1,drive=d0 ${QEMU_EXTRA:-}" \
  exec python3 "$here/../../devarc/run-qemu.py" ip27 "$q" "$flash" "${DEVARC_RAMDISK:-$dir/ramdisk.img}" "$log" "$secs"
