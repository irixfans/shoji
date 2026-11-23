set -eu
w=$(mktemp -d)

mkdir -p "$w/cd" && cd "$w/cd"
for f in OSLOADER.EX_ NTOSKRNL.EXE HALFXS.DLL VGAOEM.FON; do 7z e -y /iso.iso "MIPS/$f" >/dev/null; done
cabextract -q OSLOADER.EX_
P1=4096    # sectors
P2=32768
dd if=/dev/zero of="$w/p1.img" bs=512 count=$P1 2>/dev/null
dd if=/dev/zero of="$w/p2.img" bs=512 count=$P2 2>/dev/null
mformat -i "$w/p1.img" -T $P1 -h 4 -s 32 -c 4 -v SYSTEM ::
mformat -i "$w/p2.img" -T $P2 -h 4 -s 32 -c 4 -v NTBOOT ::
mmd -i "$w/p1.img" ::/os ::/os/winnt40
mcopy -i "$w/p1.img" osloader.exe ::/os/winnt40/osloader.exe
mcopy -i "$w/p1.img" HALFXS.DLL ::/os/winnt40/hal.dll
mmd -i "$w/p2.img" ::/WINNT ::/WINNT/system ::/WINNT/system32 ::/WINNT/system32/config ::/WINNT/system32/drivers
mcopy -i "$w/p2.img" NTOSKRNL.EXE ::/WINNT/system32/ntoskrnl.exe
mcopy -i "$w/p2.img" VGAOEM.FON ::/WINNT/system/vgaoem.fon
if [ -n "${INST:-}" ]; then
  src="/inst.raw@@$(( (12288+32)*512 ))"
  for f in config/system c_1252.nls c_437.nls l_intl.nls; do
    mcopy -i "$src" "::/WINNT/system32/$f" "$w/x.bin" 2>/dev/null || { echo "missing $f in the installed disk" >&2; continue; }
    d=::/WINNT/system32/$f
    mcopy -i "$w/p2.img" "$w/x.bin" "$d"
  done
  mkdir "$w/drv"
  mcopy -s -i "$src" ::/WINNT/system32/drivers/*.sys "$w/drv/" 2>/dev/null || true
  for f in "$w"/drv/*; do mcopy -i "$w/p2.img" "$f" "::/WINNT/system32/drivers/$(basename "$f")"; done
fi
python3 -I - "$w" <<'PY'
import struct, sys
w = sys.argv[1]
p1 = open(f"{w}/p1.img", "rb").read()
p2 = open(f"{w}/p2.img", "rb").read()
s1, s2 = 32, 32 + len(p1) // 512
mbr = bytearray(512)
mbr[0x1b8:0x1bc] = struct.pack("<I", 0x44455641)
def ent(i, typ, start, n):
    mbr[446 + 16 * i:462 + 16 * i] = struct.pack("<B3sB3sII", 0, b"\xfe\xff\xff", typ, b"\xfe\xff\xff", start, n)
ent(0, 0x01, s1, len(p1) // 512)
ent(1, 0x04, s2, len(p2) // 512)
mbr[510:512] = b"\x55\xaa"
with open("/out/ramdisk.img", "wb") as f:
    f.write(mbr); f.write(b"\0" * (32 * 512 - 512)); f.write(p1); f.write(p2)
PY
