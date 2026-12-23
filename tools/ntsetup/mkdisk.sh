#!/bin/sh
# usage: mkdisk.sh OUT.raw   A 2 GiB disk laid out as arcinst leaves it: a 6 MB FAT12 system partition and a
# 2042 MB FAT16 D: in an extended partition. The CHS fields are arcinst's (64 heads, 32 sectors); Setup rewrites
# any other geometry and stops with "maintenance ... requires a reboot". Needs mtools.
# SETUP_DISK_GIB (2 or 3) sizes the disk; above 2 GiB, D: needs 64 KiB clusters to stay FAT16.
set -eu
out=$1
gib=${SETUP_DISK_GIB:-2}
ext=$((gib * 2097152 - 12288)); nt=$((ext - 32))
rm -f "$out"; truncate -s "${gib}G" "$out"
python3 -I - "$out" "$ext" "$nt" <<'PY'
import sys
entry = lambda boot, chs0, typ, chs1, start, size: bytes([boot, *chs0, typ, *chs1]) + start.to_bytes(4, 'little') + size.to_bytes(4, 'little')
mbr = bytearray(512)
mbr[446:462] = entry(0, (1, 1, 0), 6, (0x3f, 0x20, 0x05), 32, 12256)
mbr[462:478] = entry(0, (0, 1, 6), 5, (0x3f, 0xe0, 0xff), 12288, int(sys.argv[2]))
mbr[510:] = b'\x55\xaa'
ebr = bytearray(512)
ebr[446:462] = entry(0, (1, 1, 6), 6, (0x3f, 0xe0, 0xff), 32, int(sys.argv[3]))
ebr[510:] = b'\x55\xaa'
with open(sys.argv[1], 'r+b') as f:
    f.write(mbr); f.seek(12288 * 512); f.write(ebr)
PY
mformat -T 12256 -h 64 -s 32 -H 32 -c 8 -v SYSTEM -i "$out@@$((32*512))" ::
mformat -T "$nt" -h 64 -s 32 -H 12320 -c $((gib > 2 ? 128 : 64)) -v NT -i "$out@@$((12320*512))" ::
