#!/bin/sh
# usage: bigdisk.sh INSTALLED.raw NTWKS40A.iso HAL.DLL OUTDIR [novideo]
# MINIPORT=name MINIPORT_SYS=file installs that boot-start SCSI miniport instead of the CD's ql10wnt.
# DISPLAY_MODE="WIDTH HEIGHT BITS HZ" is the mode that miniport starts in (the registry's DefaultSettings; default 16 bits
# per pixel, the size the miniport picks).
# DISPLAY_SYS=file installs that display miniport as jazzg364.sys, the service the Magnum install runs
# with framebuf.dll, and removes every other display service as `novideo` does. The registry gains no key:
# a hive grown by a new bin is "corrupt" to osloader.
# DISPLAY_DLL=file installs that display driver DLL in framebuf.dll's place: the SYSTEM hive's display driver name is
# overwritten in place with the file's base name (at most 8 characters, so the hive does not grow).
# RUN_EXE=file copies that program to the root of D: and starts it at every logon from the SOFTWARE hive's Run key, with RUN_ARGS (optional) after its name.
# DISABLE_SERVICES="Serial ..." sets those services' Start to 4 (disabled), for drivers whose hardware this
# machine's tree describes but does not have.
# IGNORE_SERVICES="Ncr53c9x ..." sets those services' ErrorControl to 0 (ignore), in place with hivepatch.py,
# so a driver that fails to load here ends with an event log entry and no "Service Control Manager" box.
# hivexsh on the Jazz SCSI service's key (Start 4, or ErrorControl 0) gave STOP 0x1E on the Indy; on the
# Origin 200 and 2000 DISABLE_SERVICES="Ncr53c9x Serial" boots.
# KERNEL_MP=1 boots the multiprocessor kernel, NTKRNLMP.EXE, as ntoskrnl.exe.
# KBD_SYS=file installs that keyboard and mouse port driver in place of i8042prt.sys, whose service
# (group "Keyboard Port") the install already has; the IOC3 has no 8042.
# SERIAL_SYS=file installs that serial port driver in place of serial.sys, whose service the install already has
# (leave Serial out of DISABLE_SERVICES).
# NET_SYS=file installs that NDIS miniport in place of sonic.sys, the driver of the Jazz adapter that the
# install's network setup left in the hive (service Sonic, adapter Sonic1, with TCP/IP bound to it); NET_MAC=12 hex digits
# sets that adapter's NetworkAddress, the user's override of the machine's own station address; no check sets it except an override test. NET_SYS also
# sets the adapter's BusType to NET_BUSTYPE (default 5, PCI, as a PCI adapter's key has): ndis.sys's mapping routine failed before it
# reached the HAL when the key had no bus type. A miniport on the internal bus (macenet) asks for 0.
# Without NET_SYS a network install's Sonic service (no hardware here) gets ErrorControl 0, as IGNORE_SERVICES does.
# AUDIO_SYS=file installs that wave-out driver as AUDIO_SVC.sys (default maceaud; the Indy's is hal2) with a system-start service
# of that name.
# AUDIO_DLL=file installs that chip's audio DLL (maceaud.dll, hal2.dll, rad1.dll) in system32 and names it in the SOFTWARE hive's Drivers32 key as the
# `wave`, `aux` and `mixer` values, in place of the install's mmdrv.dll for the first two; it is then the only wave client winmm loads.
# PUT_FILES="/o/a.bin /o/b.bin" copies those files to the root of D:, for a test to use.
# AUTOCHK=file installs that native program as autochk.exe, which the session manager runs at every boot
# (BootExecute is "autocheck autochk *"): tools/bootcheck/envtest uses it to touch a boot variable.
# Runs in the toolchain image (mtools, hivex, cabextract, 7z). Writes OUTDIR/big.img, an MBR disk
# in devarc's layout (partition 1 the loader's files, partition 2 a 200 MiB FAT with the whole
# installed \WINNT), with this HAL and a boot-start ql10wnt service, and OUTDIR/ramdisk.img, the
# first 28 MiB (RAMDISK_KIB) of it for devarc's RAM disk (the loader's files are copied first, so the prefix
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
P1=4096 P2=409600
for p in 1 2; do eval n=\$P$p; dd if=/dev/zero of="$w/p$p.img" bs=512 count=$n 2>/dev/null; done
mformat -i "$w/p1.img" -T $P1 -h 4 -s 32 -c 4 -v SYSTEM ::
mformat -i "$w/p2.img" -T $P2 -h 4 -s 32 -c 8 -v NTBOOT ::
mmd -i "$w/p1.img" ::/os ::/os/winnt40
7z e -y -o"$w" "$iso" MIPS/OSLOADER.EX_ MIPS/NTOSKRNL.EXE MIPS/NTKRNLMP.EXE MIPS/VGAOEM.FON MIPS/QL10WNT.SYS >/dev/null
[ -z "${KERNEL_MP:-}" ] || cp "$w/NTKRNLMP.EXE" "$w/NTOSKRNL.EXE"
(cd "$w" && cabextract -q OSLOADER.EX_)
mcopy -i "$w/p1.img" "$w/osloader.exe" ::/os/winnt40/osloader.exe
mcopy -i "$w/p1.img" "$hal" ::/os/winnt40/hal.dll
mmd -i "$w/p2.img" ::/TEMP ::/WINNT ::/WINNT/system ::/WINNT/system32 ::/WINNT/system32/config ::/WINNT/system32/drivers
mcopy -i "$w/p2.img" "$w/NTOSKRNL.EXE" ::/WINNT/system32/ntoskrnl.exe
mcopy -i "$w/p2.img" "$w/VGAOEM.FON" ::/WINNT/system/vgaoem.fon
mcopy -i "$w/p2.img" "$hal" ::/WINNT/system32/hal.dll
# the SYSTEM hive with a boot-start ql10wnt service (Type 1 driver, Start 0, group "SCSI miniport")
mcopy -i "$inst" ::winnt/system32/config/system "$w/system"
svc='\ControlSet001\Services'
if printf 'cd %s\nls\n' "$svc" | hivexsh "$w/system" | grep -qix "$miniport"; then
  printf 'cd %s\\%s\ndel\ncommit\n' "$svc" "$miniport" | hivexsh -w "$w/system"
fi
# the audio service goes in the same session: each hivex commit that adds a key grows the hive by a bin, and a hive grown by
# more than the one bin the miniport needs is "corrupt" to osloader
audio=
[ -z "${AUDIO_SYS:-}" ] || audio="cd ..\nadd ${AUDIO_SVC:-maceaud}\ncd ${AUDIO_SVC:-maceaud}\nsetval 4\nType\ndword:1\nStart\ndword:1\nErrorControl\ndword:0\nGroup\nstring:Base\n"
printf "cd %s\nadd %s\ncd %s\nsetval 4\nType\ndword:1\nStart\ndword:0\nErrorControl\ndword:1\nGroup\nstring:SCSI miniport\n${audio}commit\n" "$svc" "$miniport" "$miniport" | hivexsh -w "$w/system"
if [ "$novideo" = novideo ]; then
  for s in VgaSave VgaStart wdvga Jazzg300 Jazzg364 jzvxl484 cirrus s3 mga mga_mil qv ati et4000 psidisp; do
    [ -n "${DISPLAY_SYS:-}" ] && [ $s = Jazzg364 ] && continue
    if printf 'cd %s\nls\n' "$svc" | hivexsh "$w/system" | grep -qix $s; then
      printf 'cd %s\\%s\ndel\ncommit\n' "$svc" $s | hivexsh -w "$w/system"
    fi
  done
fi
# the install's display setting is 8 bits per pixel, the miniport's mode 16 ("Invalid Display Settings" otherwise)
if [ -n "${DISPLAY_SYS:-}" ]; then
  if [ -n "${DISPLAY_MODE:-}" ]; then
    set -- $DISPLAY_MODE
    printf 'cd %s\nsetval 4\nDefaultSettings.BitsPerPel\ndword:%s\nDefaultSettings.XResolution\ndword:%s\nDefaultSettings.YResolution\ndword:%s\nDefaultSettings.VRefresh\ndword:%s\ncommit\n' '\ControlSet001\Hardware Profiles\0001\System\CurrentControlSet\Services\Jazzg364\Device0' "$3" "$1" "$2" "$4" | hivexsh -w "$w/system"
  else
    printf 'cd %s\nsetval 1\nDefaultSettings.BitsPerPel\ndword:16\ncommit\n' '\ControlSet001\Hardware Profiles\0001\System\CurrentControlSet\Services\Jazzg364\Device0' | hivexsh -w "$w/system"
  fi
fi
# a 50 MB paging file in place of the install's 139 MB; without one logon shows "Limited Virtual Memory"
python3 -I - "$w/system" <<'PY'
import hivex, sys
h = hivex.Hivex(sys.argv[1], write=True)
n = h.root()
for k in ["ControlSet001", "Control", "Session Manager", "Memory Management"]:
    n = h.node_get_child(n, k)
h.node_set_value(n, {"key": "PagingFiles", "t": 7, "value": "D:\\pagefile.sys 050\0\0".encode("utf-16-le")})
h.commit(None)
PY
if [ -n "${NET_SYS:-}" ]; then
  python3 -I - "$w/system" "${NET_MAC:-}" "${NET_BUSTYPE:-5}" <<'PY'
import hivex, struct, sys
h = hivex.Hivex(sys.argv[1], write=True)
n = h.root()
for k in ["ControlSet001", "Services", "Sonic1", "Parameters"]:
    n = h.node_get_child(n, k)
h.node_set_value(n, {"key": "BusType", "t": 4, "value": struct.pack("<I", int(sys.argv[3]))})
if sys.argv[2]:
    h.node_set_value(n, {"key": "NetworkAddress", "t": 1, "value": (sys.argv[2] + "\0").encode("utf-16-le")})
h.commit(None)
PY
fi
for s in ${DISABLE_SERVICES:-}; do
  printf 'cd %s\\%s\nsetval 1\nStart\ndword:4\ncommit\n' "$svc" "$s" | hivexsh -w "$w/system"
done
for s in ${IGNORE_SERVICES:-}; do
  python3 -I "$(dirname "$0")/hivepatch.py" "$w/system" "$svc\\$s" ErrorControl 0
done
# a network install's Jazz adapter service (auto-start, ErrorControl 1) has no hardware without NET_SYS: its failure raises the
# "Service Control Manager" box over the logon screen
if [ -z "${NET_SYS:-}" ] && printf 'cd %s\nls\n' "$svc" | hivexsh "$w/system" | grep -qix Sonic; then
  python3 -I "$(dirname "$0")/hivepatch.py" "$w/system" "$svc\\Sonic" ErrorControl 0
fi
if [ -n "${DISPLAY_DLL:-}" ]; then
  python3 -I - "$w/system" "$(basename "$DISPLAY_DLL" .dll)" <<'PY'
import sys
p, name = sys.argv[1:3]
d = open(p, "rb").read()
old, new = "framebuf".encode("utf-16-le"), name.ljust(8, "\0").encode("utf-16-le")
assert len(name) <= 8, "the display driver name must fit framebuf's 8 characters"
assert d.count(old), "no framebuf in the SYSTEM hive"
open(p, "wb").write(d.replace(old, new))
PY
fi
mcopy -i "$w/p2.img" "$w/system" ::/WINNT/system32/config/system
if [ -n "${RUN_EXE:-}" ] || [ -n "${AUDIO_DLL:-}" ]; then
  mcopy -i "$inst" ::winnt/system32/config/software "$w/software"
  python3 -I - "$w/software" "${RUN_EXE:+$(basename "$RUN_EXE")}" "${RUN_ARGS:-}" "${AUDIO_DLL:+$(basename "$AUDIO_DLL")}" <<'PY'
import hivex, re, sys
h = hivex.Hivex(sys.argv[1], write=True)
def key(path):
    n = h.root()
    for k in path:
        n = h.node_get_child(n, k)
    return n
if sys.argv[2]:
    h.node_set_value(key(["Microsoft", "Windows", "CurrentVersion", "Run"]), {"key": sys.argv[2], "t": 1, "value": ("D:\\" + sys.argv[2] + (" " + sys.argv[3] if sys.argv[3] else "") + "\0").encode("utf-16-le")})
if sys.argv[4]:
    d32 = key(["Microsoft", "Windows NT", "CurrentVersion", "Drivers32"])
    ours = ("wave", "aux", "mixer")
    keep = []
    for v in h.node_values(d32):
        name, (t, data) = h.value_key(v), h.value_value(v)
        # winmm loads wave, wave1 ...: a stock mmdrv.dll left under another name would open WaveOut0 beside the chip DLL
        stock = re.fullmatch("(wave|aux|mixer)[0-9]*", name, re.I) and data.decode("utf-16-le", "replace").rstrip("\0").lower() == "mmdrv.dll"
        if name.lower() not in ours and not stock:
            keep.append({"key": name, "t": t, "value": data})
    h.node_set_values(d32, keep + [{"key": n, "t": 1, "value": (sys.argv[4] + "\0").encode("utf-16-le")} for n in ours])
h.commit(None)
PY
  mcopy -o -i "$w/p2.img" "$w/software" ::/WINNT/system32/config/software
  [ -z "${RUN_EXE:-}" ] || mcopy -o -i "$w/p2.img" "$RUN_EXE" "::/$(basename "$RUN_EXE")"
  [ -z "${AUDIO_DLL:-}" ] || mcopy -o -i "$w/p2.img" "$AUDIO_DLL" "::/WINNT/system32/$(basename "$AUDIO_DLL")"
fi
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
[ -z "${DISPLAY_DLL:-}" ] || mcopy -o -i "$w/p2.img" "$DISPLAY_DLL" "::/WINNT/system32/$(basename "$DISPLAY_DLL")"
[ -z "${AUDIO_SYS:-}" ] || mcopy -o -i "$w/p2.img" "$AUDIO_SYS" "::/WINNT/system32/drivers/${AUDIO_SVC:-maceaud}.sys"
[ -z "${KBD_SYS:-}" ] || mcopy -o -i "$w/p2.img" "$KBD_SYS" ::/WINNT/system32/drivers/i8042prt.sys
[ -z "${NET_SYS:-}" ] || mcopy -o -i "$w/p2.img" "$NET_SYS" ::/WINNT/system32/drivers/sonic.sys
[ -z "${SERIAL_SYS:-}" ] || mcopy -o -i "$w/p2.img" "$SERIAL_SYS" ::/WINNT/system32/drivers/serial.sys
for f in ${PUT_FILES:-}; do mcopy -o -i "$w/p2.img" "$f" "::/$(basename "$f")"; done
[ -z "${AUTOCHK:-}" ] || mcopy -o -i "$w/p2.img" "$AUTOCHK" ::/WINNT/system32/autochk.exe
# the Welcome box shows the tip counted in the Administrator profile's Tips\Next, so a checked tip would move with the install's history
hive=$(find "$w/inst" -ipath '*/profiles/administrator/ntuser.dat')
python3 -I "$(dirname "$0")/hivepatch.py" "$hive" 'Software\Microsoft\Windows\CurrentVersion\Explorer\Tips' Next hex:0000
mcopy -s -n -i "$w/p2.img" "$w/inst/winnt/"* ::/WINNT/ 2>/dev/null || true
python3 -I - "$w" "$out" <<'PY'
import os, struct, sys
w, out = sys.argv[1:3]
p1 = open(f"{w}/p1.img", "rb").read()
p2 = open(f"{w}/p2.img", "rb").read()
mbr = bytearray(512)
mbr[0x1b8:0x1bc] = struct.pack("<I", 0x44455641)
ram = int(os.environ.get("RAMDISK_KIB", 28 * 1024)) << 10  # the RAM disk holds this much of the disk
mbr[0x1b0:0x1b4] = struct.pack("<I", ram)
def ent(i, typ, start, n):
    mbr[446 + 16 * i:462 + 16 * i] = struct.pack("<B3sB3sII", 0, b"\xfe\xff\xff", typ, b"\xfe\xff\xff", start, n)
ent(0, 0x01, 32, len(p1) // 512)
ent(1, 0x06, 32 + len(p1) // 512, len(p2) // 512)
mbr[510:512] = b"\x55\xaa"
with open(f"{out}/big.img", "wb") as f:
    f.write(mbr); f.write(b"\0" * (32 * 512 - 512)); f.write(p1); f.write(p2)
with open(f"{out}/ramdisk.img", "wb") as f, open(f"{out}/big.img", "rb") as g:
    f.write(g.read(ram))
PY
ls -l "$out/big.img" "$out/ramdisk.img"
