#!/bin/sh
# Inside the spike image: PE facts for the spike outputs, plus a MIPS disassembly of
# driver.sys .text (DriverEntry and the linker-made import thunk) and of a shipped
# NT 4.0 MIPS HAL for comparison (extracted to /w/nt4 by extract.sh).
set -eu
cd /w/out
python3 -I /w/spike/peinfo.py driver.sys hal.dll
# the kit's own dumper (VC++ for NT, i386, runs under Wine)
wine /w/kits/msvcnt/MSVCNT/BIN/LINK.EXE -dump -headers -imports driver.sys 2>&1 | grep -v '^$'
python3 -I - <<'PY' | llvm-mc --disassemble -triple=mipsel -mcpu=mips3 2>&1 | head -40
import pefile
pe = pefile.PE("driver.sys")
t = next(s for s in pe.sections if s.Name.startswith(b".text"))
print(" ".join(f"0x{b:02x}" for b in t.get_data()[:0x44]))
PY
