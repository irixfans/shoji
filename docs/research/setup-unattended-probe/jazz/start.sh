#!/bin/sh
# usage: WORK=DIR PROM=NTPROM.RAW NVRAM=SEED.nvram start.sh NAME DISK.raw CD.iso
# Starts QEMU magnum (the host's qemu-system-mips64el) on a qcow2 overlay of DISK.raw and a fresh copy of SEED.nvram (the PROM environment arcinst leaves),
# waits for the ARC menu, picks "Run a program" and types cd:\mips\setupldr and Enter. Files: $WORK/NAME.{qcow2,nvram,qmp,gdb,pid}.
set -eu
: "${WORK:?}" "${PROM:?}" "${NVRAM:?}"
here=$(cd "$(dirname "$0")" && pwd)
n=$1; disk=$2; cd_=$3
rm -f "$WORK/$n.qcow2" "$WORK/$n.qmp" "$WORK/$n.gdb"
qemu-img create -q -f qcow2 -b "$disk" -F raw "$WORK/$n.qcow2"
cp "$NVRAM" "$WORK/$n.nvram"
nohup qemu-system-mips64el -M magnum -m 128 -bios "$PROM" -rtc base=1995-07-08T11:12:13,clock=vm \
  -global ds1225y.filename="$WORK/$n.nvram" -hda "$WORK/$n.qcow2" -cdrom "$cd_" -nic user,model=dp83932 -display none \
  -qmp unix:"$WORK/$n.qmp",server,nowait -gdb unix:"$WORK/$n.gdb",server,nowait >"$WORK/$n.out" 2>&1 &
echo $! >"$WORK/$n.pid"
python3 -I "$here/menuwait.py" "$WORK" "$n"
sleep 5
ctl() { python3 -I "$here/../../magnum-trace/ntctl.py" "$WORK/$n.qmp" "$@"; }
ctl key down down; sleep 1; ctl key ret; sleep 4
ctl type 'cd:\mips\setupldr'; sleep 1; ctl key ret
