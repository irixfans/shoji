#!/bin/sh
# usage: run.sh QEMU-SYSTEM-MIPS64 FLASH.BIN DISKDIR LOG [SECONDS]   Starts devarc on the Origin 200 with
# DISKDIR/ramdisk.img as its RAM disk (devarc built with feature ramdisk) and DISKDIR/big.img as the ISP1040 disk at scsi.0 id 1
# (snapshot). devarc's run-qemu.py does the rest; FLASH is devarc built for ip27. run-qemu.py holds the machine stopped and sets
# x-cpu-byte-order little. QEMU_EXTRA adds machine arguments, e.g. -device cirrus-vga,romfile=,addr=5. DEVARC_MACHINE=origin2000-deskside,nodes=1
# runs the one-node Origin 2000 (devarc feature origin2000). DEVARC_RAMDISK=- starts devarc without the RAM disk: it reads its disk from the ISP1040.
# IP27_BOARD=ip27le boots FLASH as the node's own flash, the little-endian PROM's image (tools/pack/ip27le.py).
set -eu
q=$1 flash=$2 dir=$3 log=$4 secs=${5:-120}
here=$(cd "$(dirname "$0")" && pwd)
DEVARC_QEMU_ARGS="-drive if=none,id=d0,file=$dir/big.img,format=raw,snapshot=${DISK_SNAPSHOT:-on} -device scsi-hd,bus=scsi.0,scsi-id=1,drive=d0 ${QEMU_EXTRA:-}" \
  exec python3 "$here/../../devarc/run-qemu.py" "${IP27_BOARD:-ip27}" "$q" "$flash" "${DEVARC_RAMDISK:-$dir/ramdisk.img}" "$log" "$secs"
