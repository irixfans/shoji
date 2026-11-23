#!/bin/sh
# usage: scsi-boot-disk.sh RAMDISK.img DRIVER.SYS HAL.DLL SERVICE   In the toolchain image (mtools,
# hivex). Makes a devarc RAM disk bootable from SCSI too: SERVICE (aic78xx, symc810) and Fastfat
# become boot-start, HAL.DLL replaces the HAL. The same file is the disk, so its MBR matches.
set -eu
img=$1 drv=$2 hal=$3 svc=$4
p2="$img@@$(( (32 + 4096) * 512 ))"   # partition 2 of the devarc layout
export MTOOLS_SKIP_CHECK=1
work=$(mktemp -d "${TMPDIR:-/w}/sd.XXXXXX")
trap 'rm -rf "$work"' EXIT
mcopy -o -i "$img@@$((32 * 512))" "$hal" ::/os/winnt40/hal.dll
mcopy -o -i "$p2" "$drv" "::/winnt/system32/drivers/$svc.sys"
mcopy -n -i "$p2" ::/winnt/system32/config/system "$work/system"
python3 -I /src/windo2/hive-start.py "$work/system" "$svc=0" Fastfat=0
mcopy -o -i "$p2" "$work/system" ::/winnt/system32/config/system
