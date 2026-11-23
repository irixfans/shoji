#!/bin/sh
# Runs inside the toolchain image with the scratch dir at /w (see ctr).
# Builds out/cdrv.sys: clang (ELF) -> elf2coff -> LINK32, the same DriverEntry as the Rust driver.
set -eu
cd /w
LINKDIR=/w/kits/win32sdk35/MSTOOLS/BIN/I386
mkdir -p out
clang -target mipsel-unknown-linux-gnu -mcpu=mips3 -O2 -ffreestanding -fno-pic -mno-abicalls -G0 \
  -fno-asynchronous-unwind-tables -Wall -c spike/src/cdrv.c -o out/cdrv.elf.o
python3 -I spike/elf2coff.py out/cdrv.elf.o out/cdrv.obj
cp spike/src/ntoskrnl.def out/
cd out
export WINEPATH=$(winepath -w $LINKDIR)
wine LIB32.EXE -out:ntimports.lib -machine:mips -def:ntoskrnl.def
wine $LINKDIR/LINK32.EXE -out:cdrv.sys -machine:mips -subsystem:native,4.00 -base:0x10000 \
  -align:0x1000 -entry:DriverEntry -version:4.00 -debug:none cdrv.obj ntimports.lib
python3 -I /w/spike/peinfo.py cdrv.sys
python3 -I /w/spike/check-image.py cdrv.sys
