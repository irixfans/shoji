#!/bin/sh
# usage: bigdisk.sh INSTALLED.raw NTWKS40A.iso HAL.DLL OUTDIR [novideo]
# MINIPORT=name MINIPORT_SYS=file installs that boot-start SCSI miniport instead of the CD's ql10wnt.
# DISPLAY_SYS=file installs that display miniport as jazzg364.sys, the service the Magnum install runs
# with framebuf.dll, and removes every other display service as `novideo` does. The registry gains no key:
# a hive grown by a new bin is "corrupt" to osloader.
# DISABLE_SERVICES="Serial ..." sets those services' Start to 4 (disabled), for drivers whose hardware this
# machine's tree describes but does not have.
# KERNEL_MP=1 boots the multiprocessor kernel, NTKRNLMP.EXE, as ntoskrnl.exe.
# KBD_SYS=file installs that keyboard and mouse port driver in place of i8042prt.sys, whose service
# (group "Keyboard Port") the install already has; the IOC3 has no 8042.
# Runs in the toolchain image (mtools, hivex, cabextract, 7z). Writes OUTDIR/big.img, an MBR disk
# in devarc's layout (partition 1 the loader's files, partition 2 a 100 MiB FAT with the whole
# installed \WINNT), with this HAL and a boot-start ql10wnt service, and OUTDIR/ramdisk.img, the
# first 28 MiB of it for devarc's RAM disk (the loader's files are copied first, so the prefix
# holds all of them). INSTALLED.raw is a raw image of an NT 4.0 MIPS install whose D: is at
# sector 12320 (the magnum spike's); `novideo` removes the display drivers' services so Win32
# start-up stops at "DISPLAY_DRIVER.DLL missing" rather than in the VGA miniport (the HAL's
# port-I/O pointers are not honoured by videoprt). Nothing from Microsoft is committed.
set -eu
inst_raw=$1 iso=$2 hal=$3 out=$4 novideo=${5:-}
miniport=${MINIPORT:-ql10wnt}
[ -n "${DISPLAY_SYS:-}" ] && novideo=novideo
export MTOOLS_SKIP_CHECK=1
inst=$inst_raw@@$((12320 * 512))
w=$(mktemp -d "${TMPDIR:-/tmp}/bigdisk.XXXXXX")
trap 'rm -rf "$w"' EXIT
mkdir -p "$out" "$w/inst"
mcopy -s -n -i "$inst" ::winnt "$w/inst/"
P1=4096 P2=204800
for p in 1 2; do eval n=\$P$p; dd if=/dev/zero of="$w/p$p.img" bs=512 count=$n 2>/dev/null; done
mformat -i "$w/p1.img" -T $P1 -h 4 -s 32 -c 4 -v SYSTEM ::
mformat -i "$w/p2.img" -T $P2 -h 4 -s 32 -c 4 -v NTBOOT ::
mmd -i "$w/p1.img" ::/os ::/os/winnt40
7z e -y -o"$w" "$iso" MIPS/OSLOADER.EX_ MIPS/NTOSKRNL.EXE MIPS/NTKRNLMP.EXE MIPS/VGAOEM.FON MIPS/QL10WNT.SYS >/dev/null
[ -z "${KERNEL_MP:-}" ] || cp "$w/NTKRNLMP.EXE" "$w/NTOSKRNL.EXE"
(cd "$w" && cabextract -q OSLOADER.EX_)
mcopy -i "$w/p1.img" "$w/osloader.exe" ::/os/winnt40/osloader.exe
mcopy -i "$w/p1.img" "$hal" ::/os/winnt40/hal.dll
mmd -i "$w/p2.img" ::/WINNT ::/WINNT/system ::/WINNT/system32 ::/WINNT/system32/config ::/WINNT/system32/drivers
mcopy -i "$w/p2.img" "$w/NTOSKRNL.EXE" ::/WINNT/system32/ntoskrnl.exe
mcopy -i "$w/p2.img" "$w/VGAOEM.FON" ::/WINNT/system/vgaoem.fon
mcopy -i "$w/p2.img" "$hal" ::/WINNT/system32/hal.dll
# the SYSTEM hive with a boot-start ql10wnt service (Type 1 driver, Start 0, group "SCSI miniport")
mcopy -i "$inst" ::winnt/system32/config/system "$w/system"
svc='\ControlSet001\Services'
if printf 'cd %s\nls\n' "$svc" | hivexsh "$w/system" | grep -qix "$miniport"; then
  printf 'cd %s\\%s\ndel\ncommit\n' "$svc" "$miniport" | hivexsh -w "$w/system"
fi
printf 'cd %s\nadd %s\ncd %s\nsetval 4\nType\ndword:1\nStart\ndword:0\nErrorControl\ndword:1\nGroup\nstring:SCSI miniport\ncommit\n' "$svc" "$miniport" "$miniport" | hivexsh -w "$w/system"
if [ "$novideo" = novideo ]; then
  for s in VgaSave VgaStart wdvga Jazzg300 Jazzg364 jzvxl484 cirrus s3 mga mga_mil qv ati et4000 psidisp; do
    [ -n "${DISPLAY_SYS:-}" ] && [ $s = Jazzg364 ] && continue
    if printf 'cd %s\nls\n' "$svc" | hivexsh "$w/system" | grep -qix $s; then
      printf 'cd %s\\%s\ndel\ncommit\n' "$svc" $s | hivexsh -w "$w/system"
    fi
  done
fi
for s in ${DISABLE_SERVICES:-}; do
  printf 'cd %s\\%s\nsetval 1\nStart\ndword:4\ncommit\n' "$svc" "$s" | hivexsh -w "$w/system"
done
mcopy -i "$w/p2.img" "$w/system" ::/WINNT/system32/config/system
for f in c_1252.nls c_437.nls l_intl.nls; do
  mcopy -i "$inst" ::winnt/system32/$f "$w/$f"
  mcopy -i "$w/p2.img" "$w/$f" ::/WINNT/system32/$f
done
for f in $(mdir -b -i "$inst" ::winnt/system32/drivers | sed 's#.*/##'); do
  mcopy -i "$inst" ::winnt/system32/drivers/$f "$w/drv.tmp" 2>/dev/null && mcopy -o -i "$w/p2.img" "$w/drv.tmp" ::/WINNT/system32/drivers/$f
done
[ -n "${MINIPORT_SYS:-}" ] && cp "$MINIPORT_SYS" "$w/QL10WNT.SYS"
mcopy -o -i "$w/p2.img" "$w/QL10WNT.SYS" "::/WINNT/system32/drivers/$miniport.sys"
[ -z "${DISPLAY_SYS:-}" ] || mcopy -o -i "$w/p2.img" "$DISPLAY_SYS" ::/WINNT/system32/drivers/jazzg364.sys
[ -z "${KBD_SYS:-}" ] || mcopy -o -i "$w/p2.img" "$KBD_SYS" ::/WINNT/system32/drivers/i8042prt.sys
mcopy -s -n -i "$w/p2.img" "$w/inst/winnt/"* ::/WINNT/ 2>/dev/null || true
python3 -I - "$w" "$out" <<'PY'
import struct, sys
w, out = sys.argv[1:3]
p1 = open(f"{w}/p1.img", "rb").read()
p2 = open(f"{w}/p2.img", "rb").read()
mbr = bytearray(512)
mbr[0x1b8:0x1bc] = struct.pack("<I", 0x44455641)
def ent(i, typ, start, n):
    mbr[446 + 16 * i:462 + 16 * i] = struct.pack("<B3sB3sII", 0, b"\xfe\xff\xff", typ, b"\xfe\xff\xff", start, n)
ent(0, 0x01, 32, len(p1) // 512)
ent(1, 0x06, 32 + len(p1) // 512, len(p2) // 512)
mbr[510:512] = b"\x55\xaa"
with open(f"{out}/big.img", "wb") as f:
    f.write(mbr); f.write(b"\0" * (32 * 512 - 512)); f.write(p1); f.write(p2)
with open(f"{out}/ramdisk.img", "wb") as f, open(f"{out}/big.img", "rb") as g:
    f.write(g.read(28 << 20))
PY
ls -l "$out/big.img" "$out/ramdisk.img"
